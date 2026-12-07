//! The HTML extractor as the file extractor and the AST extractor use it: HTML files (including
//! Vue single-file components and template files) and HTML in JavaScript strings, with their
//! scripts extracted as JavaScript toplevels and TypeScript scripts set aside as virtual files.
//!
//! Port of `com.semmle.js.extractor.HTMLExtractor` (its `IExtractor` side and
//! `JavaScriptHTMLElementHandler#extractSnippet`) and `VirtualSourceRoot`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use codeql_js_parser::jcorn::SourceType;
use codeql_js_trap::paths::{lexically_normalise, simplify_path};
use codeql_js_trap::{Label, LocationManager, TrapWriter};

use super::extract::{
    HtmlOptions, HtmlOutcome, Snippet, SnippetExtractor, SnippetOutcome, SnippetScope, extract,
};
use crate::driver::java;
use crate::extract::FileError;
use crate::extract::ast::Platform;
use crate::extract::config::ExtractorConfig;
use crate::extract::js_file::{
    FileSnippet, JsContext, PackageTypes, Thrown, extract_js, user_error,
};
use crate::extract::lexical::ParseResultInfo;
use crate::extract::metrics::ExtractionMetrics;
use crate::extract::scope::{FileKind, ScopeManager};
use crate::extract::textual::TextualExtractor;

/// A source file and the directory that mirrors it for files derived from the sources, such as
/// the TypeScript scripts of HTML files. Port of `com.semmle.js.extractor.VirtualSourceRoot`.
#[derive(Clone, Debug, Default)]
pub struct VirtualSourceRoot {
    source_root: Option<PathBuf>,
    virtual_source_root: Option<PathBuf>,
}

impl std::fmt::Display for VirtualSourceRoot {
    /// Port of `VirtualSourceRoot#toString`; a missing root is `null`.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let path = |p: &Option<PathBuf>| {
            p.as_ref()
                .map_or_else(|| "null".to_owned(), |p| p.to_string_lossy().into_owned())
        };
        write!(
            f,
            "[sourceRoot={}, virtualSourceRoot={}]",
            path(&self.source_root),
            path(&self.virtual_source_root)
        )
    }
}

impl VirtualSourceRoot {
    pub fn new(source_root: Option<PathBuf>, virtual_source_root: Option<PathBuf>) -> Self {
        VirtualSourceRoot {
            source_root,
            virtual_source_root,
        }
    }

    /// Port of `VirtualSourceRoot#translate`: `file` relative to `old_root` (compared normalised,
    /// like `Path#relativize`), resolved against `new_root`, unless it is not inside `old_root`.
    fn translate(
        old_root: Option<&Path>,
        new_root: Option<&Path>,
        file: &Path,
    ) -> Result<Option<PathBuf>, FileError> {
        let (Some(old_root), Some(new_root)) = (old_root, new_root) else {
            return Ok(None);
        };
        if old_root.has_root() != file.has_root() {
            return Err(FileError::Exception(
                "java.lang.IllegalArgumentException: 'other' is different type of Path".to_owned(),
            ));
        }
        let file = lexically_normalise(file);
        let Ok(relative) = file.strip_prefix(lexically_normalise(old_root)) else {
            return Ok(None);
        };
        // A relative root such as `.` does not contain `../x`.
        if relative.components().next() == Some(std::path::Component::ParentDir) {
            return Ok(None);
        }
        Ok(Some(new_root.join(relative)))
    }

    /// The virtual file of `file`, `None` if it is not in the source root (or is in the virtual
    /// source root). Without a virtual source root this fails like Java (a
    /// `NullPointerException`).
    ///
    /// Port of `VirtualSourceRoot#toVirtualFile`.
    pub fn to_virtual_file(&self, file: &Path) -> Result<Option<PathBuf>, FileError> {
        let Some(virtual_root) = &self.virtual_source_root else {
            return Err(FileError::Exception(
                "java.lang.NullPointerException".to_owned(),
            ));
        };
        // `qltest` creates a virtual source root inside the real source root; such files must not
        // appear to be inside the real source root.
        if file.starts_with(virtual_root) {
            return Ok(None);
        }
        Self::translate(self.source_root.as_deref(), Some(virtual_root), file)
    }
}

/// The TypeScript scripts of HTML files, written to virtual files for the TypeScript phase.
///
/// Port of `ExtractorState#getSnippets` as `HTMLExtractor` uses it.
#[derive(Debug, Default)]
pub struct TypeScriptSnippets {
    snippets: Mutex<HashMap<PathBuf, FileSnippet>>,
}

impl TypeScriptSnippets {
    /// Where the virtual file `file` comes from, if it is one.
    pub fn get(&self, file: &Path) -> Option<FileSnippet> {
        self.lock().get(file).cloned()
    }

    /// All virtual files, sorted.
    pub fn files(&self) -> Vec<PathBuf> {
        let mut all: Vec<_> = self.lock().keys().cloned().collect();
        all.sort();
        all
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<PathBuf, FileSnippet>> {
        self.snippets
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Writes a TypeScript script of `file` to its virtual file under `root`: `<name>.ts` next to
    /// the virtual file of a `.vue` file (every script of the file writes the same file),
    /// otherwise `<name>.snippet.<line>.<column>.ts`. Vue files can be imported as modules, and
    /// the undecorated name lets module resolution find the script.
    ///
    /// Port of the TypeScript part of `HTMLExtractor#extractSnippet`.
    fn record(
        &self,
        root: &VirtualSourceRoot,
        file: &Path,
        snippet: &Snippet,
    ) -> Result<(), FileError> {
        let name = java::file_name(file);
        // Java compares the file name case-sensitively.
        #[allow(clippy::case_sensitive_file_extension_comparisons)]
        let vue = name.ends_with(".vue");
        let sibling = if vue {
            format!("{name}.ts")
        } else {
            format!("{name}.snippet.{}.{}.ts", snippet.line, snippet.column)
        };
        let Some(virtual_file) = root.to_virtual_file(&file.with_file_name(sibling))? else {
            return Ok(());
        };
        let virtual_file = simplify_path(&virtual_file);
        // Java's lock on the virtual source root serialises the writes.
        let mut snippets = self.lock();
        write_file(&virtual_file, &snippet.source_string())?;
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

/// Writes `contents` to `file` in UTF-8, creating its directory.
///
/// Port of `WholeIO#strictwrite(Path, String)`.
fn write_file(file: &Path, contents: &str) -> Result<(), FileError> {
    let written = match file.parent() {
        Some(parent) => std::fs::create_dir_all(parent).map_err(|e| (parent, e)),
        None => Ok(()),
    }
    .and_then(|()| std::fs::write(file, contents).map_err(|e| (file, e)));
    written.map_err(|(path, e)| {
        let (class, message) = java::io_exception_parts(path, &e);
        FileError::Exception(format!(
            "com.semmle.util.exception.ResourceError: {}",
            java::nested_message(
                &format!("Failed to write path {}", file.display()),
                class,
                Some(&message)
            )
        ))
    })
}

/// Extracts HTML: an HTML file, or (for the AST extractor) HTML in a JavaScript string.
///
/// Scripts are extracted into the same TRAP file; their ASTs are numbered ([`crate::extract::ast::NodeLabels`]) consecutively from 1, as 0 is the
/// number of the AST of a JavaScript file.
///
/// Port of `com.semmle.js.extractor.HTMLExtractor`.
pub struct HtmlExtractor<'a> {
    config: ExtractorConfig,
    typescript: Option<&'a TypeScriptSnippets>,
    recorded_typescript: bool,
    next_parse: u32,
}

impl<'a> HtmlExtractor<'a> {
    /// Extracts with `config`, for the web (Java: `config.withPlatform(Platform.WEB)`).
    /// `typescript` receives the TypeScript scripts of HTML files (Java: the extractor state).
    pub fn new(config: &ExtractorConfig, typescript: Option<&'a TypeScriptSnippets>) -> Self {
        HtmlExtractor {
            config: ExtractorConfig {
                platform: Platform::Web,
                ..config.clone()
            },
            typescript,
            recorded_typescript: false,
            next_parse: 1,
        }
    }

    /// Whether a TypeScript script has been set aside.
    pub fn recorded_typescript(&self) -> bool {
        self.recorded_typescript
    }

    /// Extracts the HTML file `tx`, returning the lines of code and comments of its scripts.
    ///
    /// Port of `HTMLExtractor#extract`.
    pub fn extract(&mut self, tx: &mut TextualExtractor<'_>) -> Result<ParseResultInfo, FileError> {
        let outcome = self.extract_ex(tx, self.config.source_type, false, 0)?;
        Ok(ParseResultInfo::new(
            outcome.lines_of_code,
            outcome.lines_of_comments,
            Vec::new(),
        ))
    }

    /// Port of `HTMLExtractor#extractEx`, with `source_type` as the configured source type.
    fn extract_ex(
        &mut self,
        tx: &mut TextualExtractor<'_>,
        source_type: SourceType,
        embedded: bool,
        depth: u32,
    ) -> Result<HtmlOutcome, FileError> {
        let text: Vec<u16> = tx.source().encode_utf16().collect();
        // Locations only go through the source map if it is not trivial.
        let source_map = tx
            .has_non_trivial_source_map()
            .then(|| tx.source_map().clone());
        let extracted_file = tx.extracted_file();
        let config = ExtractorConfig {
            source_type,
            ..self.config.clone()
        };
        let options = HtmlOptions {
            embedded,
            vue_file: extracted_file
                .file_name()
                .is_some_and(|n| n.as_encoded_bytes().ends_with(b".vue")),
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
            &config,
            options,
            &mut snippets,
        )
    }

    /// Extracts the HTML snippet `tx` (the string value of a property `template`, an Angular
    /// component's inline template), returning the labels of its root nodes.
    ///
    /// `source_type` is the `AstOutput::config_source_type` of the enclosing extraction.
    /// `depth` is the AST depth of the snippet's expression; scripts in the snippet are extracted
    /// with it as their `AstOutput::depth`, since Java extracts them on the same stack.
    ///
    /// Port of `HTMLExtractor.forEmbeddedHtml(config).extractEx(textualExtractor).fst()` in
    /// `ASTExtractor.V#extractStringValueAsHtml`, where `config` is this extractor's with the given
    /// source type; an error is an exception thrown while extracting the snippet's scripts, which
    /// ends the extraction.
    pub fn extract_embedded_html(
        &mut self,
        tx: &mut TextualExtractor<'_>,
        source_type: SourceType,
        depth: u32,
    ) -> Result<Vec<Label>, FileError> {
        Ok(self.extract_ex(tx, source_type, true, depth)?.root_elements)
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
    type Error = FileError;

    fn start(&mut self, tw: &mut TrapWriter) -> Result<(), FileError> {
        self.shared_scopes = Some(ScopeManager::new(tw, FileKind::Template));
        Ok(())
    }

    /// Port of the JavaScript part of `HTMLExtractor#extractSnippet`.
    fn extract(
        &mut self,
        tw: &mut TrapWriter,
        mut location_manager: LocationManager,
        snippet: &Snippet,
    ) -> Result<SnippetOutcome, FileError> {
        // Template tags get a scope manager of their own (created before the extraction).
        let mut fresh = match snippet.scope {
            SnippetScope::Shared => None,
            SnippetScope::Fresh => Some(ScopeManager::new(tw, FileKind::Template)),
        };
        let scopes = match &mut fresh {
            Some(fresh) => fresh,
            None => (self.shared_scopes.as_mut())
                .expect("SnippetExtractor::start creates the shared scope manager"),
        };
        let source = snippet.source_string();
        let parse = self.html.next_parse;
        self.html.next_parse += 1;
        let config = ExtractorConfig {
            source_type: snippet.source_type,
            ..self.html.config.clone()
        };
        let mut tx = TextualExtractor::new(
            tw,
            &mut location_manager,
            &source,
            config.extract_lines,
            self.metrics,
            self.extracted_file,
        );
        // `JSExtractor` reads no `package.json` files (`ScriptExtractor` does).
        let package_types = PackageTypes::default();
        let mut cx = JsContext {
            config: &config,
            package_types: &package_types,
            hooks: Some(&mut *self.html),
            depth: self.depth,
        };
        let extracted = extract_js(&mut tx, &source, snippet.kind, scopes, &mut cx, parse);
        let (toplevel, info) = extracted.map_err(|e| match e {
            // HTMLExtractor#extractSnippet: a syntax error, at its position in the file, as a
            // user error.
            Thrown::Parse(e) => user_error(tx.lm, &e),
            Thrown::Other(e) => e,
        })?;
        Ok(SnippetOutcome {
            toplevel,
            lines_of_code: info.lines_of_code,
            lines_of_comments: info.lines_of_comments,
        })
    }

    fn record_typescript(&mut self, snippet: &Snippet) -> Result<(), FileError> {
        // Java's extractor state is only missing for HTML in strings, which has no TypeScript.
        let Some(typescript) = self.html.typescript else {
            return Err(FileError::Exception(
                "java.lang.NullPointerException".to_owned(),
            ));
        };
        self.html.recorded_typescript = true;
        let root = &self.html.config.virtual_source_root;
        typescript.record(root, self.extracted_file, snippet)
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::VirtualSourceRoot;

    #[test]
    fn virtual_files() {
        let root = VirtualSourceRoot::new(Some(PathBuf::from("/src")), Some(PathBuf::from("/v")));
        let virtual_file = |f: &str| root.to_virtual_file(Path::new(f)).unwrap();
        assert_eq!(
            virtual_file("/src/a/b.ts"),
            Some(PathBuf::from("/v/a/b.ts"))
        );
        // Like `Path#relativize`, on normalised paths.
        assert_eq!(virtual_file("/src/a/../../x.ts"), None);
        assert_eq!(
            virtual_file("/src/../src/x.ts"),
            Some(PathBuf::from("/v/x.ts"))
        );
        assert_eq!(virtual_file("/other/x.ts"), None);
        let relative = VirtualSourceRoot::new(Some(PathBuf::from(".")), Some(PathBuf::from("v")));
        assert_eq!(
            relative.to_virtual_file(Path::new("../x.ts")).unwrap(),
            None
        );
        assert_eq!(
            relative.to_virtual_file(Path::new("a/x.ts")).unwrap(),
            Some(PathBuf::from("v/a/x.ts"))
        );
        // Files in the virtual source root are not mapped.
        assert_eq!(virtual_file("/v/x.ts"), None);
        assert!(
            VirtualSourceRoot::default()
                .to_virtual_file(Path::new("/src/x"))
                .is_err()
        );
    }
}
