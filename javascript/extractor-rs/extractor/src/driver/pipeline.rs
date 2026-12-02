//! The extraction of one file: reading and archiving it, its TRAP prelude, the TRAP cache, and the
//! extractor of its file type.
//!
//! Port of `com.semmle.js.extractor.FileExtractor#extract`, `#extractSnippet` and
//! `#extractContents`, with the per-run state of `ExtractorState` and the two extractor
//! configurations `AutoBuild` uses (one for source files, one for the bundled externs).

use std::io::Read;
use std::path::Path;
use std::sync::{Arc, OnceLock};

use codeql_js_ast::ParseResult;
use codeql_js_parser::jcorn;
use codeql_js_trap::{ExtractorOutputConfig, LocationManager, PathTransformer, TrapWriter};

use super::config::Config;
use super::filetype::FileType;
use super::output::Output;
use super::runner::{self, FileJob, FileOutcome};
use super::trapcache::TrapCache;
use crate::data::{json, yaml};
use crate::extract::FileError;
use crate::extract::js_file::{self, FileSnippet, Jcorn, JsConfig, JsContext, PackageTypes};
use crate::extract::lexical::ParseResultInfo;
use crate::extract::metrics::{ExtractionMetrics, ExtractionPhase};
use crate::extract::textual::{TextualExtractor, utf16_len};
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
        self.extract_contents(tw, lm, file, &source, file_type, None, job.externs)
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
        self.extract_contents(tw, lm, file, &source, file_type, Some(snippet), job.externs)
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
        file_type: FileType,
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
            .filter(|_| file_type.is_trap_caching_allowed());
        let cache_file = match (&result_file, cache) {
            (Some(_), Some(cache)) => cache.lookup(
                source,
                &settings.cache_key,
                &file_type.to_string(),
                self.out,
            ),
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
                file_type,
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
            file_type,
            snippet,
            externs,
        )?;
        metrics.stop_phase(ExtractionPhase::FileExtractorExtractContents);
        metrics.write_timings_to_trap(&mut cw.writer);
        cw.commit().map_err(|e| io_exception(&e))?;
        Ok(outcome(&info))
    }

    /// Runs the extractor of `file_type` and writes the location-independent part of the TRAP of
    /// `file`, which is what the TRAP cache holds: the part from label `#20000` on, after the
    /// prelude and the `extraction_data` tuple. That is the facts of the file and, unless it is
    /// skipped, its `numlines` and `filetype`; a skipped file is reported instead. `lm` locates the
    /// file (or snippet).
    ///
    /// Port of the part of `FileExtractor#extractContents` that runs the file type's extractor.
    #[allow(clippy::too_many_arguments)]
    fn write_contents(
        &self,
        tw: &mut TrapWriter,
        lm: &mut LocationManager,
        metrics: &mut ExtractionMetrics,
        file: &Path,
        source: &str,
        file_type: FileType,
        snippet: Option<&FileSnippet>,
        externs: bool,
    ) -> Result<ParseResultInfo, FileError> {
        let settings = self.settings(externs);
        let file_label = lm.file_label();
        let mut tx =
            TextualExtractor::new(tw, lm, source, settings.js.extract_lines, metrics, file);
        let info = match file_type {
            FileType::Js | FileType::TypeScript => {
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
                if file_type == FileType::Js {
                    js_file::extract_script(&mut tx, &mut cx)?
                } else {
                    js_file::extract_typescript(&mut tx, snippet, &mut cx)?
                }
            }
            FileType::Html => {
                HtmlExtractor::new(settings.html.clone(), &settings.jcorn, Some(&self.snippets))
                    .extract(&mut tx)?
            }
            // Neither `JSONExtractor` nor `YAMLExtractor` counts lines of code or comments.
            FileType::Json => {
                // JSON files always tolerate syntax errors.
                let src: Vec<u16> = source.encode_utf16().collect();
                json::extract(&src, tx.tw, tx.lm)?;
                ParseResultInfo::default()
            }
            FileType::Yaml => {
                yaml::extract(source, tx.tw, file, settings.js.tolerate_parse_errors)?;
                ParseResultInfo::default()
            }
        };
        if let Some(reason) = &info.skip_reason {
            self.out
                .err(&format!("Skipping file {}: {reason}", file.display()));
        } else {
            let num_lines = if tx.is_snippet() { 0 } else { tx.num_lines() };
            tx.tw.add_tuple(
                "numlines",
                &[
                    file_label.into(),
                    num_lines.into(),
                    info.lines_of_code.into(),
                    info.lines_of_comments.into(),
                ],
            );
            let file_type = file_type.to_string();
            tx.tw
                .add_tuple("filetype", &[file_label.into(), file_type.as_str().into()]);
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

/// Parses a TypeScript file with tsrs and converts the tree into an AST of `source`. Runs on the
/// worker's stack, which fits the parser's [`codeql_js_ts::parse::PARSER_STACK_SIZE`].
///
/// The Node.js parser wrapper read the file again as UTF-8 (`ts.sys.readFile`), and Java failed
/// the whole run if that text and its own decoding had different lengths; the parser gets the
/// source as the extractor decoded it instead (deviation D7).
///
/// Port of `com.semmle.js.parser.TypeScriptParser#parse`.
fn parse_typescript(file: &Path, source: &str) -> Result<ParseResult, FileError> {
    Ok(codeql_js_ts::convert::parse(
        &file.to_string_lossy(),
        Arc::from(source),
    )?)
}

/// Reads `file` like `new WholeIO(defaultEncoding).strictread(f)`: the text for the source
/// archive and the text to extract. They differ only if the encoding yields unpaired surrogates,
/// which Java's archive writes as `?` and its TRAP writer as U+FFFD.
fn read_source(file: &Path, encoding: Charset) -> Result<(String, String), FileError> {
    let bytes = read(file)?;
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

/// Reads `file`, failing like `com.semmle.util.io.WholeIO#strictread(File)`.
pub(super) fn read(file: &Path) -> Result<Vec<u8>, FileError> {
    let mut contents = Vec::new();
    // Java's `FileInputStream` reports a failure to open with a `FileNotFoundException`.
    let cause = match std::fs::File::open(file) {
        Err(e) => (
            "FileNotFoundException",
            format!("{} ({})", file.display(), super::java::os_error_text(&e)),
        ),
        Ok(mut f) => match f.read_to_end(&mut contents) {
            Ok(_) => return Ok(contents),
            Err(e) => ("IOException", super::java::os_error_text(&e)),
        },
    };
    Err(FileError::Exception(nested_error_message(
        &format!("Failed to read file {}", file.display()),
        cause,
    )))
}

/// Port of `com.semmle.util.exception.NestedError#buildMessage`: the message of a `NestedError`
/// with the given root cause (simple class name and message).
///
/// Unlike [`super::java::nested_message`], a cause cut through a surrogate pair ends in U+FFFD,
/// as in Java's output of this path.
fn nested_error_message(message: &str, (class, root_message): (&str, String)) -> String {
    let mut root_message = root_message;
    if let Some(p) = root_message.find('\n') {
        root_message.truncate(p);
        root_message.push_str("...");
    }
    // Java counts UTF-16 code units.
    let units: Vec<u16> = root_message.encode_utf16().collect();
    if units.len() > 100 {
        root_message = String::from_utf16_lossy(&units[..80]) + "...";
    }
    let banner = format!("eventual cause: {class} \"{root_message}\"");
    if message.contains(&banner) {
        message.to_owned()
    } else {
        format!("{message}\n({banner})")
    }
}

fn outcome(info: &ParseResultInfo) -> FileOutcome {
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

    #[test]
    fn read_errors_match_java() {
        let missing = Path::new("/nonexistent/a.json");
        assert_eq!(
            read(missing),
            Err(FileError::Exception(
                "Failed to read file /nonexistent/a.json\n(eventual cause: FileNotFoundException \
                 \"/nonexistent/a.json (No such file or directory)\")"
                    .to_owned()
            ))
        );
        let long = format!("{}\nsecond line", "x".repeat(120));
        assert_eq!(
            nested_error_message("m", ("IOException", long)),
            format!("m\n(eventual cause: IOException \"{}...\")", "x".repeat(80))
        );
    }
}
