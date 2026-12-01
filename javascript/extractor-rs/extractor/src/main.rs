//! Entry point of the CodeQL JavaScript/TypeScript extractor. Extraction modes are not implemented
//! yet; the Java extractor remains the active implementation and runs this binary as its
//! TypeScript parser.

#![forbid(unsafe_code)]

use std::process::ExitCode;

use codeql_js_extractor::ts_wrapper;

const USAGE: &str = "\
Usage: codeql-extractor-javascript [--help | --version]
       codeql-extractor-javascript typescript-parser-wrapper [FILE]

typescript-parser-wrapper: the TypeScript parser of the Java extractor. Parses FILE, or answers
the extractor's requests on standard input, printing JSON syntax trees.

Extraction modes are not implemented yet.
";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["--help"] => {
            print!("{USAGE}");
            ExitCode::SUCCESS
        }
        ["--version"] => {
            println!("codeql-extractor-javascript {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        ["typescript-parser-wrapper"] => report(ts_wrapper::serve(
            std::io::stdin().lock(),
            std::io::stdout().lock(),
        )),
        ["typescript-parser-wrapper", file] => {
            report(ts_wrapper::parse_one(file).map(|ast| println!("{ast}")))
        }
        _ => {
            eprint!("{USAGE}");
            ExitCode::from(2)
        }
    }
}

/// Exits with status 1 on failure, as the Node.js wrapper did on an uncaught exception.
fn report(result: Result<(), ts_wrapper::Error>) -> ExitCode {
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
