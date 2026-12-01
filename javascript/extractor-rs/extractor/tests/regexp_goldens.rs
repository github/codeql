//! Checks the regular expression facts of the Java extractor's golden TRAP files
//! (`javascript/extractor/tests/*/output/trap`) against the Rust `RegExpExtractor`.
//!
//! For every regular expression the Java extractor extracted, the inputs of
//! `RegExpExtractor#extract` are reconstructed from the golden TRAP and the input file the way
//! `ASTExtractor` builds them: the pattern and flags (from `literals`), the source map (from the
//! raw literal or, for string concatenations, the source text of the expression and the
//! positions of its operands) and the start position. The facts written by the Rust extractor
//! must equal the golden ones, in the same order, up to the numbering of labels.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

use codeql_js_extractor::extract::regexp::extract;
use codeql_js_extractor::extract::source_map::{
    OffsetTranslation, Position, SourceMap, make_string_literal_offsets,
};
use codeql_js_trap::{LocationManager, PathTransformer, TrapWriter};

#[derive(Debug)]
pub enum Entry {
    Fresh(u32),
    Global(u32),
    Tuple(String, Vec<Val>),
}

#[derive(Debug, Clone)]
pub enum Val {
    Label(u32),
    Str(String),
    Other(String),
}

/// Parses TRAP text as written by the Java `TrapWriter`.
pub fn parse_trap(text: &str) -> Vec<Entry> {
    let b = text.as_bytes();
    let mut i = 0;
    let mut entries = Vec::new();
    let label = |i: &mut usize| {
        let start = *i;
        while b[*i].is_ascii_digit() {
            *i += 1;
        }
        text[start..*i].parse::<u32>().unwrap()
    };
    let string = |i: &mut usize| {
        // At the opening quote; `""` is an escaped quote.
        let mut s = String::new();
        *i += 1;
        loop {
            let end = *i + text[*i..].find('"').unwrap();
            s.push_str(&text[*i..end]);
            *i = end + 1;
            if b.get(*i) == Some(&b'"') {
                s.push('"');
                *i += 1;
            } else {
                return s;
            }
        }
    };
    while i < b.len() {
        match b[i] {
            b'\n' => i += 1,
            b'/' if b.get(i + 1) == Some(&b'/') => i += text[i..].find('\n').unwrap_or(b.len() - i),
            b'#' => {
                i += 1;
                let id = label(&mut i);
                if text[i..].starts_with("=*") {
                    i += 2;
                    entries.push(Entry::Fresh(id));
                } else {
                    assert!(text[i..].starts_with("=@"), "bad label definition at {i}");
                    i += 2;
                    string(&mut i);
                    entries.push(Entry::Global(id));
                }
            }
            _ => {
                let open = i + text[i..].find('(').unwrap();
                let name = text[i..open].to_owned();
                i = open + 1;
                let mut values = Vec::new();
                while b[i] != b')' {
                    if b[i] == b',' {
                        i += 1;
                    }
                    values.push(match b[i] {
                        b'#' => {
                            i += 1;
                            Val::Label(label(&mut i))
                        }
                        b'"' => Val::Str(string(&mut i)),
                        _ => {
                            let start = i;
                            while b[i] != b',' && b[i] != b')' {
                                i += 1;
                            }
                            Val::Other(text[start..i].to_owned())
                        }
                    });
                }
                i += 1;
                entries.push(Entry::Tuple(name, values));
            }
        }
    }
    entries
}

const REGEXP_RELATIONS: &[&str] = &[
    "regexpterm",
    "regexp_parse_errors",
    "is_greedy",
    "is_capture",
    "is_named_capture",
    "backref",
    "named_backref",
    "range_quantifier_lower_bound",
    "range_quantifier_upper_bound",
    "char_class_escape",
    "unicode_property_escapename",
    "unicode_property_escapevalue",
    "regexp_const_value",
    "is_inverted",
];

type Coords = (i32, i32, i32, i32);

/// `exprs` kinds (`@string_literal`, `@regexp_literal`).
const STRING_LITERAL: i32 = 4;
const REGEXP_LITERAL: i32 = 5;

fn int(v: &Val) -> i32 {
    match v {
        Val::Other(s) => s.parse().unwrap(),
        _ => panic!("expected a number, got {v:?}"),
    }
}

fn lbl(v: &Val) -> u32 {
    match v {
        Val::Label(l) => *l,
        _ => panic!("expected a label, got {v:?}"),
    }
}

fn locations(entries: &[Entry]) -> HashMap<u32, Coords> {
    let mut res = HashMap::new();
    for e in entries {
        if let Entry::Tuple(name, v) = e
            && name == "locations_default"
        {
            res.insert(lbl(&v[0]), (int(&v[2]), int(&v[3]), int(&v[4]), int(&v[5])));
        }
    }
    res
}

/// The regular expression facts from `entries[start..]`, with term and error labels numbered by
/// definition order and location labels replaced by their coordinates.
fn normalise(
    entries: &[Entry],
    start: usize,
    locs: &HashMap<u32, Coords>,
    parent: u32,
) -> Vec<String> {
    let mut names: HashMap<u32, usize> = HashMap::new();
    let mut facts = Vec::new();
    for (i, e) in entries.iter().enumerate().skip(start) {
        match e {
            Entry::Fresh(id) => {
                let n = names.len();
                names.insert(*id, n);
            }
            Entry::Global(_) => {}
            Entry::Tuple(name, v) => {
                let ours = REGEXP_RELATIONS.contains(&name.as_str())
                    || name == "locations_default"
                    || (name == "hasLocation" && names.contains_key(&lbl(&v[0])));
                let new_root =
                    name == "regexpterm" && i > start + 1 && !names.contains_key(&lbl(&v[2]));
                if !ours || new_root {
                    break;
                }
                if name == "locations_default" {
                    continue;
                }
                let vals: Vec<String> = v
                    .iter()
                    .map(|v| match v {
                        Val::Label(l) if names.contains_key(l) => format!("t{}", names[l]),
                        Val::Label(l) if *l == parent => "parent".to_owned(),
                        Val::Label(l) => match locs.get(l) {
                            Some(c) => format!("loc{c:?}"),
                            None => format!("unknown#{l}"),
                        },
                        Val::Str(s) => format!("{s:?}"),
                        Val::Other(s) => s.clone(),
                    })
                    .collect();
                facts.push(format!("{name}({})", vals.join(",")));
            }
        }
    }
    facts
}

/// The UTF-16 offsets of the line starts of a source file, with the JavaScript line terminators.
fn line_starts(text: &[u16]) -> Vec<usize> {
    let mut starts = vec![0];
    let mut i = 0;
    while i < text.len() {
        match text[i] {
            0x0D if text.get(i + 1) == Some(&0x0A) => {
                i += 1;
                starts.push(i + 1);
            }
            0x0A | 0x0D | 0x2028 | 0x2029 => starts.push(i + 1),
            _ => {}
        }
        i += 1;
    }
    starts
}

fn utf16(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

/// The inputs of one `RegExpExtractor#extract` call.
struct Call {
    src: Vec<u16>,
    source_map: SourceMap,
    speculative: bool,
    flags: String,
}

struct Golden<'a> {
    entries: &'a [Entry],
    locs: HashMap<u32, Coords>,
    has_location: HashMap<u32, u32>,
    literals: HashMap<u32, (String, String)>,
    children: HashMap<(u32, i32), u32>,
    /// The `exprs` kind of each expression.
    kinds: HashMap<u32, i32>,
    source: Vec<u16>,
    line_starts: Vec<usize>,
}

impl Golden<'_> {
    fn coords(&self, label: u32) -> Coords {
        self.locs[&self.has_location[&label]]
    }

    fn offset(&self, line: i32, column: i32) -> usize {
        self.line_starts[line as usize - 1] + column as usize - 1
    }

    /// Port of `ASTExtractor.V#getStringConcatResult` on the golden facts.
    fn concat(&self, label: u32) -> Option<(Vec<u16>, OffsetTranslation)> {
        if let Some((value, raw)) = self.literals.get(&label) {
            if self.kinds.get(&label) != Some(&STRING_LITERAL) {
                return None;
            }
            return Some((utf16(value), make_string_literal_offsets(&utf16(raw))));
        }
        let left = *self.children.get(&(label, 0))?;
        let right = *self.children.get(&(label, 1))?;
        let (mut str, l) = self.concat(left)?;
        let (rstr, r) = self.concat(right)?;
        let (ll, lc, _, _) = self.coords(left);
        let (rl, rc, _, _) = self.coords(right);
        let delta = self.offset(rl, rc) as i32 - self.offset(ll, lc) as i32;
        let offset = str.len() as i32;
        str.extend(rstr);
        Some((str, l.append(&r, offset, delta)))
    }

    /// The call `ASTExtractor` made for the expression `label`.
    fn call(&self, label: u32) -> Call {
        let (sl, sc, el, ec) = self.coords(label);
        let start_pos = Position::new(sl, sc, 0);
        if let Some((value, raw)) = self.literals.get(&label) {
            let raw16 = utf16(raw);
            if self.kinds.get(&label) == Some(&REGEXP_LITERAL) {
                let slash = raw.rfind('/').unwrap();
                let mut offsets = OffsetTranslation::new();
                offsets.set(0, 1);
                return Call {
                    src: utf16(&raw[1..slash]),
                    source_map: SourceMap::from_text(&raw16)
                        .offset_by(0, offsets)
                        .with_start_pos(start_pos),
                    speculative: false,
                    flags: raw[slash..].to_owned(),
                };
            }
            return Call {
                src: utf16(value),
                source_map: SourceMap::from_text(&raw16)
                    .offset_by(0, make_string_literal_offsets(&raw16))
                    .with_start_pos(start_pos),
                speculative: true,
                flags: String::new(),
            };
        }
        let (src, offsets) = self.concat(label).expect("a string concatenation");
        let text = &self.source[self.offset(sl, sc)..=self.offset(el, ec)];
        Call {
            src,
            source_map: SourceMap::from_text(text)
                .offset_by(0, offsets)
                .with_start_pos(start_pos),
            speculative: true,
            flags: String::new(),
        }
    }
}

/// Runs the Rust extractor on `call` and returns its normalised facts.
fn rust_facts(call: &Call) -> Vec<String> {
    let mut tw = TrapWriter::in_memory(Arc::new(PathTransformer::new(None, false)));
    let file = tw.fresh_label();
    let mut lm = LocationManager::new(PathBuf::from("test.js"), file);
    let parent = tw.fresh_label();
    extract(
        &mut tw,
        &mut lm,
        &call.src,
        &call.source_map,
        parent,
        call.speculative,
        &call.flags,
    )
    .unwrap();
    let text = String::from_utf8(tw.finish().unwrap()).unwrap();
    let entries = parse_trap(&text);
    normalise(&entries, 2, &locations(&entries), parent.id())
}

/// The result of [`check`].
pub struct Checked {
    pub regexps: usize,
    /// How many of the regular expressions are folded string concatenations.
    pub concatenations: usize,
    pub mismatches: Vec<String>,
}

/// Compares the regular expression facts of one golden TRAP file of the source file with
/// contents `source`.
pub fn check(trap: &str, source: &str) -> Checked {
    let entries = parse_trap(trap);
    let mut golden = Golden {
        entries: &entries,
        locs: locations(&entries),
        has_location: HashMap::new(),
        literals: HashMap::new(),
        children: HashMap::new(),
        kinds: HashMap::new(),
        source: utf16(source),
        line_starts: Vec::new(),
    };
    golden.line_starts = line_starts(&golden.source);
    let mut terms = HashSet::new();
    for e in &entries {
        if let Entry::Tuple(name, v) = e {
            match name.as_str() {
                "hasLocation" => {
                    golden.has_location.insert(lbl(&v[0]), lbl(&v[1]));
                }
                "literals" => {
                    if let (Val::Str(value), Val::Str(raw)) = (&v[0], &v[1]) {
                        golden
                            .literals
                            .insert(lbl(&v[2]), (value.clone(), raw.clone()));
                    }
                }
                "exprs" => {
                    golden.children.insert((lbl(&v[2]), int(&v[3])), lbl(&v[0]));
                    golden.kinds.insert(lbl(&v[0]), int(&v[1]));
                }
                "regexpterm" => {
                    terms.insert(lbl(&v[0]));
                }
                _ => {}
            }
        }
    }
    let mut regexps = 0;
    let mut concatenations = 0;
    let mut mismatches = Vec::new();
    for (i, e) in golden.entries.iter().enumerate() {
        let Entry::Tuple(name, v) = e else { continue };
        if name != "regexpterm" || terms.contains(&lbl(&v[2])) {
            continue;
        }
        let parent = lbl(&v[2]);
        assert!(
            matches!(entries[i - 1], Entry::Fresh(_)),
            "root label defined"
        );
        let expected = normalise(&entries, i - 1, &golden.locs, parent);
        let actual = rust_facts(&golden.call(parent));
        regexps += 1;
        if !golden.literals.contains_key(&parent) {
            concatenations += 1;
        }
        if expected != actual {
            mismatches.push(format!(
                "regexp at #{parent}:\n  java: {expected:?}\n  rust: {actual:?}"
            ));
        }
    }
    Checked {
        regexps,
        concatenations,
        mismatches,
    }
}

#[test]
fn goldens() {
    let tests = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../extractor/tests");
    let mut files = 0;
    let mut regexps = 0;
    let mut failures = Vec::new();
    for suite in std::fs::read_dir(&tests).unwrap() {
        let suite = suite.unwrap().path();
        let Ok(traps) = std::fs::read_dir(suite.join("output/trap")) else {
            continue;
        };
        for trap in traps {
            let trap = trap.unwrap().path();
            let trap_text = std::fs::read_to_string(&trap).unwrap();
            if !trap_text.contains("\nregexpterm(") {
                continue;
            }
            let name = trap.file_name().unwrap().to_str().unwrap();
            if name == "surrogates.js.trap" {
                // The golden TRAP writes unpaired surrogates in string values as `?`, so the
                // values cannot be reconstructed from it.
                continue;
            }
            let input = suite
                .join("input")
                .join(name.strip_suffix(".trap").unwrap());
            let Ok(source) = std::fs::read_to_string(&input) else {
                // Inputs in other encodings.
                continue;
            };
            let checked = check(&trap_text, &source);
            files += 1;
            regexps += checked.regexps;
            failures.extend(
                checked
                    .mismatches
                    .into_iter()
                    .map(|m| format!("{}: {m}", trap.display())),
            );
        }
    }
    assert!(
        files > 70 && regexps > 200,
        "{files} files, {regexps} regexps"
    );
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
