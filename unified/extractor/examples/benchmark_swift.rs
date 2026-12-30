//! Benchmark the in-process Swift front end on files listed in a manifest:
//! ```sh
//! cargo run --release -p codeql-extractor-unified --example benchmark_swift -- files.list
//! ```
//! Preloads sources, warms up once, then reports each measured iteration as CSV.

use std::fs;
use std::hint::black_box;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use clap::Parser;

#[allow(dead_code)]
#[path = "../src/languages/mod.rs"]
mod languages;

#[derive(Parser)]
struct Options {
    file_list: PathBuf,
    #[arg(long, default_value_t = 5)]
    iterations: usize,
}

fn main() {
    let options = Options::parse();
    let sources: Vec<String> = fs::read_to_string(options.file_list)
        .unwrap()
        .lines()
        .map(|path| fs::read_to_string(path).unwrap())
        .collect();
    let language = languages::all_language_specs().remove(0);
    eprintln!(
        "{} files, {} source bytes",
        sources.len(),
        sources.iter().map(String::len).sum::<usize>()
    );
    println!("iteration,parse_json_ms,adapt_ms,desugar_ms,total_ms,json_bytes,nodes");
    for iteration in 0..=options.iterations {
        let mut parse_time = Duration::ZERO;
        let mut adapt_time = Duration::ZERO;
        let mut desugar_time = Duration::ZERO;
        let mut json_bytes = 0;
        let mut nodes = 0;
        let total = Instant::now();
        for source in &sources {
            let start = Instant::now();
            let json = swift_syntax_rs::parse_to_json(black_box(source)).unwrap();
            parse_time += start.elapsed();
            json_bytes += json.len();

            let start = Instant::now();
            let mut adapted = languages::swift_adapter::json_to_ast(&json).unwrap();
            adapted.ast.set_source(source.as_bytes().to_vec());
            drop(json);
            adapt_time += start.elapsed();

            let start = Instant::now();
            let ast = language.desugar(adapted.ast).unwrap();
            nodes += ast.nodes().len();
            drop(black_box(ast));
            drop(adapted.extras);
            desugar_time += start.elapsed();
        }
        let total_time = total.elapsed();
        if iteration != 0 {
            println!(
                "{iteration},{:.3},{:.3},{:.3},{:.3},{json_bytes},{nodes}",
                parse_time.as_secs_f64() * 1000.0,
                adapt_time.as_secs_f64() * 1000.0,
                desugar_time.as_secs_f64() * 1000.0,
                total_time.as_secs_f64() * 1000.0,
            );
        }
    }
}
