//! Prints the HTML parse dump (see `markup::html::dump`) of each file given on the command line,
//! for differential testing against the black-box characterisation tools of the Java extractor.
//! With `HTML_DUMP_TIMING` set, prints the parse time instead.

use codeql_js_extractor::markup::html;

fn main() {
    let timing = std::env::var_os("HTML_DUMP_TIMING").is_some();
    for path in std::env::args().skip(1) {
        let data = match std::fs::read(&path) {
            Ok(data) => data,
            Err(e) => {
                eprintln!("{path}: {e}");
                continue;
            }
        };
        let data = data.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&data);
        let text: Vec<u16> = String::from_utf8_lossy(data).encode_utf16().collect();
        let start = std::time::Instant::now();
        let doc = html::parse(&text);
        if timing {
            eprintln!("{:?} {path}", start.elapsed());
        } else {
            print!("{}", html::dump::dump(&path, &text, &doc));
        }
    }
}
