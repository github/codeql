//! The extraction of one file: reading and archiving it, its TRAP prelude, the TRAP cache, and the
//! extractor of its file type.
//!
//! Port of `com.semmle.js.extractor.FileExtractor#extract`, `#extractSnippet` and
//! `#extractContents`, with the per-run state of `ExtractorState` and the two extractor
//! configurations `AutoBuild` uses (one for source files, one for the bundled externs).

use std::io::Read;
use std::path::Path;
use std::sync::{Arc, OnceLock};

use codeql_js_trap::{ExtractorOutputConfig, LocationManager, PathTransformer, TrapWriter};

use super::config::Config;
use super::filetype::FileType;
use super::output::Output;
use super::runner::{self, FileJob, FileOutcome};
use super::trapcache::TrapCache;
use crate::data::{json, yaml};
use crate::extract::FileError;
use crate::extract::config::ExtractorConfig;
use crate::extract::js_file::{self, FileSnippet, JsContext, PackageTypes};
use crate::extract::lexical::ParseResultInfo;
use crate::extract::metrics::{ExtractionMetrics, ExtractionPhase};
use crate::extract::textual::{TextualExtractor, utf16_len};
use crate::markup::html::{HtmlExtractor, TypeScriptSnippets, VirtualSourceRoot};
use crate::text::{self, Charset};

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
    sources: ExtractorConfig,
    /// The configuration of the bundled externs (`AutoBuild` only).
    externs: Option<ExtractorConfig>,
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
        let sources = ExtractorConfig {
            source_type: config.source_type()?,
            allow_minified: config.allow_minified,
            default_encoding: config.default_encoding()?,
            // Port of `AutoBuild#makeVirtualSourceRoot`.
            virtual_source_root: VirtualSourceRoot::new(
                Some(config.src.clone()),
                Some(config.scratch_dir.clone()),
            ),
            ..ExtractorConfig::new(true)
        };
        // `new ExtractorConfig(false).withExterns(true)` in `AutoBuild#extractExterns`.
        let externs = ExtractorConfig {
            externs: true,
            ..ExtractorConfig::new(false)
        };
        let mut pipeline = Pipeline::with_config(out, output, config.trap_cache.as_ref(), sources);
        pipeline.externs = Some(externs);
        pipeline.dist = Some(&config.dist);
        Ok(pipeline)
    }

    /// A pipeline that extracts all files with `config`, writing to `output`, with TypeScript
    /// scripts of HTML files set aside under its virtual source root. Port of `new FileExtractor(config,
    /// outputConfig, trapCache)` with a fresh `ExtractorState`.
    pub fn with_config(
        out: &'a dyn Output,
        output: &'a ExtractorOutputConfig,
        trap_cache: Option<&'a TrapCache>,
        config: ExtractorConfig,
    ) -> Self {
        Pipeline {
            out,
            output,
            trap_cache,
            dist: None,
            externs_cache: OnceLock::new(),
            sources: config,
            externs: None,
            package_types: PackageTypes::default(),
            snippets: TypeScriptSnippets::default(),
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

    fn config(&self, externs: bool) -> &ExtractorConfig {
        match &self.externs {
            Some(config) if externs => config,
            _ => &self.sources,
        }
    }

    /// A writer for the TRAP file of `file`, truncating any existing one.
    /// Port of `FileBackedTrapWriterFactory#mkTrapWriter`.
    fn trap_writer(&self, file: &Path) -> Result<TrapWriter, FileError> {
        let trap_file = self
            .output
            .trap_writers
            .trap_file_for(file)
            .map_err(|e| exception(&e))?;
        TrapWriter::create(&trap_file, self.paths())
            .map_err(|e| FileError::Exception(trap_file_error(&trap_file, &e)))
    }

    /// Port of `FileExtractor#extract`.
    fn extract_file(&self, job: &FileJob<'_>) -> Result<FileOutcome, FileError> {
        let file = job.file;
        if let Some(snippet) = self.snippets.get(file) {
            return self.extract_snippet(job, &snippet);
        }
        let encoding = self.config(job.externs).default_encoding;
        let (archived, source) = read_source(file, encoding)?;
        self.output
            .source_archive
            .add(file, &archived)
            .map_err(|e| exception(&e))?;
        let mut tw = self.trap_writer(file)?;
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
        let mut tw = self.trap_writer(file)?;
        let original = &snippet.original_file;
        let file_label = tw.populate_file(original);
        let mut lm = LocationManager::new(original.clone(), file_label);
        lm.set_start(snippet.line, snippet.column);
        let (_, source) = read_source(file, self.config(job.externs).default_encoding)?;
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
        let file_label = lm.file_label();
        let mut metrics = ExtractionMetrics::new();
        metrics.start_phase(ExtractionPhase::FileExtractorExtractContents);
        metrics.set_length(utf16_len(source));
        metrics.set_file_label(file_label);

        // Labels from #20000 on do not depend on the file's location, so they can be cached,
        // unless the prelude needed more labels (very deep folders). Locations in the cached
        // part refer to the file by its label, which is always #10000.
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
                &self.config(externs).cache_key(),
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
            let (info, _) = self.write_contents(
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
            return Ok(FileOutcome::Extracted(info));
        };
        tw.finish().map_err(|e| io_exception(&e))?;
        if can_reuse {
            codeql_js_trap::output::append_file(&cache_file, &result_file)
                .map_err(|e| io_exception(&e))?;
            return Ok(FileOutcome::Cached);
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
        let (info, cacheable) = self.write_contents(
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
        cw.commit(cacheable).map_err(|e| io_exception(&e))?;
        Ok(FileOutcome::Extracted(info))
    }

    /// Runs the extractor of `file_type` and writes the location-independent part of the TRAP of
    /// `file`, which is what the TRAP cache holds: the part from label `#20000` on, after the
    /// prelude and the `extraction_data` tuple. That is the facts of the file and, unless it is
    /// skipped, its `numlines` and `filetype`; a skipped file is reported instead. `lm` locates the
    /// file (or snippet). Also returns whether that TRAP may be cached.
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
    ) -> Result<(ParseResultInfo, bool), FileError> {
        let config = self.config(externs);
        let mut cacheable = true;
        let file_label = lm.file_label();
        let mut tx = TextualExtractor::new(tw, lm, source, config.extract_lines, metrics, file);
        let info = match file_type {
            FileType::Js | FileType::TypeScript => {
                // Extracts Angular inline templates; their TypeScript scripts are not extracted.
                let mut hooks = HtmlExtractor::new(config, None);
                let mut cx = JsContext {
                    config,
                    package_types: &self.package_types,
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
                let mut html = HtmlExtractor::new(config, Some(&self.snippets));
                let info = html.extract(&mut tx)?;
                // A cache hit replays the TRAP without running the HTML extractor, so it would not
                // set aside the file's TypeScript scripts, and the TypeScript phase would silently
                // skip them, as Java's did. Such files are extracted afresh instead.
                cacheable = !html.recorded_typescript();
                info
            }
            // Neither `JSONExtractor` nor `YAMLExtractor` counts lines of code or comments.
            FileType::Json => {
                // JSON files always tolerate syntax errors.
                let src: Vec<u16> = source.encode_utf16().collect();
                json::extract(&src, tx.tw, tx.lm)?;
                ParseResultInfo::default()
            }
            FileType::Yaml => {
                yaml::extract(source, tx.tw, file, config.parser.tolerate_parse_errors)?;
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
        Ok((info, cacheable))
    }

    /// The virtual files of the TypeScript scripts that HTML extraction has set aside so far
    /// (Java: `ExtractorState#getSnippets`), in a stable order.
    pub fn typescript_snippets(&self) -> Vec<std::path::PathBuf> {
        self.snippets.files()
    }

    /// Sets up the TRAP cache for the externs: the configured one, or else the distribution's
    /// read-only one. Port of the start of `AutoBuild#extractExterns`.
    pub fn prepare_externs(&self) -> Result<(), String> {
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

impl runner::FileExtractor for Pipeline<'_> {
    fn extract(&self, job: &FileJob<'_>) -> Result<FileOutcome, FileError> {
        self.extract_file(job)
    }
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
    let (class, root) = match std::fs::File::open(file) {
        Err(e) => (
            "FileNotFoundException",
            format!("{} ({})", file.display(), super::java::os_error_text(&e)),
        ),
        Ok(mut f) => match f.read_to_end(&mut contents) {
            Ok(_) => return Ok(contents),
            Err(e) => ("IOException", super::java::os_error_text(&e)),
        },
    };
    // A cause cut through a surrogate pair ends in U+FFFD, as in Java's output of this path.
    Err(FileError::Exception(super::java::nested_message_with(
        &format!("Failed to read file {}", file.display()),
        class,
        Some(&root),
        Some('\u{FFFD}'),
    )))
}

/// The message of the `ResourceError` that `TrapWriter(File)` throws when it cannot open
/// `trap_file`, e.g. because its parent directory does not resolve.
pub(crate) fn trap_file_error(trap_file: &Path, e: &std::io::Error) -> String {
    super::java::nested_message_with(
        &format!(
            "Failed to created the parent directory for output file {}, or could not write to \
             this directory",
            trap_file.display()
        ),
        "FileNotFoundException",
        Some(&format!(
            "{} ({})",
            trap_file.display(),
            super::java::os_error_text(e)
        )),
        Some('\u{FFFD}'),
    )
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
        let reason = if cfg!(windows) {
            "The system cannot find the path specified."
        } else {
            "No such file or directory"
        };
        assert_eq!(
            read(missing),
            Err(FileError::Exception(format!(
                "Failed to read file /nonexistent/a.json\n(eventual cause: FileNotFoundException \
                 \"/nonexistent/a.json ({reason})\")"
            )))
        );
    }
}
