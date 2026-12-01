//! Entry point of the CodeQL JavaScript/TypeScript extractor. Extraction modes are not implemented
//! yet; the Java extractor remains the active implementation.

#![forbid(unsafe_code)]

use std::process::ExitCode;

use codeql_js_extractor::driver::autobuild::discover_only;
use codeql_js_extractor::driver::config::Env;
use codeql_js_extractor::driver::output::StdOutput;

const USAGE: &str = "\
Usage: codeql-extractor-javascript [--help | --version]
       codeql-extractor-javascript file-worker

file-worker: extracts the files the Java extractor requests on standard input.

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
        // Hidden: prints the files a database extraction would extract, in order (for testing).
        Some("autobuild")
            if std::env::args_os().nth(2).as_deref() == Some("--discover-only".as_ref()) =>
        {
            let status = discover_only(&Env::system(), &StdOutput);
            ExitCode::from(u8::try_from(status).unwrap_or(1))
        }
        Some("file-worker") => {
            let result = codeql_js_extractor::file_worker::serve(
                std::io::stdin().lock(),
                std::io::stdout().lock(),
            );
            if let Err(e) = result {
                eprintln!("{e}");
                return ExitCode::FAILURE;
            }
            ExitCode::SUCCESS
        }
        _ => {
            eprint!("{USAGE}");
            ExitCode::from(2)
        }
    }
}
