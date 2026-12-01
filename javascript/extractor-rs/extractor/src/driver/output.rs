//! The extractor's console output: progress lines on stdout and warnings on stderr, as Java's
//! `System.out.println` and `System.err.println`.

use std::io::Write;
use std::sync::Mutex;

/// Where the driver prints its messages. Implementations are shared by the worker threads.
pub trait Output: Sync {
    /// Prints a line on standard output.
    fn out(&self, line: &str);
    /// Prints a line on standard error.
    fn err(&self, line: &str);
    /// Prints text on standard output without ending the line (Java `System.out.print`).
    fn out_partial(&self, text: &str) {
        self.out(text);
    }
}

/// The process's standard output and error. Write errors are ignored, as Java's `PrintStream`
/// does.
pub struct StdOutput;

impl Output for StdOutput {
    fn out(&self, line: &str) {
        let _ = writeln!(std::io::stdout().lock(), "{line}");
    }

    fn err(&self, line: &str) {
        let _ = writeln!(std::io::stderr().lock(), "{line}");
    }

    fn out_partial(&self, text: &str) {
        let mut stdout = std::io::stdout().lock();
        let _ = write!(stdout, "{text}");
        let _ = stdout.flush();
    }
}

/// Records the lines, for tests: standard output lines as they are, standard error lines with
/// the prefix `err: `.
#[derive(Default)]
pub struct CapturedOutput(Mutex<Vec<String>>);

impl CapturedOutput {
    pub fn lines(&self) -> Vec<String> {
        self.0.lock().map_or_default(|l| l.clone())
    }

    fn push(&self, line: String) {
        if let Ok(mut lines) = self.0.lock() {
            lines.push(line);
        }
    }
}

impl Output for CapturedOutput {
    fn out(&self, line: &str) {
        self.push(line.to_owned());
    }

    fn err(&self, line: &str) {
        self.push(format!("err: {line}"));
    }
}
