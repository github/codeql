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
}

/// Java also timed its TypeScript parser and converter, in phases 7 and 8. Nothing measures them
/// now, but their slots are still written (as 0), like every phase's.
const NUM_PHASES: usize = 9;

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
/// Phase timings are nondeterministic, so the TRAP tuples written from them are too. Phases are
/// properly nested on every path that writes them, so Java's checks of the nesting (which
/// suppressed the timings and printed an error) are left out.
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

    /// Writes the `extraction_time` tuples. Port of `ExtractionMetrics#writeTimingsToTrap`.
    #[expect(
        clippy::cast_precision_loss,
        reason = "Java casts the long times to float"
    )]
    pub fn write_timings_to_trap(&self, tw: &mut TrapWriter) {
        let file = self.file_label_value();
        for i in 0..NUM_PHASES {
            for (timer, times) in [&self.cpu_times, &self.wallclock_times].iter().enumerate() {
                tw.add_tuple(
                    "extraction_time",
                    &[file, i.into(), timer.into(), (times[i] as f32).into()],
                );
            }
        }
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
        self.increment_current_timer();
        let current = self.stack.pop();
        debug_assert_eq!(current, Some(phase));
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
        let out = String::from_utf8(tw.finish().unwrap()).unwrap();
        assert!(out.contains("extraction_data(#10000,\"\",false,42)\n"));
        assert!(m.cpu_times[ExtractionPhase::LexicalExtractorExtractLines as usize] >= 1_000_000);
        // A CPU time row and a wallclock time row for each of the 9 phases, in phase order; the
        // unmeasured TypeScript phases are 0.
        let rows: Vec<_> = out
            .lines()
            .filter_map(|l| l.strip_prefix("extraction_time(#10000,"))
            .collect();
        let keys: Vec<_> = rows.iter().map(|r| r.rsplit_once(',').unwrap().0).collect();
        let expected: Vec<_> = (0..9)
            .flat_map(|i| [format!("{i},0"), format!("{i},1")])
            .collect();
        assert_eq!(keys, expected);
        assert!(rows[14..].iter().all(|r| r.ends_with(",0.0)")));
        assert!(out.contains("extraction_time(#10000,0,0,0.0)\n"));
    }
}
