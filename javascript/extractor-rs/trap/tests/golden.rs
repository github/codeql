//! Reproduces the Java extractor's golden TRAP files (`javascript/extractor/tests/*/output/trap`)
//! with this crate: the path-dependent prelude is generated from the input file's path, and the
//! rest is replayed through the writer API (labels, keys, locations, tuples), which must yield
//! the same bytes.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use codeql_js_trap::layout::ProjectLayout;
use codeql_js_trap::paths::{normalise_path, real_path};
use codeql_js_trap::{Label, LocationManager, PathTransformer, TrapWriter, Value};

#[derive(Debug)]
enum Entry {
    Fresh(u32),
    Global(u32, String),
    Tuple(String, Vec<Val>),
}

#[derive(Debug)]
enum Val {
    Label(u32),
    Str(String),
    Int(i64),
    Double(f64),
    Bool(bool),
}

/// Parses TRAP text as written by the Java `TrapWriter`.
fn parse(text: &str) -> Vec<Entry> {
    let mut p = Parser { s: text, i: 0 };
    let mut entries = Vec::new();
    while p.i < text.len() {
        if p.eat("#") {
            let id = p.number() as u32;
            if p.eat("=*") {
                entries.push(Entry::Fresh(id));
            } else {
                assert!(p.eat("=@"), "bad label definition at {}", p.i);
                entries.push(Entry::Global(id, p.string()));
            }
        } else {
            let start = p.i;
            let open = start + text[start..].find('(').unwrap();
            p.i = open + 1;
            let mut values = Vec::new();
            while !p.eat(")") {
                p.eat(",");
                values.push(p.value());
            }
            entries.push(Entry::Tuple(text[start..open].to_owned(), values));
        }
        assert!(p.eat("\n"), "expected newline at {}", p.i);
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
        let rest = &self.s[self.i..];
        if rest.starts_with('"') {
            Val::Str(self.string())
        } else if self.eat("#") {
            Val::Label(self.number() as u32)
        } else if self.eat("true") {
            Val::Bool(true)
        } else if self.eat("false") {
            Val::Bool(false)
        } else {
            let len = rest.find([',', ')']).unwrap();
            self.i += len;
            let token = &rest[..len];
            if token.contains(['.', 'E']) {
                Val::Double(token.parse().unwrap())
            } else {
                Val::Int(token.parse().unwrap())
            }
        }
    }
}

/// `loc,{#F},sl,sc,el,ec`
fn location_key(key: &str) -> Option<(u32, [i32; 4])> {
    let rest = key.strip_prefix("loc,{#")?;
    let (file, rest) = rest.split_once("},")?;
    let coords: Vec<i32> = rest
        .split(',')
        .map(|n| n.parse().ok())
        .collect::<Option<_>>()?;
    Some((file.parse().ok()?, coords.try_into().ok()?))
}

fn reproduce(input: &Path, golden: &str, paths: &Arc<PathTransformer>) -> String {
    let mut tw = TrapWriter::in_memory(Arc::clone(paths));
    // The path-dependent prelude, as in `FileExtractor#extract`.
    let file_label = tw.populate_file(input);
    let mut locations = LocationManager::new(input.to_owned(), file_label);
    locations.emit_file_location(&mut tw, file_label, 0, 0, 0, 0);
    assert!(tw.bump_id_count(20_000));

    // Replay the content part, which starts with label #20000.
    let content = golden.find("\n#20000=").map_or("", |i| &golden[i + 1..]);
    let mut labels: HashMap<u32, Label> = HashMap::from([(file_label.id(), file_label)]);
    for entry in parse(content) {
        match entry {
            Entry::Fresh(id) => {
                let label = tw.fresh_label();
                assert_eq!(label.id(), id);
                labels.insert(id, label);
            }
            Entry::Global(id, key) => {
                let label = match location_key(&key) {
                    Some((file, [sl, sc, el, ec])) => tw.location(labels[&file], sl, sc, el, ec),
                    None => tw.global_id(&key),
                };
                assert_eq!(label.id(), id, "{key}");
                labels.insert(id, label);
            }
            Entry::Tuple(table, values) => {
                let values: Vec<Value<'_>> = values
                    .iter()
                    .map(|v| match v {
                        Val::Label(id) => labels[id].into(),
                        Val::Str(s) => Value::Str(s),
                        Val::Int(i) => Value::Int(*i),
                        Val::Double(d) => Value::Double(*d),
                        Val::Bool(b) => Value::Bool(*b),
                    })
                    .collect();
                tw.add_tuple(&table, &values);
            }
        }
    }
    String::from_utf8(tw.finish().unwrap()).unwrap()
}

fn find_file(dir: &Path, name: &std::ffi::OsStr) -> Option<PathBuf> {
    for entry in fs::read_dir(dir).ok()? {
        let path = entry.ok()?.path();
        if path.is_dir() {
            if let Some(found) = find_file(&path, name) {
                return Some(found);
            }
        } else if path.file_name() == Some(name) {
            return Some(path);
        }
    }
    None
}

#[test]
fn golden_trap_files() {
    let tests = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../extractor/tests");
    // The goldens' paths: `<tests>/<group>/input/<path>` maps to `/<path>`.
    let tests = real_path(&tests).unwrap();
    let layout = ProjectLayout::parse(
        &format!("{}/*/input//\n", normalise_path(&tests.to_string_lossy())),
        None,
    )
    .unwrap();
    let paths = Arc::new(PathTransformer::new(Some(layout), false));
    let mut goldens: Vec<PathBuf> = fs::read_dir(&tests)
        .unwrap()
        .filter_map(|group| {
            let dir = group.unwrap().path().join("output/trap");
            dir.is_dir().then(|| fs::read_dir(dir).unwrap())
        })
        .flatten()
        .map(|f| f.unwrap().path())
        .collect();
    goldens.sort();
    assert!(
        goldens.len() > 300,
        "found only {} golden files",
        goldens.len()
    );

    let mut failures = Vec::new();
    for golden_file in &goldens {
        // <group>/output/trap/<input name>.trap
        let group = golden_file.ancestors().nth(3).unwrap();
        let name = golden_file.file_stem().unwrap();
        let input = find_file(&group.join("input"), name)
            .unwrap_or_else(|| panic!("no input for {}", golden_file.display()));
        let golden = fs::read_to_string(golden_file).unwrap();
        let actual = reproduce(&input, &golden, &paths);
        if actual != golden {
            let line = actual
                .lines()
                .zip(golden.lines())
                .position(|(a, g)| a != g)
                .unwrap_or_else(|| actual.lines().count().min(golden.lines().count()));
            failures.push(format!(
                "{}: line {}: {:?} vs {:?}",
                golden_file.display(),
                line + 1,
                actual.lines().nth(line),
                golden.lines().nth(line)
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {} golden files differ:\n{}",
        failures.len(),
        goldens.len(),
        failures.join("\n")
    );
}
