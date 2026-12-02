//! Per-file extraction metrics: time spent per extraction phase and file data.
//!
//! Port of `com.semmle.js.extractor.ExtractionMetrics`.

use std::path::{Path, PathBuf};
use std::time::Instant;

use codeql_js_trap::{Label, TrapWriter};

/// A measured phase of the extraction, named `{ClassName}_{MethodName}` after the Java method it
/// corresponds to. The discriminant is the id in the database.
///
/// Port of `ExtractionMetrics.ExtractionPhase`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExtractionPhase {
    AstExtractorExtract = 0,
    CfgExtractorExtract = 1,
    FileExtractorExtractContents = 2,
    JsExtractorExtract = 3,
    JsParserParse = 4,
    LexicalExtractorExtractLines = 5,
    LexicalExtractorExtractTokens = 6,
    // Java timed its TypeScript parser and converter in these two phases. Nothing measures them
    // now, but their slots are still written (as 0), like every phase's.
    TypeScriptAstConverterConvertAst = 7,
    TypeScriptParserTalkToParserWrapper = 8,
}

const NUM_PHASES: usize = 9;

impl ExtractionPhase {
    /// The Java enum constant name, used in messages.
    pub fn java_name(self) -> &'static str {
        match self {
            ExtractionPhase::AstExtractorExtract => "ASTExtractor_extract",
            ExtractionPhase::CfgExtractorExtract => "CFGExtractor_extract",
            ExtractionPhase::FileExtractorExtractContents => "FileExtractor_extractContents",
            ExtractionPhase::JsExtractorExtract => "JSExtractor_extract",
            ExtractionPhase::JsParserParse => "JSParser_parse",
            ExtractionPhase::LexicalExtractorExtractLines => "LexicalExtractor_extractLines",
            ExtractionPhase::LexicalExtractorExtractTokens => "LexicalExtractor_extractTokens",
            ExtractionPhase::TypeScriptAstConverterConvertAst => {
                "TypeScriptASTConverter_convertAST"
            }
            ExtractionPhase::TypeScriptParserTalkToParserWrapper => {
                "TypeScriptParser_talkToParserWrapper"
            }
        }
    }
}

/// CPU time (user and system) of the current thread in nanoseconds, or -1 where unsupported.
///
/// Port of `ThreadMXBean#getCurrentThreadCpuTime`, which also reads `CLOCK_THREAD_CPUTIME_ID` on
/// Linux and `GetThreadTimes` on Windows.
fn current_thread_cpu_time() -> i64 {
    cpu_time::ThreadTime::try_now().map_or(-1, |t| {
        i64::try_from(t.as_duration().as_nanos()).unwrap_or(i64::MAX)
    })
}

/// Metrics for the (single-threaded) extraction of one file.
///
/// Phase timings are nondeterministic, so the TRAP tuples written from them are too. Messages
/// Java prints to stderr when phases are not properly nested are collected in
/// [`ExtractionMetrics::errors`] for the driver to print.
#[derive(Debug)]
pub struct ExtractionMetrics {
    cache_file: Option<PathBuf>,
    can_reuse_cache_file: bool,
    cpu_times: [i64; NUM_PHASES],
    wallclock_times: [i64; NUM_PHASES],
    file_label: Option<Label>,
    length: i32,
    previous_cpu_time: i64,
    previous_wallclock_time: Instant,
    stack: Vec<ExtractionPhase>,
    timings_failed: bool,
    errors: Vec<String>,
}

impl Default for ExtractionMetrics {
    fn default() -> Self {
        ExtractionMetrics {
            cache_file: None,
            can_reuse_cache_file: false,
            cpu_times: [0; NUM_PHASES],
            wallclock_times: [0; NUM_PHASES],
            file_label: None,
            length: 0,
            previous_cpu_time: 0,
            previous_wallclock_time: Instant::now(),
            stack: Vec::new(),
            timings_failed: false,
            errors: Vec::new(),
        }
    }
}

impl ExtractionMetrics {
    pub fn new() -> Self {
        ExtractionMetrics::default()
    }

    pub fn set_cache_file(&mut self, cache_file: Option<PathBuf>) {
        self.cache_file = cache_file;
    }

    pub fn set_can_reuse_cache_file(&mut self, can_reuse: bool) {
        self.can_reuse_cache_file = can_reuse;
    }

    pub fn set_file_label(&mut self, label: Label) {
        self.file_label = Some(label);
    }

    /// Sets the length of the file in UTF-16 code units.
    pub fn set_length(&mut self, length: i32) {
        self.length = length;
    }

    /// Messages about inconsistent phase nesting (Java prints them to stderr).
    pub fn errors(&self) -> &[String] {
        &self.errors
    }

    fn file_label_string(&self) -> String {
        self.file_label
            .map_or_else(|| "null".to_owned(), |l| l.to_string())
    }

    /// Writes the `extraction_data` tuple. Port of `ExtractionMetrics#writeDataToTrap`.
    ///
    /// The cache file must be absolute, as the driver's trap cache paths are; Java writes
    /// `File#getAbsolutePath`.
    pub fn write_data_to_trap(&self, tw: &mut TrapWriter) {
        let cache_file = self
            .cache_file
            .as_deref()
            .map_or(std::borrow::Cow::Borrowed(""), Path::to_string_lossy);
        let file = self.file_label_value();
        tw.add_tuple(
            "extraction_data",
            &[
                file,
                cache_file.as_ref().into(),
                self.can_reuse_cache_file.into(),
                self.length.into(),
            ],
        );
    }

    fn file_label_value(&self) -> codeql_js_trap::Value<'static> {
        match self.file_label {
            Some(l) => l.into(),
            // Java writes a null label as `null`; it is always set before use.
            None => codeql_js_trap::Value::Str("null"),
        }
    }

    /// Writes the `extraction_time` tuples, unless timing failed.
    /// Port of `ExtractionMetrics#writeTimingsToTrap`.
    #[expect(
        clippy::cast_precision_loss,
        reason = "Java casts the long times to float"
    )]
    pub fn write_timings_to_trap(&mut self, tw: &mut TrapWriter) {
        if !self.stack.is_empty() {
            let stack = self
                .stack
                .iter()
                .map(|p| p.java_name())
                .collect::<Vec<_>>()
                .join(", ");
            self.fail_timings(format!(
                "Could not properly record extraction times for {}. (stack = [{stack}])",
                self.file_label_string()
            ));
        }
        if !self.timings_failed {
            let file = self.file_label_value();
            for i in 0..NUM_PHASES {
                tw.add_tuple(
                    "extraction_time",
                    &[file, i.into(), 0.into(), (self.cpu_times[i] as f32).into()],
                );
                tw.add_tuple(
                    "extraction_time",
                    &[
                        file,
                        i.into(),
                        1.into(),
                        (self.wallclock_times[i] as f32).into(),
                    ],
                );
            }
        }
    }

    fn fail_timings(&mut self, msg: String) {
        self.errors.push(msg);
        self.timings_failed = true;
    }

    fn increment_current_timer(&mut self) {
        let now_wallclock = Instant::now();
        let now_cpu = current_thread_cpu_time();
        if let Some(&phase) = self.stack.last() {
            let elapsed = now_wallclock.duration_since(self.previous_wallclock_time);
            self.wallclock_times[phase as usize] +=
                i64::try_from(elapsed.as_nanos()).unwrap_or(i64::MAX);
            self.cpu_times[phase as usize] += now_cpu - self.previous_cpu_time;
        }
        self.previous_wallclock_time = now_wallclock;
        self.previous_cpu_time = now_cpu;
    }

    pub fn start_phase(&mut self, phase: ExtractionPhase) {
        self.increment_current_timer();
        self.stack.push(phase);
    }

    pub fn stop_phase(&mut self, phase: ExtractionPhase) {
        match self.stack.last() {
            None => self.fail_timings(format!(
                "Inconsistent extraction time recording: trying to stop timer {}, but no timer is running",
                phase.java_name()
            )),
            Some(&current) if current != phase => self.fail_timings(format!(
                "Inconsistent extraction time recording: trying to stop timer {}, but current timer is: {}",
                phase.java_name(),
                current.java_name()
            )),
            Some(_) => {
                self.increment_current_timer();
                self.stack.pop();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn writes_data_and_timings() {
        let mut tw = TrapWriter::in_memory(Arc::default());
        let file = tw.fresh_label();
        let mut m = ExtractionMetrics::new();
        m.set_file_label(file);
        m.set_length(42);
        m.write_data_to_trap(&mut tw);
        m.start_phase(ExtractionPhase::FileExtractorExtractContents);
        m.start_phase(ExtractionPhase::LexicalExtractorExtractLines);
        let start = current_thread_cpu_time();
        assert!(start >= 0);
        while current_thread_cpu_time() - start < 1_000_000 {
            std::hint::black_box(());
        }
        m.stop_phase(ExtractionPhase::LexicalExtractorExtractLines);
        m.stop_phase(ExtractionPhase::FileExtractorExtractContents);
        m.write_timings_to_trap(&mut tw);
        assert_eq!(m.errors(), [] as [String; 0]);
        let out = String::from_utf8(tw.finish().unwrap()).unwrap();
        assert!(out.contains("extraction_data(#10000,\"\",false,42)\n"));
        assert_eq!(out.matches("extraction_time(#10000,").count(), 18);
        assert!(m.cpu_times[ExtractionPhase::LexicalExtractorExtractLines as usize] >= 1_000_000);
        assert!(out.contains("extraction_time(#10000,0,0,0.0)\n"));
    }

    #[test]
    fn inconsistent_phases_suppress_timings() {
        let mut tw = TrapWriter::in_memory(Arc::default());
        let mut m = ExtractionMetrics::new();
        m.set_file_label(tw.fresh_label());
        m.stop_phase(ExtractionPhase::JsParserParse);
        m.start_phase(ExtractionPhase::JsExtractorExtract);
        m.write_timings_to_trap(&mut tw);
        assert_eq!(m.errors().len(), 2);
        assert_eq!(
            m.errors()[1],
            "Could not properly record extraction times for #10000. (stack = [JSExtractor_extract])"
        );
        let out = String::from_utf8(tw.finish().unwrap()).unwrap();
        assert!(!out.contains("extraction_time"));
    }
}
