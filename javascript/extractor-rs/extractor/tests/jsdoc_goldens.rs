//! Reproduces the `JSDoc` part of the Java extractor's golden TRAP files
//! (`javascript/extractor/tests/*/output/trap`).
//!
//! `JSDocExtractor` runs after the comments and tokens of a file have been extracted. The test
//! replays the golden TRAP up to the first `jsdoc` tuple (labels, global keys and emitted
//! locations) through a `LexicalExtractor` for the file's documentation comments (taken from the
//! `comments` tuples and their locations), runs [`jsdoc::extract`] and checks that the output
//! equals the golden text up to the AST's `toplevels` tuple.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use codeql_js_ast::{Ast, Comment, CommentKind, Position, SourceLocation};
use codeql_js_extractor::extract::jsdoc;
use codeql_js_extractor::extract::lexical::LexicalExtractor;
use codeql_js_extractor::extract::metrics::ExtractionMetrics;
use codeql_js_extractor::extract::textual::TextualExtractor;
use codeql_js_trap::{LocationManager, TrapWriter};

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

    // The documentation comments with their locations, as the parser produced them; only their
    // text, location and kind matter.
    let mut locations: HashMap<u32, [i32; 4]> = HashMap::new();
    let mut comment_locations: HashMap<u32, u32> = HashMap::new();
    let mut doc_comments: Vec<(u32, String)> = Vec::new();
    for (_, entry) in &entries[..section] {
        if let Entry::Tuple(name, values) = entry {
            match name.as_str() {
                "locations_default" => {
                    let coords = [1, 2, 3, 4].map(|i| values[i + 1].int());
                    locations.insert(values[0].label(), coords);
                }
                "hasLocation" => {
                    comment_locations.insert(values[0].label(), values[1].label());
                }
                // Java's LexicalExtractor drops the leading `*` of documentation comments.
                "comments" if values[1].int() == 2 => {
                    doc_comments.push((values[0].label(), format!("*{}", values[3].str())));
                }
                _ => {}
            }
        }
    }
    let mut ast = Ast::new(Arc::from(""));
    let mut comment_index = HashMap::new();
    let mut comments = Vec::new();
    for (i, (label, text)) in doc_comments.iter().enumerate() {
        let [sl, sc, el, ec] = locations[&comment_locations[label]];
        let raw = ast.alloc_text(&format!("/*{text}*/"));
        let start = Position::new(sl, sc - 1, -1);
        let loc = SourceLocation::new(raw, start, Position::new(el, ec, -1));
        let text = ast.alloc_text(text);
        let kind = CommentKind::Block;
        comments.push(Comment { loc, text, kind });
        comment_index.insert(*label, i);
    }

    // Replay the state the Java extractor had when it started extracting JSDoc: labels (the
    // comments' through the lexical extractor), global keys and emitted locations.
    let mut tw = TrapWriter::in_memory(Arc::default());
    let Entry::Global(file_id, file_key) = &entries[0].1 else {
        panic!("the file label comes first");
    };
    let file = tw.global_id(file_key);
    assert_eq!(file.id(), *file_id);
    let mut lm = LocationManager::new(PathBuf::new(), file);
    let mut metrics = ExtractionMetrics::new();
    let mut tx = TextualExtractor::new(&mut tw, &mut lm, "", false, &mut metrics, path);
    let mut lex = LexicalExtractor::new(&mut tx, &ast, &[], &comments);
    for (_, entry) in &entries[1..section] {
        match entry {
            Entry::Fresh(id) => {
                lex.textual().tw.bump_id_count(*id);
                let label = match comment_index.get(id) {
                    Some(&i) => lex.comment_label(i),
                    None => lex.textual().tw.fresh_label(),
                };
                assert_eq!(label.id(), *id);
            }
            Entry::Global(id, key) => {
                let tw = &mut *lex.textual().tw;
                tw.bump_id_count(*id);
                assert_eq!(tw.global_id(key).id(), *id);
            }
            Entry::Tuple(name, values) if name == "locations_default" => {
                let [sl, sc, el, ec] = locations[&values[0].label()];
                let tx = lex.textual();
                tx.lm.emit_locations_default(tx.tw, sl, sc, el, ec);
            }
            Entry::Tuple(..) => {}
        }
    }
    lex.textual().tw.write_comment(MARKER);
    jsdoc::extract(&mut lex).unwrap();
    drop(lex);
    drop(tx);
    let output = String::from_utf8(tw.finish().unwrap()).unwrap();
    let actual = &output[output.find(MARKER).unwrap() + MARKER.len() + 1..];

    // JSDoc extraction is followed by the AST's `toplevels` tuple.
    let start = entries[section].0;
    let end = entries[section..]
        .iter()
        .find(|(_, e)| tuple(e, "toplevels"))
        .expect("golden has a toplevels tuple")
        .0;
    assert_eq!(actual, &golden[start..end], "{}", path.display());
}

#[test]
fn jsdoc_goldens() {
    let tests = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../extractor/tests");
    for golden in GOLDENS {
        check_golden(&tests.join(golden));
    }
}
