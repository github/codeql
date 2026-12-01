//! Entry point of the CodeQL JavaScript/TypeScript extractor.

#![forbid(unsafe_code)]

use std::process::ExitCode;

use codeql_js_extractor::driver::autobuild::{autobuild, discover_only};
use codeql_js_extractor::driver::config::Env;
use codeql_js_extractor::driver::output::StdOutput;
use codeql_js_extractor::ts_wrapper;

const USAGE: &str = "\
Usage: codeql-extractor-javascript [--help | --version]
       codeql-extractor-javascript autobuild
       codeql-extractor-javascript extract [OPTIONS] FILE...
       codeql-extractor-javascript file-worker
       codeql-extractor-javascript typescript-parser-wrapper [FILE]

autobuild: extracts the source root (the working directory) into the database being created
(the entry point of `codeql database create`, configured by the environment).

extract: extracts the given files and directories (the standalone extractor that `codeql test
run` uses; `extract --help` lists the options).

file-worker: extracts the files the Java extractor requests on standard input.

typescript-parser-wrapper: the TypeScript parser of the Java extractor. Parses FILE, or answers
the extractor's requests on standard input, printing JSON syntax trees.
";

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let args: Vec<_> = args.iter().map(|a| a.to_str()).collect();
    match args[..] {
        [Some("--help"), ..] => {
            print!("{USAGE}");
            ExitCode::SUCCESS
        }
        [Some("--version"), ..] => {
            println!("codeql-extractor-javascript {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        // Hidden: prints the files a database extraction would extract, in order (for testing).
        [Some("autobuild"), Some("--discover-only"), ..] => {
            let status = discover_only(&Env::system(), &StdOutput);
            ExitCode::from(u8::try_from(status).unwrap_or(1))
        }
        [Some("autobuild")] => {
            let status = autobuild(&Env::system(), &StdOutput);
            ExitCode::from(u8::try_from(status).unwrap_or(1))
        }
        [Some("extract"), ..] => {
            // Java receives the arguments as strings; file names that are not Unicode are
            // replaced lossily.
            let args = std::env::args_os()
                .skip(2)
                .map(|a| a.to_string_lossy().into_owned())
                .collect();
            let status = codeql_js_extractor::driver::main::main(args, &Env::system(), &StdOutput);
            ExitCode::from(u8::try_from(status).unwrap_or(1))
        }
        [Some("file-worker"), ..] => report(codeql_js_extractor::file_worker::serve(
            std::io::stdin().lock(),
            std::io::stdout().lock(),
        )),
        [Some("typescript-parser-wrapper")] => report(ts_wrapper::serve(
            std::io::stdin().lock(),
            std::io::stdout().lock(),
        )),
        [Some("typescript-parser-wrapper"), Some(file)] => {
            report(ts_wrapper::parse_one(file).map(|ast| println!("{ast}")))
        }
        _ => {
            eprint!("{USAGE}");
            ExitCode::from(2)
        }
    }
}

/// Exits with status 1 on failure, as the Node.js wrapper did on an uncaught exception.
fn report<E: std::fmt::Display>(result: Result<(), E>) -> ExitCode {
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
