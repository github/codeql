//! The HTML extractor as the file extractor and the AST extractor use it: HTML files (including
//! Vue single-file components and template files) and HTML in JavaScript strings, with their
//! scripts extracted as JavaScript toplevels and TypeScript scripts set aside as virtual files.
//!
//! Port of `com.semmle.js.extractor.HTMLExtractor` (its `IExtractor` side and
//! `JavaScriptHTMLElementHandler#extractSnippet`), `VirtualSourceRoot` and `FileSnippet`.

use std::collections::HashMap;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;

use codeql_js_trap::{Label, LocationManager, TrapWriter};

use super::extract::{
    HtmlHandling, HtmlOptions, HtmlOutcome, Snippet, SnippetExtractor, SnippetOutcome,
    SnippetScope, extract,
};
use super::script::{Prepared, ScriptConfig, ScriptParser, extract_parsed, prepare};
use crate::extract::ast::{AstHooks, ExtractError, SourceType, TopLevelKind};
use crate::extract::lexical::ParseResultInfo;
use crate::extract::metrics::ExtractionMetrics;
use crate::extract::scope::{FileKind, ScopeManager};
use crate::extract::textual::TextualExtractor;

/// The parts of the extractor configuration (`ExtractorConfig`) that HTML extraction uses.
#[derive(Clone, Copy, Debug)]
pub struct HtmlConfig {
    /// `ExtractorConfig#getEcmaVersion`, e.g. 2024, for the scope manager shared by the scripts of
    /// a file.
    pub ecma_version: u32,
    /// `ExtractorConfig#getSourceType`.
    pub source_type: SourceType,
    /// `ExtractorConfig#getHtmlHandling`.
    pub handling: HtmlHandling,
    pub script: ScriptConfig,
}

/// A source file and the directory that mirrors it for files derived from the sources, such as
/// the TypeScript scripts of HTML files. Port of `com.semmle.js.extractor.VirtualSourceRoot`.
#[derive(Clone, Debug, Default)]
pub struct VirtualSourceRoot {
    source_root: Option<PathBuf>,
    virtual_source_root: Option<PathBuf>,
}

impl VirtualSourceRoot {
    pub fn new(source_root: Option<PathBuf>, virtual_source_root: Option<PathBuf>) -> Self {
        VirtualSourceRoot {
            source_root,
            virtual_source_root,
        }
    }

    pub fn source_root(&self) -> Option<&Path> {
        self.source_root.as_deref()
    }

    pub fn virtual_source_root(&self) -> Option<&Path> {
        self.virtual_source_root.as_deref()
    }

    fn translate(old_root: Option<&Path>, new_root: Option<&Path>, file: &Path) -> Option<PathBuf> {
        let relative = file.strip_prefix(old_root?).ok()?;
        Some(new_root?.join(relative))
    }

    /// The virtual file of `file`, `None` if it is not in the source root (or is in the virtual
    /// source root). Without a virtual source root this fails like Java (a
    /// `NullPointerException`).
    ///
    /// Port of `VirtualSourceRoot#toVirtualFile`.
    pub fn to_virtual_file(&self, file: &Path) -> Result<Option<PathBuf>, ExtractError> {
        let Some(virtual_root) = &self.virtual_source_root else {
            return Err(ExtractError::Exception(
                "java.lang.NullPointerException".to_owned(),
            ));
        };
        // `qltest` creates a virtual source root inside the real source root; such files must not
        // appear to be inside the real source root.
        if file.starts_with(virtual_root) {
            return Ok(None);
        }
        Ok(Self::translate(
            self.source_root.as_deref(),
            Some(virtual_root),
            file,
        ))
    }

    /// The source file of a virtual file. Port of `VirtualSourceRoot#fromVirtualFile`.
    pub fn from_virtual_file(&self, file: &Path) -> Option<PathBuf> {
        Self::translate(
            self.virtual_source_root.as_deref(),
            self.source_root.as_deref(),
            file,
        )
    }
}

/// Where a virtual file comes from. Port of `com.semmle.js.extractor.FileSnippet`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileSnippet {
    pub original_file: PathBuf,
    /// The 1-based position of the snippet in the original file.
    pub line: i32,
    pub column: i32,
    pub toplevel_kind: TopLevelKind,
    pub source_type: SourceType,
}

/// The TypeScript scripts of HTML files, written to virtual files for the TypeScript phase.
///
/// Port of `ExtractorConfig#getVirtualSourceRoot` and `ExtractorState#getSnippets` as
/// `HTMLExtractor` uses them.
#[derive(Debug, Default)]
pub struct TypeScriptSnippets {
    root: VirtualSourceRoot,
    snippets: Mutex<HashMap<PathBuf, FileSnippet>>,
}

impl TypeScriptSnippets {
    pub fn new(root: VirtualSourceRoot) -> Self {
        TypeScriptSnippets {
            root,
            snippets: Mutex::default(),
        }
    }

    pub fn virtual_source_root(&self) -> &VirtualSourceRoot {
        &self.root
    }

    /// Where the virtual file `file` comes from, if it is a snippet.
    pub fn get(&self, file: &Path) -> Option<FileSnippet> {
        self.lock().get(file).cloned()
    }

    /// All virtual files and where they come from.
    pub fn snippets(&self) -> Vec<(PathBuf, FileSnippet)> {
        let mut all: Vec<_> = (self.lock().iter())
            .map(|(f, s)| (f.clone(), s.clone()))
            .collect();
        all.sort_by(|a, b| a.0.cmp(&b.0));
        all
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<PathBuf, FileSnippet>> {
        self.snippets
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Writes a TypeScript script of `file` to its virtual file: `<name>.ts` next to the virtual
    /// file of a `.vue` file (every script of the file writes the same file), otherwise
    /// `<name>.snippet.<line>.<column>.ts`.
    ///
    /// Port of the TypeScript part of `HTMLExtractor#extractSnippet`.
    fn record(&self, file: &Path, snippet: &Snippet) -> Result<(), ExtractError> {
        let name = file
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        // Java compares the file name case-sensitively.
        #[allow(clippy::case_sensitive_file_extension_comparisons)]
        let vue = name.ends_with(".vue");
        let sibling = if vue {
            format!("{name}.ts")
        } else {
            format!("{name}.snippet.{}.{}.ts", snippet.line, snippet.column)
        };
        let Some(virtual_file) = self.root.to_virtual_file(&file.with_file_name(sibling))? else {
            return Ok(());
        };
        let virtual_file = normalize(&std::path::absolute(&virtual_file).unwrap_or(virtual_file));
        // Java's lock on the virtual source root serialises the writes.
        let mut snippets = self.lock();
        write_file(&virtual_file, &snippet.source_string()).map_err(|e| {
            ExtractError::Exception(format!("com.semmle.util.exception.ResourceError: {e}"))
        })?;
        snippets.insert(
            virtual_file,
            FileSnippet {
                original_file: file.to_owned(),
                line: snippet.line,
                column: snippet.column,
                toplevel_kind: snippet.kind,
                source_type: snippet.source_type,
            },
        );
        Ok(())
    }
}

/// Java's `Path#normalize`: drops `.` components and `..` after a name.
fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir
                if matches!(out.components().next_back(), Some(Component::Normal(_))) =>
            {
                out.pop();
            }
            c => out.push(c),
        }
    }
    out
}

/// Port of `WholeIO#strictwrite` (UTF-8, creating the parent directories).
fn write_file(file: &Path, contents: &str) -> io::Result<()> {
    if let Some(parent) = file.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    std::fs::write(file, contents)
}

/// Extracts HTML: an HTML file, or (as the AST extractor's [`AstHooks`]) HTML in a JavaScript
/// string.
///
/// Scripts are parsed with the given [`ScriptParser`] and extracted into the same TRAP file;
/// their ASTs are numbered consecutively from the number given to [`HtmlExtractor::new`].
///
/// Port of `com.semmle.js.extractor.HTMLExtractor`.
pub struct HtmlExtractor<'a> {
    config: HtmlConfig,
    parser: &'a mut dyn ScriptParser,
    typescript: Option<&'a TypeScriptSnippets>,
    next_parse: u32,
}

impl<'a> HtmlExtractor<'a> {
    /// `typescript` receives the TypeScript scripts of HTML files (Java: the extractor state);
    /// `first_parse` is the [`crate::extract::ast::NodeLabels`] number of the first script.
    pub fn new(
        config: HtmlConfig,
        parser: &'a mut dyn ScriptParser,
        typescript: Option<&'a TypeScriptSnippets>,
        first_parse: u32,
    ) -> Self {
        HtmlExtractor {
            config,
            parser,
            typescript,
            next_parse: first_parse,
        }
    }

    /// Extracts the HTML file `tx`, returning the lines of code and comments of its scripts.
    ///
    /// Port of `HTMLExtractor#extract`.
    pub fn extract(
        &mut self,
        tx: &mut TextualExtractor<'_>,
    ) -> Result<ParseResultInfo, ExtractError> {
        let outcome = self.extract_ex(tx, false, 0)?;
        Ok(ParseResultInfo::new(
            outcome.lines_of_code,
            outcome.lines_of_comments,
            Vec::new(),
        ))
    }

    /// Port of `HTMLExtractor#extractEx`.
    fn extract_ex(
        &mut self,
        tx: &mut TextualExtractor<'_>,
        embedded: bool,
        depth: u32,
    ) -> Result<HtmlOutcome, ExtractError> {
        let text: Vec<u16> = tx.source().encode_utf16().collect();
        // Locations only go through the source map if it is not trivial.
        let source_map = tx
            .has_non_trivial_source_map()
            .then(|| tx.source_map().clone());
        let extracted_file = tx.extracted_file();
        let options = HtmlOptions {
            handling: self.config.handling,
            embedded,
            vue_file: extracted_file
                .file_name()
                .is_some_and(|n| n.as_encoded_bytes().ends_with(b".vue")),
            source_type: self.config.source_type,
        };
        let mut snippets = Snippets {
            html: self,
            metrics: &mut *tx.metrics,
            extracted_file,
            shared_scopes: None,
            depth,
        };
        extract(
            &mut *tx.tw,
            &mut *tx.lm,
            &text,
            source_map.as_ref(),
            options,
            &mut snippets,
        )
    }
}

impl AstHooks for HtmlExtractor<'_> {
    /// Port of `HTMLExtractor.forEmbeddedHtml(config).extractEx(textualExtractor).fst()`.
    fn extract_embedded_html(
        &mut self,
        tx: &mut TextualExtractor<'_>,
        depth: u32,
    ) -> Result<Vec<Label>, ExtractError> {
        Ok(self.extract_ex(tx, true, depth)?.root_elements)
    }
}

/// The snippets of one HTML text. Port of `HTMLExtractor.JavaScriptHTMLElementHandler`.
struct Snippets<'h, 'a, 'm> {
    html: &'h mut HtmlExtractor<'a>,
    metrics: &'m mut ExtractionMetrics,
    /// The file being extracted (a virtual `<file>.<line>.<column>.html` for HTML in strings).
    extracted_file: &'m Path,
    /// The scope manager shared by scripts, event handlers and URLs.
    shared_scopes: Option<ScopeManager>,
    depth: u32,
}

impl SnippetExtractor for Snippets<'_, '_, '_> {
    type Error = ExtractError;

    fn start(&mut self, tw: &mut TrapWriter) -> Result<(), ExtractError> {
        self.shared_scopes = Some(ScopeManager::new(
            tw,
            self.html.config.ecma_version,
            FileKind::Template,
        ));
        Ok(())
    }

    /// Port of the JavaScript part of `HTMLExtractor#extractSnippet`.
    fn extract(
        &mut self,
        tw: &mut TrapWriter,
        mut location_manager: LocationManager,
        snippet: &Snippet,
    ) -> Result<SnippetOutcome, ExtractError> {
        // Template tags get a scope manager of their own (created before the extraction).
        let mut fresh = match snippet.scope {
            SnippetScope::Shared => None,
            SnippetScope::FreshEcma2020 => Some(ScopeManager::new(tw, 2020, FileKind::Template)),
        };
        let source = snippet.source_string();
        let config = self.html.config.script;
        let mut tx = TextualExtractor::new(
            tw,
            &mut location_manager,
            &source,
            config.extract_lines,
            self.metrics,
            self.extracted_file,
        );
        let (source_type, result) =
            match prepare(&mut tx, snippet.source_type, &mut *self.html.parser)? {
                Prepared::Json => return Ok(SnippetOutcome::default()),
                Prepared::Parsed(source_type, result) => (source_type, result),
            };
        let scopes = match &mut fresh {
            Some(fresh) => fresh,
            None => (self.shared_scopes.as_mut())
                .expect("SnippetExtractor::start creates the shared scope manager"),
        };
        let parse = self.html.next_parse;
        self.html.next_parse += 1;
        // Templates in the script are extracted with the script's configuration (Java passes
        // `config.withSourceType(...)` on to `HTMLExtractor.forEmbeddedHtml`).
        let file_source_type =
            std::mem::replace(&mut self.html.config.source_type, snippet.source_type);
        let extracted = extract_parsed(
            &mut tx,
            snippet.kind,
            scopes,
            source_type,
            result,
            config,
            &mut *self.html,
            parse,
            self.depth,
        );
        self.html.config.source_type = file_source_type;
        let (toplevel, loc) = extracted?;
        Ok(SnippetOutcome {
            toplevel: Some(toplevel),
            lines_of_code: loc.lines_of_code,
            lines_of_comments: loc.lines_of_comments,
        })
    }

    fn record_typescript(&mut self, snippet: &Snippet) -> Result<(), ExtractError> {
        match self.html.typescript {
            Some(typescript) => typescript.record(self.extracted_file, snippet),
            None => Ok(()),
        }
    }
}
