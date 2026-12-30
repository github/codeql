use clap::Parser;
use std::io::Read;

#[derive(Parser)]
#[clap(
    name = "node-types-yaml",
    about = "Convert Tree-sitter JSON node-types to YAML"
)]
struct Cli {
    /// Input file (reads from stdin if not provided)
    input: Option<String>,
}

fn main() {
    let args = Cli::parse();

    let input = if let Some(path) = &args.input {
        std::fs::read_to_string(path).unwrap_or_else(|e| {
            eprintln!("Error reading {path}: {e}");
            std::process::exit(1);
        })
    } else {
        let mut buf = String::new();
        std::io::stdin()
            .read_to_string(&mut buf)
            .unwrap_or_else(|e| {
                eprintln!("Error reading stdin: {e}");
                std::process::exit(1);
            });
        buf
    };

    let result = yeast::node_types_yaml::convert_from_json(&input);

    match result {
        Ok(output) => print!("{output}"),
        Err(e) => {
            eprintln!("Error: {e}");
            std::process::exit(1);
        }
    }
}
