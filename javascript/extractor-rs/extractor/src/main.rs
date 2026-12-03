//! Entry point of the CodeQL JavaScript/TypeScript extractor.

#![forbid(unsafe_code)]

use std::process::ExitCode;

use codeql_js_extractor::driver::autobuild::{autobuild, discover_only};
use codeql_js_extractor::driver::config::Env;
use codeql_js_extractor::driver::output::StdOutput;

// jemalloc instead of the system allocator: on large corpora, glibc's malloc used more CPU and
// had a higher peak RSS. Linux x86_64 only, see Cargo.toml.
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
#[global_allocator]
static GLOBAL: tikv_jemallocator::Jemalloc = tikv_jemallocator::Jemalloc;

const USAGE: &str = "\
Usage: codeql-extractor-javascript [--help | --version]
       codeql-extractor-javascript autobuild
       codeql-extractor-javascript extract [OPTIONS] FILE...

autobuild: extracts the source root (the working directory) into the database being created
(the entry point of `codeql database create`, configured by the environment).

extract: extracts the given files and directories (the standalone extractor that `codeql test
run` uses; `extract --help` lists the options).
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
        // Hidden: prints the static plan of a database extraction (for testing; see
        // `discover_only`).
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
        _ => {
            eprint!("{USAGE}");
            ExitCode::from(2)
        }
    }
}
