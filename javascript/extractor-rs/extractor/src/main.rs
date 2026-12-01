//! Entry point of the CodeQL JavaScript/TypeScript extractor. Extraction modes are not implemented
//! yet; the Java extractor remains the active implementation.

#![forbid(unsafe_code)]

use std::process::ExitCode;

const USAGE: &str = "\
Usage: codeql-extractor-javascript [--help | --version]

Extraction modes are not implemented yet.
";

fn main() -> ExitCode {
    match std::env::args_os()
        .nth(1)
        .as_deref()
        .and_then(|a| a.to_str())
    {
        Some("--help") => {
            print!("{USAGE}");
            ExitCode::SUCCESS
        }
        Some("--version") => {
            println!("codeql-extractor-javascript {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        _ => {
            eprint!("{USAGE}");
            ExitCode::from(2)
        }
    }
}
