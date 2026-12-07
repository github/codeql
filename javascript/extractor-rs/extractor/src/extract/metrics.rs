//! Per-file extraction metrics: time spent per extraction phase.
//!
//! Port of `com.semmle.js.extractor.ExtractionMetrics`.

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
#[derive(Debug, Default)]
pub struct ExtractionMetrics {
    cpu_times: [i64; NUM_PHASES],
    wallclock_times: [i64; NUM_PHASES],
    previous_cpu_time: i64,
    /// Set by the first [`ExtractionMetrics::start_phase`].
    previous_wallclock_time: Option<Instant>,
    stack: Vec<ExtractionPhase>,
}

impl ExtractionMetrics {
    pub fn new() -> Self {
        ExtractionMetrics::default()
    }

    /// Writes the `extraction_time` tuples. Port of `ExtractionMetrics#writeTimingsToTrap`.
    #[expect(
        clippy::cast_precision_loss,
        reason = "Java casts the long times to float"
    )]
    pub fn write_timings_to_trap(&self, tw: &mut TrapWriter, file: Label) {
        let file = file.into();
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
        if let (Some(&phase), Some(previous)) = (self.stack.last(), self.previous_wallclock_time) {
            let elapsed = now_wallclock.duration_since(previous);
            self.wallclock_times[phase as usize] +=
                i64::try_from(elapsed.as_nanos()).unwrap_or(i64::MAX);
            self.cpu_times[phase as usize] += now_cpu - self.previous_cpu_time;
        }
        self.previous_wallclock_time = Some(now_wallclock);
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
    fn writes_timings() {
        let mut tw = TrapWriter::in_memory(Arc::default());
        let file = tw.fresh_label();
        let mut m = ExtractionMetrics::new();
        m.start_phase(ExtractionPhase::FileExtractorExtractContents);
        m.start_phase(ExtractionPhase::LexicalExtractorExtractLines);
        let start = current_thread_cpu_time();
        assert!(start >= 0);
        while current_thread_cpu_time() - start < 1_000_000 {
            std::hint::black_box(());
        }
        m.stop_phase(ExtractionPhase::LexicalExtractorExtractLines);
        m.stop_phase(ExtractionPhase::FileExtractorExtractContents);
        m.write_timings_to_trap(&mut tw, file);
        let out = String::from_utf8(tw.finish().unwrap()).unwrap();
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
