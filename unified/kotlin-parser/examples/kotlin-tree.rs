#[path = "../test-runner/snapshot.rs"]
mod snapshot;

use kotlin_parser::{SyntaxSink, parse};
use std::ops::Range;
use std::{env, fs, hint::black_box, io, path::PathBuf, time::Instant};

struct Count;

impl SyntaxSink for Count {
    type Node = usize;

    fn node(&mut self, _: &str, _: Range<usize>, children: Vec<usize>) -> usize {
        1 + children.into_iter().sum::<usize>()
    }
}

fn main() {
    let mut args = env::args().skip(1);
    let mode = args.next().expect("expected dump or bench");
    let names = if mode == "bench" {
        io::read_to_string(io::stdin())
            .unwrap()
            .split_terminator('\0')
            .map(str::to_owned)
            .collect::<Vec<_>>()
    } else {
        args.collect()
    };
    let files: Vec<_> = names
        .into_iter()
        .map(PathBuf::from)
        .map(|path| {
            let script = path.extension().is_some_and(|ext| ext == "kts");
            (fs::read_to_string(path).unwrap(), script)
        })
        .collect();
    match mode.as_str() {
        "dump" => {
            for (text, script) in &files {
                println!("{}", snapshot::snapshot(text, *script));
            }
        }
        "bench" => {
            let run = || {
                files
                    .iter()
                    .map(|(text, script)| parse(black_box(text), *script, &mut Count))
                    .sum::<usize>()
            };
            let nodes = black_box(run());
            let mut times = Vec::new();
            for _ in 0..7 {
                let start = Instant::now();
                black_box(run());
                times.push(start.elapsed());
            }
            times.sort_unstable();
            let bytes: usize = files.iter().map(|(s, _)| s.len()).sum();
            #[allow(clippy::cast_precision_loss)]
            let throughput = bytes as f64 / (1024.0 * 1024.0) / times[3].as_secs_f64();
            println!(
                "{} files, {bytes} bytes, {nodes} nodes; median {:?} ({throughput:.1} MiB/s)",
                files.len(),
                times[3]
            );
        }
        _ => panic!("expected dump or bench"),
    }
}
