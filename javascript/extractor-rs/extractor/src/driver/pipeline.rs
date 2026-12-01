//! The extraction of one file: reading and archiving it, its TRAP prelude, the TRAP cache, and the
//! extractor of its file type.
//!
//! Port of `com.semmle.js.extractor.FileExtractor#extract`, `#extractSnippet` and
//! `#extractContents`, with the per-run state of `ExtractorState` and the two extractor
//! configurations `AutoBuild` uses (one for source files, one for the bundled externs).

use std::path::Path;
use std::sync::{Arc, OnceLock};

use codeql_js_ast::ParseResult;
use codeql_js_parser::jcorn;
use codeql_js_trap::{ExtractorOutputConfig, LocationManager, PathTransformer, TrapWriter};

use super::config::Config;
use super::filetype::FileType;
use super::output::Output;
use super::runner::{self, FileError, FileJob, FileOutcome};
use super::trapcache::TrapCache;
use crate::extract::js_file::{
    self, FileSnippet, Jcorn, JsConfig, JsContext, JsFileType, PackageTypes,
};
use crate::extract::lexical;
use crate::extract::metrics::{ExtractionMetrics, ExtractionPhase};
use crate::extract::textual::utf16_len;
use crate::file_extractor;
use crate::markup::html::{
    HtmlConfig, HtmlExtractor, HtmlHandling, TypeScriptSnippets, VirtualSourceRoot,
};
use crate::text::{self, Charset};

/// The configuration files of one kind are extracted with (Java: an `ExtractorConfig`).
pub struct Settings {
    js: JsConfig,
    /// `ExtractorConfig#getHtmlHandling`, the default `ELEMENTS` in `AutoBuild`.
    html: HtmlConfig,
    jcorn: Jcorn,
    encoding: Charset,
    /// The configuration as part of TRAP cache keys (Java hashes `ExtractorConfig#toString`).
    cache_key: String,
}

impl Settings {
    /// The default encoding (`ExtractorConfig#getDefaultEncoding`).
    pub fn encoding(&self) -> Charset {
        self.encoding
    }

    /// `experimental` is that of `new ExtractorConfig(experimental)`, which selects the parser
    /// features.
    pub fn new(
        js: JsConfig,
        handling: HtmlHandling,
        experimental: bool,
        encoding: Charset,
    ) -> Self {
        let jcorn = jcorn::Config::new(experimental);
        let html = HtmlConfig {
            js: js.clone(),
            handling,
        };
        let cache_key = format!("{html:?} {jcorn:?} {}", encoding.name());
        Settings {
            js,
            html,
            jcorn: Jcorn(jcorn),
            encoding,
            cache_key,
        }
    }
}

/// Extracts files for a run of the driver. Port of `FileExtractor` and `ExtractorState`.
pub struct Pipeline<'a> {
    out: &'a dyn Output,
    output: &'a ExtractorOutputConfig,
    trap_cache: Option<&'a TrapCache>,
    /// The distribution, for the read-only externs cache (`AutoBuild` only).
    dist: Option<&'a Path>,
    /// The externs' read-only cache, set up when the externs are scheduled
    /// ([`Pipeline::prepare_externs`]).
    externs_cache: OnceLock<Option<TrapCache>>,
    sources: Settings,
    /// The settings of the bundled externs (`AutoBuild` only).
    externs: Option<Settings>,
    package_types: PackageTypes,
    /// The TypeScript scripts of HTML files, set aside for the TypeScript phase.
    snippets: TypeScriptSnippets,
}

impl<'a> Pipeline<'a> {
    /// The pipeline for `config`, whose output must be set up ([`super::config::Setup::Extract`])
    /// and whose source type and encoding must be valid (as checked by planning).
    pub fn new(config: &'a Config, out: &'a dyn Output) -> Result<Self, String> {
        let output = config
            .output
            .as_ref()
            .ok_or_else(|| "the extractor output is not set up".to_owned())?;
        // Port of `AutoBuild#mkExtractorConfig`.
        let mut js = JsConfig::new(true);
        js.source_type = config.source_type()?;
        js.allow_minified = config.allow_minified;
        let encoding = config.default_encoding()?;
        let sources = Settings::new(js, HtmlHandling::Elements, true, encoding);
        // `new ExtractorConfig(false).withExterns(true)` in `AutoBuild#extractExterns`.
        let mut js = JsConfig::new(false);
        js.externs = true;
        let externs = Settings::new(js, HtmlHandling::Elements, false, Charset::UTF_8);
        // Port of `AutoBuild#makeVirtualSourceRoot`.
        let root =
            VirtualSourceRoot::new(Some(config.src.clone()), Some(config.scratch_dir.clone()));
        let mut pipeline =
            Pipeline::with_settings(out, output, config.trap_cache.as_ref(), sources, root);
        pipeline.externs = Some(externs);
        pipeline.dist = Some(&config.dist);
        Ok(pipeline)
    }

    /// A pipeline that extracts all files with `settings`, writing to `output`, with TypeScript
    /// scripts of HTML files set aside under `root`. Port of `new FileExtractor(config,
    /// outputConfig, trapCache)` with a fresh `ExtractorState`.
    pub fn with_settings(
        out: &'a dyn Output,
        output: &'a ExtractorOutputConfig,
        trap_cache: Option<&'a TrapCache>,
        settings: Settings,
        root: VirtualSourceRoot,
    ) -> Self {
        Pipeline {
            out,
            output,
            trap_cache,
            dist: None,
            externs_cache: OnceLock::new(),
            sources: settings,
            externs: None,
            package_types: PackageTypes::default(),
            snippets: TypeScriptSnippets::new(root),
        }
    }

    fn cache(&self, externs: bool) -> Option<&TrapCache> {
        match self.trap_cache {
            Some(cache) => Some(cache),
            None if externs => self.externs_cache.get().and_then(Option::as_ref),
            None => None,
        }
    }

    fn paths(&self) -> Arc<PathTransformer> {
        Arc::clone(self.output.trap_writers.paths())
    }

    fn settings(&self, externs: bool) -> &Settings {
        match &self.externs {
            Some(settings) if externs => settings,
            _ => &self.sources,
        }
    }

    /// Port of `FileExtractor#extract`.
    fn extract_file(&self, job: &FileJob<'_>) -> Result<FileOutcome, FileError> {
        let file = job.file;
        if let Some(snippet) = self.snippets.get(file) {
            return self.extract_snippet(job, &snippet);
        }
        let settings = self.settings(job.externs);
        let (archived, source) = read_source(file, settings.encoding)?;
        self.output
            .source_archive
            .add(file, &archived)
            .map_err(|e| exception(&e))?;
        let mut tw = self
            .output
            .trap_writers
            .trap_writer(file)
            .map_err(|e| exception(&e))?;
        let file_label = tw.populate_file(file);
        let mut lm = LocationManager::new(file.to_owned(), file_label);
        lm.emit_file_location(&mut tw, file_label, 0, 0, 0, 0);
        // Java only fails on a file that is no longer recognised once its prelude is written.
        let Some(file_type) = job.file_type else {
            return Err(FileError::Exception(
                "java.lang.NullPointerException".to_owned(),
            ));
        };
        self.extract_contents(
            tw,
            lm,
            file,
            &source,
            Kind::of(file_type),
            None,
            job.externs,
        )
    }

    /// Extracts a TypeScript script of an HTML file from its virtual file: the TRAP file is named
    /// after the virtual file, but the file label, the locations and the source archive belong to
    /// the HTML file.
    ///
    /// Port of `FileExtractor#extractSnippet`.
    fn extract_snippet(
        &self,
        job: &FileJob<'_>,
        snippet: &FileSnippet,
    ) -> Result<FileOutcome, FileError> {
        let file = job.file;
        let mut tw = self
            .output
            .trap_writers
            .trap_writer(file)
            .map_err(|e| exception(&e))?;
        let original = &snippet.original_file;
        let file_label = tw.populate_file(original);
        let mut lm = LocationManager::new(original.clone(), file_label);
        lm.set_start(snippet.line, snippet.column);
        let (_, source) = read_source(file, self.settings(job.externs).encoding)?;
        let Some(file_type) = job.file_type else {
            return Err(FileError::Exception(
                "java.lang.NullPointerException".to_owned(),
            ));
        };
        let kind = Kind::of(file_type);
        self.extract_contents(tw, lm, file, &source, kind, Some(snippet), job.externs)
    }

    /// Extracts the contents of `file` after its prelude, from the TRAP cache if possible.
    ///
    /// Port of `FileExtractor#extractContents`.
    #[allow(clippy::too_many_arguments)]
    fn extract_contents(
        &self,
        mut tw: TrapWriter,
        mut lm: LocationManager,
        file: &Path,
        source: &str,
        kind: Kind,
        snippet: Option<&FileSnippet>,
        externs: bool,
    ) -> Result<FileOutcome, FileError> {
        let settings = self.settings(externs);
        let file_label = lm.file_label();
        let mut metrics = ExtractionMetrics::new();
        metrics.start_phase(ExtractionPhase::FileExtractorExtractContents);
        metrics.set_length(utf16_len(source));
        metrics.set_file_label(file_label);

        // Labels from #20000 on do not depend on the file's location, so they can be cached,
        // unless the prelude needed more labels (very deep folders).
        let result_file = if tw.bump_id_count(20_000) {
            Some(
                self.output
                    .trap_writers
                    .trap_file_for(file)
                    .map_err(|e| exception(&e))?,
            )
        } else {
            None
        };
        let cache = self
            .cache(externs)
            .filter(|_| kind.is_trap_caching_allowed());
        let cache_file = match (&result_file, cache) {
            (Some(_), Some(cache)) => {
                cache.lookup(source, &settings.cache_key, kind.name(), self.out)
            }
            _ => None,
        };
        let can_reuse = cache_file.as_ref().is_some_and(|f| f.exists());
        metrics.set_cache_file(cache_file.clone());
        metrics.set_can_reuse_cache_file(can_reuse);
        metrics.write_data_to_trap(&mut tw);

        let (Some(cache_file), Some(result_file), Some(cache)) = (cache_file, result_file, cache)
        else {
            let info = self.write_contents(
                &mut tw,
                &mut lm,
                &mut metrics,
                file,
                source,
                kind,
                snippet,
                externs,
            )?;
            metrics.stop_phase(ExtractionPhase::FileExtractorExtractContents);
            metrics.write_timings_to_trap(&mut tw);
            tw.finish().map_err(|e| io_exception(&e))?;
            return Ok(outcome(&info));
        };
        tw.finish().map_err(|e| io_exception(&e))?;
        if can_reuse {
            codeql_js_trap::output::append_file(&cache_file, &result_file)
                .map_err(|e| io_exception(&e))?;
            return Ok(FileOutcome {
                lines_of_code: None,
                parse_errors: Vec::new(),
            });
        }
        // Not in the cache yet: write the contents to a new cache entry, which is then appended
        // to the result file.
        let mut cw = cache
            .writer(&cache_file, &result_file, self.paths())
            .map_err(|e| io_exception(&e))?;
        cw.writer.bump_id_count(20_000);
        // Java makes a new location manager for the caching writer.
        let mut lm = LocationManager::new(file.to_owned(), file_label);
        // On failure, dropping `cw` abandons the entry.
        let info = self.write_contents(
            &mut cw.writer,
            &mut lm,
            &mut metrics,
            file,
            source,
            kind,
            snippet,
            externs,
        )?;
        metrics.stop_phase(ExtractionPhase::FileExtractorExtractContents);
        metrics.write_timings_to_trap(&mut cw.writer);
        cw.commit().map_err(|e| io_exception(&e))?;
        Ok(outcome(&info))
    }

    /// Runs the extractor of `kind`, then reports a skipped file as Java does.
    #[allow(clippy::too_many_arguments)]
    fn write_contents(
        &self,
        tw: &mut TrapWriter,
        lm: &mut LocationManager,
        metrics: &mut ExtractionMetrics,
        file: &Path,
        source: &str,
        kind: Kind,
        snippet: Option<&FileSnippet>,
        externs: bool,
    ) -> Result<lexical::ParseResultInfo, FileError> {
        let settings = self.settings(externs);
        let extract_lines = settings.js.extract_lines;
        let info = match kind {
            Kind::Js(js_type) => {
                // Extracts Angular inline templates; their TypeScript scripts are not extracted.
                let mut hooks = HtmlExtractor::new(settings.html.clone(), &settings.jcorn, None);
                let mut cx = JsContext {
                    config: &settings.js,
                    package_types: &self.package_types,
                    js_parser: &settings.jcorn,
                    ts_parser: &parse_typescript,
                    hooks: &mut hooks,
                    depth: 0,
                };
                js_file::write_file_contents(
                    tw,
                    lm,
                    metrics,
                    file,
                    source,
                    js_type.name(),
                    extract_lines,
                    |tx| match js_type {
                        JsFileType::JavaScript => js_file::extract_script(tx, &mut cx),
                        JsFileType::TypeScript => js_file::extract_typescript(tx, snippet, &mut cx),
                    },
                )
                .map_err(js_error)?
            }
            Kind::Html => {
                let mut html = HtmlExtractor::new(
                    settings.html.clone(),
                    &settings.jcorn,
                    Some(&self.snippets),
                );
                js_file::write_file_contents(
                    tw,
                    lm,
                    metrics,
                    file,
                    source,
                    "html",
                    extract_lines,
                    |tx| html.extract(tx).map_err(js_file::FileError::from),
                )
                .map_err(js_error)?
            }
            Kind::Data(data_type) => {
                let tolerate = settings.js.tolerate_parse_errors;
                let info =
                    file_extractor::write_contents(tw, lm, file, source, data_type, tolerate)
                        .map_err(|e| match e {
                            file_extractor::DataError::User(message) => FileError::User(message),
                            file_extractor::DataError::Fatal(fatal) => {
                                FileError::Exception(fatal.0)
                            }
                        })?;
                lexical::ParseResultInfo::new(
                    info.lines_of_code,
                    info.lines_of_comments,
                    Vec::new(),
                )
            }
        };
        if let Some(reason) = &info.skip_reason {
            self.out
                .err(&format!("Skipping file {}: {reason}", file.display()));
        }
        Ok(info)
    }
}

impl runner::FileExtractor for Pipeline<'_> {
    fn extract(&self, job: &FileJob<'_>) -> Result<FileOutcome, FileError> {
        self.extract_file(job)
    }

    fn typescript_snippets(&self) -> Vec<std::path::PathBuf> {
        self.snippets
            .snippets()
            .into_iter()
            .map(|(f, _)| f)
            .collect()
    }

    /// Sets up the TRAP cache for the externs: the configured one, or else the distribution's
    /// read-only one. Port of the start of `AutoBuild#extractExterns`.
    fn prepare_externs(&self) -> Result<(), String> {
        if let Some(dist) = self.dist
            && self.trap_cache.is_none()
            && self.externs_cache.get().is_none()
        {
            let cache = TrapCache::for_externs(dist, self.out)?;
            let _ = self.externs_cache.set(cache);
        }
        Ok(())
    }
}

/// The extractor of a file type.
#[derive(Clone, Copy, Debug)]
enum Kind {
    Js(JsFileType),
    Html,
    Data(file_extractor::FileType),
}

impl Kind {
    fn of(file_type: FileType) -> Kind {
        match file_type {
            FileType::Js => Kind::Js(JsFileType::JavaScript),
            FileType::TypeScript => Kind::Js(JsFileType::TypeScript),
            FileType::Html => Kind::Html,
            FileType::Json => Kind::Data(file_extractor::FileType::Json),
            FileType::Yaml => Kind::Data(file_extractor::FileType::Yaml),
        }
    }

    /// Port of `FileType#toString`.
    fn name(self) -> &'static str {
        match self {
            Kind::Js(t) => t.name(),
            Kind::Html => "html",
            Kind::Data(t) => t.name(),
        }
    }

    /// Port of `FileType#isTrapCachingAllowed`: TypeScript output is not cached.
    fn is_trap_caching_allowed(self) -> bool {
        !matches!(self, Kind::Js(JsFileType::TypeScript))
    }
}

/// Parses a TypeScript file with tsrs and converts the tree into an AST of `source`. Runs on the
/// worker's stack, which fits the parser's [`codeql_js_ts::parse::PARSER_STACK_SIZE`].
///
/// The Node.js parser wrapper read the file again as UTF-8 (`ts.sys.readFile`), and Java failed
/// the whole run if that text and its own decoding had different lengths; the parser gets the
/// source as the extractor decoded it instead (deviation D7).
///
/// Port of `com.semmle.js.parser.TypeScriptParser#parse`.
fn parse_typescript(file: &Path, source: &str) -> Result<ParseResult, js_file::FileError> {
    codeql_js_ts::convert::parse(
        &file.to_string_lossy(),
        source.to_owned(),
        Arc::from(source),
    )
    // Nesting beyond the parser's guards made Java's parser or converter overflow its stack
    // (deviation D5).
    .map_err(|_| js_file::FileError::Fatal("java.lang.StackOverflowError".to_owned()))
}

/// Reads `file` like `new WholeIO(defaultEncoding).strictread(f)`: the text for the source
/// archive and the text to extract. They differ only if the encoding yields unpaired surrogates,
/// which Java's archive writes as `?` and its TRAP writer as U+FFFD.
fn read_source(file: &Path, encoding: Charset) -> Result<(String, String), FileError> {
    let bytes = file_extractor::read(file).map_err(|e| FileError::Exception(e.0))?;
    if !encoding.may_yield_unpaired_surrogates() {
        let text = text::decode_source(&bytes, encoding);
        return Ok((text.clone(), text));
    }
    let units = text::decode_source_utf16(&bytes, encoding);
    let archived = char::decode_utf16(units.iter().copied())
        .map(|c| c.unwrap_or('?'))
        .collect();
    Ok((archived, String::from_utf16_lossy(&units)))
}

fn outcome(info: &lexical::ParseResultInfo) -> FileOutcome {
    FileOutcome {
        lines_of_code: Some(u32::try_from(info.lines_of_code).unwrap_or(0)),
        parse_errors: info
            .parse_errors
            .iter()
            .map(|e| runner::ParseError {
                message: e.message.utf16_units(),
                line: e.position.line,
                column: e.position.column,
            })
            .collect(),
    }
}

/// The driver's view of a JavaScript, TypeScript or HTML extraction failure.
fn js_error(e: js_file::FileError) -> FileError {
    match e {
        js_file::FileError::Fatal(text) => FileError::Exception(text),
        js_file::FileError::User(message) => FileError::User(message),
        // Java's `OutOfMemoryError` ends the run like a JVM out of memory (deviation D6).
        js_file::FileError::OutOfMemory => FileError::OutOfMemory,
    }
}

/// Output errors are `ResourceError`s, whose text is their message.
fn exception(e: &dyn std::fmt::Display) -> FileError {
    FileError::Exception(e.to_string())
}

fn io_exception(e: &std::io::Error) -> FileError {
    FileError::Exception(format!(
        "java.io.IOException: {}",
        super::java::os_error_text(e)
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn archives_unpaired_surrogates_as_question_marks() {
        let dir = std::env::temp_dir().join(format!("codeql-js-pipeline-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("a.js");
        std::fs::write(&file, b"'\xED\xA0\x80'").unwrap();
        let cesu8 = Charset::for_name("CESU-8").unwrap();
        let (archived, source) = read_source(&file, cesu8).unwrap();
        assert_eq!(archived, "'?'");
        assert_eq!(source, "'\u{FFFD}'");
        let (archived, source) = read_source(&file, Charset::UTF_8).unwrap();
        assert_eq!(archived, source);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
