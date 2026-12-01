//! Reproduces the `JSDoc` part of the Java extractor's golden TRAP files
//! (`javascript/extractor/tests/*/output/trap`).
//!
//! `JSDocExtractor` runs after the comments and tokens of a file have been extracted. The test
//! replays the golden TRAP up to the first `jsdoc` tuple (labels, global keys and emitted
//! locations), runs [`jsdoc::extract`] on the file's documentation comments (taken from the
//! `comments` tuples and their locations) and checks that the output equals the golden text that
//! follows.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use codeql_js_extractor::extract::jsdoc::{self, DocComment};
use codeql_js_trap::{Label, LocationManager, TrapWriter};

const GOLDENS: &[&str] = &[
    "comments/output/trap/comments.js.trap",
    "comments/output/trap/jsdoc.js.trap",
    "externs/output/trap/Point.js.trap",
];

/// A TRAP comment separating the replayed prefix from the extracted output.
const MARKER: &str = "-- jsdoc --";

/// One line (or multi-line tuple) of TRAP text.
enum Entry {
    Fresh(u32),
    Global(u32, String),
    Tuple(String, Vec<Val>),
}

enum Val {
    Label(u32),
    Str(String),
    Int(i64),
}

impl Val {
    fn label(&self) -> u32 {
        match self {
            Val::Label(l) => *l,
            _ => panic!("expected a label"),
        }
    }

    fn int(&self) -> i32 {
        match self {
            Val::Int(i) => i32::try_from(*i).unwrap(),
            _ => panic!("expected an integer"),
        }
    }

    fn str(&self) -> &str {
        match self {
            Val::Str(s) => s,
            _ => panic!("expected a string"),
        }
    }
}

/// Parses TRAP text into entries with their start offsets.
fn parse(text: &str) -> Vec<(usize, Entry)> {
    let mut p = Parser { s: text, i: 0 };
    let mut entries = Vec::new();
    while p.i < text.len() {
        let start = p.i;
        let entry = if p.eat("#") {
            let id = p.number() as u32;
            if p.eat("=*") {
                Entry::Fresh(id)
            } else {
                assert!(p.eat("=@"));
                Entry::Global(id, p.string())
            }
        } else {
            let open = start + text[start..].find('(').unwrap();
            let name = text[start..open].to_owned();
            p.i = open + 1;
            let mut values = Vec::new();
            while !p.eat(")") {
                p.eat(",");
                values.push(p.value());
            }
            Entry::Tuple(name, values)
        };
        assert!(p.eat("\n"));
        entries.push((start, entry));
    }
    entries
}

struct Parser<'a> {
    s: &'a str,
    i: usize,
}

impl Parser<'_> {
    fn eat(&mut self, t: &str) -> bool {
        let found = self.s[self.i..].starts_with(t);
        if found {
            self.i += t.len();
        }
        found
    }

    fn number(&mut self) -> i64 {
        let rest = &self.s[self.i..];
        let len = rest
            .find(|c: char| !(c.is_ascii_digit() || c == '-'))
            .unwrap_or(rest.len());
        self.i += len;
        rest[..len].parse().unwrap()
    }

    fn string(&mut self) -> String {
        assert!(self.eat("\""));
        let mut result = String::new();
        loop {
            let rest = &self.s[self.i..];
            let q = rest.find('"').unwrap();
            result.push_str(&rest[..q]);
            self.i += q + 1;
            if !self.eat("\"") {
                return result;
            }
            result.push('"');
        }
    }

    fn value(&mut self) -> Val {
        if self.s[self.i..].starts_with('"') {
            Val::Str(self.string())
        } else if self.eat("#") {
            Val::Label(self.number() as u32)
        } else {
            Val::Int(self.number())
        }
    }
}

fn check_golden(path: &Path) {
    let golden = std::fs::read_to_string(path).unwrap();
    let entries = parse(&golden);
    let tuple = |e: &Entry, name: &str| matches!(e, Entry::Tuple(n, _) if n == name);
    let first_jsdoc = entries
        .iter()
        .position(|(_, e)| tuple(e, "jsdoc"))
        .expect("golden has jsdoc tuples");
    // The fresh label of the first `jsdoc` tuple starts the section.
    let section = first_jsdoc - 1;
    assert!(matches!(entries[section].1, Entry::Fresh(_)));

    // Replay the state the Java extractor had when it started extracting JSDoc.
    let mut tw = TrapWriter::in_memory(Arc::default());
    let mut lm: Option<LocationManager> = None;
    let mut labels: HashMap<u32, Label> = HashMap::new();
    let mut locations: HashMap<u32, [i32; 4]> = HashMap::new();
    let mut comment_locations: HashMap<u32, u32> = HashMap::new();
    let mut doc_comments: Vec<(u32, String)> = Vec::new();
    for (_, entry) in &entries[..section] {
        match entry {
            Entry::Fresh(id) => {
                tw.bump_id_count(*id);
                let label = tw.fresh_label();
                assert_eq!(label.id(), *id);
                labels.insert(*id, label);
            }
            Entry::Global(id, key) => {
                tw.bump_id_count(*id);
                let label = tw.global_id(key);
                assert_eq!(label.id(), *id);
                labels.insert(*id, label);
            }
            Entry::Tuple(name, values) => match name.as_str() {
                "locations_default" => {
                    let file = labels[&values[1].label()];
                    let coords = [1, 2, 3, 4].map(|i| values[i + 1].int());
                    locations.insert(values[0].label(), coords);
                    let lm = lm.get_or_insert_with(|| LocationManager::new(PathBuf::new(), file));
                    lm.emit_locations_default(&mut tw, coords[0], coords[1], coords[2], coords[3]);
                }
                "hasLocation" => {
                    comment_locations.insert(values[0].label(), values[1].label());
                }
                // Java's LexicalExtractor drops the leading `*` of documentation comments.
                "comments" if values[1].int() == 2 => {
                    doc_comments.push((values[0].label(), format!("*{}", values[3].str())));
                }
                _ => {}
            },
        }
    }
    let mut lm = lm.unwrap();

    let comments: Vec<_> = doc_comments
        .iter()
        .map(|(comment, text)| {
            let [sl, sc, el, ec] = locations[&comment_locations[comment]];
            DocComment {
                text,
                start: (sl, sc - 1),
                end: (el, ec),
                label: labels[comment],
            }
        })
        .collect();
    tw.write_comment(MARKER);
    jsdoc::extract(&mut tw, &mut lm, comments).unwrap();
    let output = String::from_utf8(tw.finish().unwrap()).unwrap();
    let actual = &output[output.find(MARKER).unwrap() + MARKER.len() + 1..];

    let start = entries[section].0;
    let expected = &golden[start..(start + actual.len()).min(golden.len())];
    assert_eq!(actual, expected, "{}", path.display());
    // The extracted section is complete: no JSDoc tuples follow.
    let end = entries.partition_point(|(offset, _)| *offset < start + actual.len());
    assert!(
        entries[end..]
            .iter()
            .all(|(_, e)| !matches!(e, Entry::Tuple(n, _) if n.starts_with("jsdoc"))),
        "{}: JSDoc tuples missing",
        path.display()
    );
}

#[test]
fn jsdoc_goldens() {
    let tests = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../extractor/tests");
    for golden in GOLDENS {
        check_golden(&tests.join(golden));
    }
}
