//! Differential test driver: compares the jcorn port's AST dumps with JDUMP's.
//!
//! ```text
//! cargo run --release -p codeql-js-parser --example jcorn_diff -- [--legacy] [--out DIR] [--jobs N] JDUMP.jsonl...
//! ```
//!
//! Reads JDUMP output (see the harness's `jdump/README.md`), re-parses the `source` of every jcorn
//! line with the same source type and file extension, and compares `ast::dump::to_json` with the
//! Java dump byte for byte. `--legacy` matches JDUMP's `--legacy` (`ExtractorConfig(false)`).
//! Mismatches are written to `DIR/<n>.{java,rust}.json` with an index in `DIR/mismatches.tsv`.
//!
//! With `--bench`, it only times parsing (one thread, no dumps).
//!
//! With `--first-attempt DIR`, it instead writes `DIR/input.tsv` (source type, extension and base64
//! source per line) and `DIR/rust.txt`, the outcome of the parser's first attempt (`OK` or `ERR`
//! with the message), for comparison with a Java program that runs `JcornWrapper`'s first attempt.

use std::io::{BufRead, BufReader, Write};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::Mutex;

use codeql_js_ast::dump::to_json;
use codeql_js_parser::jcorn::{Config, STACK_SIZE, SourceType, first_attempt, parse};

struct Case {
    file: String,
    source_type: SourceType,
    java: String,
}

enum Outcome {
    Match,
    Mismatch(String),
    Crash(String),
}

fn main() {
    let mut legacy = false;
    let mut out: Option<PathBuf> = None;
    let mut jobs = 8;
    let mut first: Option<PathBuf> = None;
    let mut bench = false;
    let mut inputs = Vec::new();
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--legacy" => legacy = true,
            "--out" => out = args.next().map(PathBuf::from),
            "--bench" => bench = true,
            "--first-attempt" => first = args.next().map(PathBuf::from),
            "--jobs" => jobs = args.next().and_then(|j| j.parse().ok()).unwrap_or(8),
            _ => inputs.push(a),
        }
    }
    let config = Config::new(!legacy);
    let mut cases = Vec::new();
    for input in &inputs {
        let f = std::fs::File::open(input).unwrap_or_else(|e| panic!("{input}: {e}"));
        for line in BufReader::new(f).lines() {
            let line = line.expect("read");
            if let Some(case) = read_case(&line) {
                cases.push(case);
            }
        }
    }
    if bench {
        run_bench(&config, &cases);
        return;
    }
    if let Some(dir) = first {
        write_first_attempts(&config, &cases, &dir);
        return;
    }
    if let Some(dir) = &out {
        std::fs::create_dir_all(dir).expect("create output dir");
    }
    let mut results = run_all(&config, &cases, jobs);
    results.sort_by_key(|(i, _)| *i);
    let (mut matches, mut mismatches, mut crashes) = (0, 0, 0);
    let mut index = out
        .as_ref()
        .map(|d| std::fs::File::create(d.join("mismatches.tsv")).expect("index"));
    for (i, outcome) in &results {
        let case = &cases[*i];
        match outcome {
            Outcome::Match => matches += 1,
            Outcome::Mismatch(rust) => {
                mismatches += 1;
                let at = first_difference(&case.java, rust);
                if let (Some(dir), Some(index)) = (&out, index.as_mut()) {
                    std::fs::write(dir.join(format!("{i}.java.json")), &case.java).expect("write");
                    std::fs::write(dir.join(format!("{i}.rust.json")), rust).expect("write");
                    let ctx = |s: &str| {
                        let start = s.floor_char_boundary(at.saturating_sub(80));
                        let end = s.floor_char_boundary((at + 80).min(s.len()));
                        s[start..end].replace(['\t', '\n'], " ")
                    };
                    writeln!(
                        index,
                        "{i}\tmismatch\t{}\t{at}\t{}\t{}",
                        case.file,
                        ctx(&case.java),
                        ctx(rust)
                    )
                    .expect("write");
                }
            }
            Outcome::Crash(msg) => {
                crashes += 1;
                if let Some(index) = index.as_mut() {
                    writeln!(
                        index,
                        "{i}\tcrash\t{}\t{}",
                        case.file,
                        msg.replace(['\t', '\n'], " ")
                    )
                    .expect("write");
                }
            }
        }
    }
    println!(
        "jcorn files: {}  match: {matches}  mismatch: {mismatches}  crash: {crashes}",
        results.len()
    );
}

/// Times parsing all cases on one thread.
fn run_bench(config: &Config, cases: &[Case]) {
    let sources: Vec<(SourceType, &str, String)> = cases
        .iter()
        .map(|c| {
            let source = decode_json_string(&c.java, "{\"source\":".len()).unwrap_or_default();
            (c.source_type, extension(&c.file), source)
        })
        .collect();
    let bytes: u32 = sources.iter().map(|(_, _, s)| s.len() as u32).sum();
    let elapsed = std::thread::scope(|s| {
        std::thread::Builder::new()
            .stack_size(STACK_SIZE)
            .spawn_scoped(s, || {
                let start = std::time::Instant::now();
                let mut slowest = Vec::new();
                for (i, (st, ext, src)) in sources.iter().enumerate() {
                    let t = std::time::Instant::now();
                    let _ = parse(config, *st, ext, src.as_str().into());
                    slowest.push((t.elapsed(), i));
                }
                let elapsed = start.elapsed();
                slowest.sort();
                for (t, i) in slowest.iter().rev().take(5) {
                    println!("{t:?}\t{} bytes\t{}", sources[*i].2.len(), cases[*i].file);
                }
                elapsed
            })
            .expect("spawn")
            .join()
            .expect("join")
    });
    println!(
        "parsed {} files, {:.1} MB in {:.2} s ({:.1} MB/s)",
        sources.len(),
        f64::from(bytes) / 1e6,
        elapsed.as_secs_f64(),
        f64::from(bytes) / 1e6 / elapsed.as_secs_f64()
    );
}

/// Runs all cases on `jobs` threads with large stacks.
fn run_all(config: &Config, cases: &[Case], jobs: usize) -> Vec<(usize, Outcome)> {
    // Panics are reported per file; keep the default hook from printing each of them.
    std::panic::set_hook(Box::new(|_| {}));
    let next = Mutex::new(0usize);
    let results = Mutex::new(Vec::new());
    std::thread::scope(|s| {
        for _ in 0..jobs {
            let (next, results) = (&next, &results);
            std::thread::Builder::new()
                .stack_size(STACK_SIZE)
                .spawn_scoped(s, move || {
                    loop {
                        let i = {
                            let mut n = next.lock().expect("lock");
                            let i = *n;
                            *n += 1;
                            i
                        };
                        let Some(case) = cases.get(i) else { break };
                        let outcome = run(config, case);
                        results.lock().expect("lock").push((i, outcome));
                    }
                })
                .expect("spawn");
        }
    });
    results.into_inner().expect("lock")
}

fn run(config: &Config, case: &Case) -> Outcome {
    let Some(source) = decode_json_string(&case.java, "{\"source\":".len()) else {
        return Outcome::Crash("cannot decode the source of the Java dump".into());
    };
    let ext = extension(&case.file);
    let result = catch_unwind(AssertUnwindSafe(|| {
        parse(config, case.source_type, ext, source.into()).map(|r| to_json(&r))
    }));
    match result {
        Ok(Ok(rust)) if rust == case.java => Outcome::Match,
        Ok(Ok(rust)) => Outcome::Mismatch(rust),
        Ok(Err(crash)) => Outcome::Crash(crash.to_string()),
        Err(panic) => Outcome::Crash(
            panic
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| panic.downcast_ref::<&str>().map(|s| (*s).to_owned()))
                .unwrap_or_default(),
        ),
    }
}

fn extension(file: &str) -> &str {
    let name_start = file.rfind('/').map_or(0, |i| i + 1);
    file[name_start..]
        .rfind('.')
        .map_or("", |i| &file[name_start + i..])
}

fn write_first_attempts(config: &Config, cases: &[Case], dir: &std::path::Path) {
    std::fs::create_dir_all(dir).expect("create output dir");
    let mut input =
        std::io::BufWriter::new(std::fs::File::create(dir.join("input.tsv")).expect("create"));
    let mut rust =
        std::io::BufWriter::new(std::fs::File::create(dir.join("rust.txt")).expect("create"));
    for case in cases {
        let source = decode_json_string(&case.java, "{\"source\":".len()).unwrap_or_default();
        let ext = extension(&case.file);
        writeln!(
            input,
            "{}\t{ext}\t{}",
            case.source_type.java_name(),
            base64(source.as_bytes())
        )
        .expect("write");
        let outcome = std::thread::scope(|s| {
            std::thread::Builder::new()
                .stack_size(STACK_SIZE)
                .spawn_scoped(s, || {
                    first_attempt(config, case.source_type, ext, source.as_str().into())
                })
                .expect("spawn")
                .join()
        });
        let line = match outcome {
            Ok(Ok(())) => "OK".to_owned(),
            Ok(Err(msg)) => format!("ERR {msg}"),
            Err(_) => "CRASH".to_owned(),
        };
        writeln!(rust, "{}", line.replace('\n', " ")).expect("write");
    }
}

fn base64(bytes: &[u8]) -> String {
    const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for k in 0..4 {
            if k <= chunk.len() {
                out.push(T[(n >> (18 - 6 * k)) as usize & 63] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// Parses a JDUMP line of a jcorn-parsed file.
fn read_case(line: &str) -> Option<Case> {
    if !line.contains(",\"parser\":\"jcorn\",") {
        return None;
    }
    let file = decode_json_string(line, "{\"file\":".len())?;
    let st = line.split(",\"sourceType\":\"").nth(1)?.split('"').next()?;
    let source_type = SourceType::from_java_name(st)?;
    let dump_start = line.find(",\"dump\":")? + ",\"dump\":".len();
    let java = line[dump_start..line.len() - 1].to_owned();
    Some(Case {
        file,
        source_type,
        java,
    })
}

/// Decodes the JSON string starting at byte `at` (lone surrogates become U+FFFD).
fn decode_json_string(s: &str, at: usize) -> Option<String> {
    let b = s.as_bytes();
    if b.get(at) != Some(&b'"') {
        return None;
    }
    let mut units: Vec<u16> = Vec::new();
    let mut i = at + 1;
    loop {
        match *b.get(i)? {
            b'"' => break,
            b'\\' => {
                i += 1;
                match *b.get(i)? {
                    b'u' => {
                        let hex = s.get(i + 1..i + 5)?;
                        units.push(u16::from_str_radix(hex, 16).ok()?);
                        i += 4;
                    }
                    b'n' => units.push(10),
                    b't' => units.push(9),
                    b'r' => units.push(13),
                    b'b' => units.push(8),
                    b'f' => units.push(12),
                    c => units.push(u16::from(c)),
                }
                i += 1;
            }
            _ => {
                let c = s[i..].chars().next()?;
                let mut buf = [0u16; 2];
                units.extend_from_slice(c.encode_utf16(&mut buf));
                i += c.len_utf8();
            }
        }
    }
    Some(String::from_utf16_lossy(&units))
}

fn first_difference(a: &str, b: &str) -> usize {
    a.bytes()
        .zip(b.bytes())
        .position(|(x, y)| x != y)
        .unwrap_or_else(|| a.len().min(b.len()))
}
