use kotlin_parser::{SyntaxSink, parse};
use std::fmt::Write;
use std::ops::Range;

struct Row {
    kind: String,
    range: Range<usize>,
    children: Vec<usize>,
}

#[derive(Default)]
struct Rows(Vec<Row>);

impl SyntaxSink for Rows {
    type Node = usize;

    fn node(&mut self, kind: &str, range: Range<usize>, children: Vec<usize>) -> usize {
        let index = self.0.len();
        self.0.push(Row {
            kind: kind.to_owned(),
            range,
            children,
        });
        index
    }
}

pub fn snapshot(source: &str, is_script: bool) -> String {
    let mut rows = Rows::default();
    let root = parse(source, is_script, &mut rows);
    let mut pending = vec![root];
    let mut out = String::new();
    while let Some(index) = pending.pop() {
        let row = &rows.0[index];
        writeln!(
            out,
            "{}\t{}\t{}\t{}",
            row.kind,
            row.range.start,
            row.range.end,
            row.children.len()
        )
        .unwrap();
        pending.extend(row.children.iter().rev());
    }
    out
}
