//! Tests of the CFG extractor against the Java `CFGExtractor`.
//!
//! Each fixture `tests/cfg/<name>` is parsed with jcorn (or, for TypeScript, tsrs), whose ASTs
//! equal the Java parsers'. AST nodes are identified across the two sides by their index in the
//! rendering order of `codeql_js_ast::dump` (pre-order, fields sorted by name, shared nodes once),
//! in which the Java oracle that produced the expected files (frozen; it is not in the repository)
//! named the AST node of every local label of its TRAP. Nodes that `ASTExtractor` adds (default
//! constructors) are numbered after the original ones, in the order of the mutated tree; the
//! default-constructor pre-pass, which belongs to the AST extractor, is reproduced here.
//!
//! Both sides' CFG relations (`successor`, `guard_node`, `entry_cfg_node`, `exit_cfg_node` and the
//! locations of the synthetic nodes) are normalised to text, with AST labels named `n<index>`,
//! synthetic nodes named by their attributes, and location labels by their keys, and compared as
//! sorted lists, so that the comparison holds up to the numbering of labels.
//! `tests/cfg/<name>.cfg.expected` is the normalised CFG of the Java extractor.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use codeql_js_ast::dump::Value;
use codeql_js_ast::{Ast, NodeId, NodeType, ParseResult};
use codeql_js_extractor::extract::ast::{NULL_OBJECT_KEY, NodeLabels, add_default_constructors};
use codeql_js_extractor::extract::cfg::CfgExtractor;
use codeql_js_extractor::extract::metrics::ExtractionMetrics;
use codeql_js_extractor::extract::textual::TextualExtractor;
use codeql_js_parser::jcorn;
use codeql_js_trap::{LocationManager, PathTransformer, TrapWriter};

// ---------------------------------------------------------------------------------------------
// Dump order

/// Numbers the nodes reachable from `root` in the dump's rendering order, continuing after the
/// nodes numbered already.
fn number_nodes(ast: &Ast, root: NodeId, order: &mut HashMap<NodeId, usize>) {
    enum Work<'a> {
        Node(NodeId),
        Value(Value<'a>),
    }
    fn push_fields<'a>(mut fields: Vec<(&'static str, Value<'a>)>, stack: &mut Vec<Work<'a>>) {
        fields.sort_by_key(|(name, _)| *name);
        stack.extend(fields.into_iter().rev().map(|(_, v)| Work::Value(v)));
    }
    let mut seen = HashSet::new();
    let mut stack = vec![Work::Node(root)];
    while let Some(w) = stack.pop() {
        match w {
            Work::Node(id) => {
                if !seen.insert(id) {
                    continue;
                }
                let next = order.len();
                order.entry(id).or_insert(next);
                push_fields(ast.kind(id).fields(), &mut stack);
            }
            Work::Value(Value::Node(Some(id))) => stack.push(Work::Node(id)),
            Work::Value(Value::Nodes(ids)) => {
                stack.extend(ids.iter().rev().map(|&id| Work::Node(id)));
            }
            Work::Value(Value::OptNodes(ids)) => {
                stack.extend(ids.iter().rev().flatten().map(|&id| Work::Node(id)));
            }
            Work::Value(Value::Object(_, fields)) => push_fields(fields.fields(), &mut stack),
            Work::Value(_) => {}
        }
    }
}

// ---------------------------------------------------------------------------------------------
// TRAP parsing and normalisation

#[derive(Debug, Clone)]
enum Arg {
    Label(u32),
    Other(String),
}

#[derive(Default)]
struct Trap {
    keys: HashMap<u32, String>,
    tuples: Vec<(String, Vec<Arg>)>,
}

/// Parses TRAP text (label definitions and tuples; strings may span lines).
fn parse_trap(text: &str) -> Trap {
    let b = text.as_bytes();
    let mut i = 0;
    let mut trap = Trap::default();
    let number = |i: &mut usize| {
        let s = *i;
        while *i < b.len() && b[*i].is_ascii_digit() {
            *i += 1;
        }
        text[s..*i].parse::<u32>().unwrap()
    };
    let string = |i: &mut usize| {
        // at the opening quote
        let mut out = String::new();
        *i += 1;
        loop {
            let s = *i;
            while b[*i] != b'"' {
                *i += 1;
            }
            out.push_str(&text[s..*i]);
            if b.get(*i + 1) == Some(&b'"') {
                out.push('"');
                *i += 2;
            } else {
                *i += 1;
                return out;
            }
        }
    };
    while i < b.len() {
        match b[i] {
            b' ' | b'\n' | b'\r' | b'\t' => i += 1,
            b'/' if b.get(i + 1) == Some(&b'/') => {
                while i < b.len() && b[i] != b'\n' {
                    i += 1;
                }
            }
            b'#' => {
                i += 1;
                let n = number(&mut i);
                assert_eq!(b[i], b'=');
                i += 1;
                if b[i] == b'*' {
                    i += 1;
                } else {
                    assert_eq!(b[i], b'@');
                    i += 1;
                    let key = string(&mut i);
                    trap.keys.insert(n, key);
                }
            }
            _ => {
                let s = i;
                while b[i] != b'(' {
                    i += 1;
                }
                let rel = text[s..i].to_string();
                i += 1;
                let mut args = Vec::new();
                loop {
                    while b[i] == b' ' {
                        i += 1;
                    }
                    if b[i] == b')' {
                        i += 1;
                        break;
                    }
                    if b[i] == b'#' {
                        i += 1;
                        args.push(Arg::Label(number(&mut i)));
                    } else if b[i] == b'"' {
                        args.push(Arg::Other(format!("{:?}", string(&mut i))));
                    } else {
                        let s = i;
                        while b[i] != b',' && b[i] != b')' {
                            i += 1;
                        }
                        args.push(Arg::Other(text[s..i].to_string()));
                    }
                    if b[i] == b',' {
                        i += 1;
                    }
                }
                trap.tuples.push((rel, args));
            }
        }
    }
    trap
}

const CFG_RELATIONS: [&str; 4] = ["successor", "guard_node", "entry_cfg_node", "exit_cfg_node"];

/// The CFG relations of `trap` as sorted text lines. `names` names the AST node labels, the
/// toplevel and the file; other labels are synthetic CFG nodes (named by their attributes) or
/// keyed labels (named by their keys).
fn normalise(trap: &Trap, names: &HashMap<u32, String>) -> Vec<String> {
    fn key_name(trap: &Trap, names: &HashMap<u32, String>, key: &str) -> String {
        let mut out = String::new();
        let mut rest = key;
        while let Some(p) = rest.find("{#") {
            out.push_str(&rest[..p]);
            let end = rest[p..].find('}').unwrap() + p;
            let l: u32 = rest[p + 2..end].parse().unwrap();
            out.push('{');
            out.push_str(&plain_name(trap, names, l));
            out.push('}');
            rest = &rest[end + 1..];
        }
        out.push_str(rest);
        out
    }
    fn plain_name(trap: &Trap, names: &HashMap<u32, String>, l: u32) -> String {
        if let Some(n) = names.get(&l) {
            n.clone()
        } else if let Some(k) = trap.keys.get(&l) {
            key_name(trap, names, k)
        } else {
            format!("?{l}")
        }
    }
    let label = |a: &Arg| match a {
        Arg::Label(l) => *l,
        Arg::Other(o) => panic!("expected a label, got {o}"),
    };
    // synthetic nodes, in order of definition
    let mut synthetic: HashMap<u32, String> = HashMap::new();
    let mut ordinals: HashMap<String, usize> = HashMap::new();
    for (rel, args) in &trap.tuples {
        let base = match rel.as_str() {
            "entry_cfg_node" | "exit_cfg_node" => {
                format!(
                    "{}({})",
                    &rel[..rel.len() - 9],
                    plain_name(trap, names, label(&args[1]))
                )
            }
            "guard_node" => {
                let Arg::Other(kind) = &args[1] else { panic!() };
                format!("guard{kind}({})", plain_name(trap, names, label(&args[2])))
            }
            _ => continue,
        };
        let ord = ordinals.entry(base.clone()).or_default();
        *ord += 1;
        synthetic.insert(label(&args[0]), format!("{base}#{ord}"));
    }
    let name = |l: u32| {
        synthetic
            .get(&l)
            .cloned()
            .unwrap_or_else(|| plain_name(trap, names, l))
    };
    let mut lines = Vec::new();
    for (rel, args) in &trap.tuples {
        let keep = CFG_RELATIONS.contains(&rel.as_str())
            || rel == "hasLocation" && synthetic.contains_key(&label(&args[0]));
        if !keep {
            continue;
        }
        let mut line = format!("{rel}(");
        for (k, a) in args.iter().enumerate() {
            if k > 0 {
                line.push(',');
            }
            match a {
                Arg::Label(l) => line.push_str(&name(*l)),
                Arg::Other(o) => line.push_str(o),
            }
        }
        line.push(')');
        lines.push(line);
    }
    lines.sort();
    lines
}

// ---------------------------------------------------------------------------------------------
// Running both sides

/// The normalised CFG of the Rust extractor.
fn rust_cfg(mut result: ParseResult) -> Vec<String> {
    let root = result.root.expect("an AST");
    let mut order = HashMap::new();
    number_nodes(&result.ast, root, &mut order);
    add_default_constructors(&mut result.ast);
    let ast = &result.ast;
    number_nodes(ast, root, &mut order);

    let mut tw = TrapWriter::in_memory(Arc::new(PathTransformer::new(None, false)));
    let mut names: HashMap<u32, String> = HashMap::new();
    let file = tw.fresh_label();
    names.insert(file.id(), "file".into());
    let toplevel = tw.fresh_label();
    names.insert(toplevel.id(), "toplevel".into());
    let null = tw.local_id(NULL_OBJECT_KEY);
    names.insert(null.id(), "null".into());
    let mut by_index: Vec<(usize, NodeId)> = order.iter().map(|(&id, &i)| (i, id)).collect();
    by_index.sort_unstable();
    for (i, id) in by_index {
        let key = NodeLabels { parse: 0 }.key(id);
        names.insert(tw.local_id(key).id(), format!("n{i}"));
        if ast.node_type(id) == NodeType::JSXSpreadAttribute {
            let l = tw.local_id(key.with_kind("JSXSpreadAttribute"));
            names.insert(l.id(), format!("n{i}:JSXSpreadAttribute"));
        }
    }
    let mut locations = LocationManager::new(PathBuf::from("file"), file);
    let mut metrics = ExtractionMetrics::new();
    let path = PathBuf::from("file");
    let mut textual = TextualExtractor::new(
        &mut tw,
        &mut locations,
        ast.source(),
        false,
        &mut metrics,
        &path,
    );
    CfgExtractor::new(&mut textual, toplevel, NodeLabels { parse: 0 }).extract(ast, root);
    let text = String::from_utf8(tw.finish().unwrap()).unwrap();
    normalise(&parse_trap(&text), &names)
}

/// Lines only in `a` (`-`) and only in `b` (`+`).
fn diff(a: &[String], b: &[String]) -> Vec<String> {
    let mut count: HashMap<&str, i64> = HashMap::new();
    for l in a {
        *count.entry(l).or_default() += 1;
    }
    for l in b {
        *count.entry(l).or_default() -= 1;
    }
    let mut out: Vec<String> = count
        .into_iter()
        .flat_map(|(l, c)| {
            let sign = if c > 0 { '-' } else { '+' };
            (0..c.abs()).map(move |_| format!("{sign} {l}"))
        })
        .collect();
    out.sort();
    out
}

/// Parses `file` like the extractor: jcorn with `AutoBuild`'s parser configuration, or tsrs for
/// TypeScript.
fn parse(file: &Path, source_type: jcorn::SourceType) -> ParseResult {
    let source: Arc<str> = fs::read_to_string(file).unwrap().into();
    let name = file.to_string_lossy().into_owned();
    let extension = format!(".{}", file.extension().unwrap().to_string_lossy());
    std::thread::scope(|s| {
        std::thread::Builder::new()
            .stack_size(jcorn::STACK_SIZE.max(codeql_js_ts::parse::PARSER_STACK_SIZE))
            .spawn_scoped(s, || {
                if extension == ".ts" {
                    codeql_js_ts::convert::parse(&name, source).unwrap()
                } else {
                    let config = jcorn::Config::new(true);
                    jcorn::parse(&config, source_type, &extension, source).unwrap()
                }
            })
            .unwrap()
            .join()
            .unwrap()
    })
}

// ---------------------------------------------------------------------------------------------
// Tests

fn fixture_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/cfg")
}

/// The fixtures and the source types Java's `AutoBuild` chose for them (TypeScript files are
/// modules).
const FIXTURES: &[(&str, jcorn::SourceType)] = &[
    ("classes.js", jcorn::SourceType::Module),
    ("jsx.jsx", jcorn::SourceType::Script),
    ("legacy.js", jcorn::SourceType::Script),
    ("statements.js", jcorn::SourceType::Module),
    ("types.ts", jcorn::SourceType::Module),
];

#[test]
fn fixtures() {
    for &(name, source_type) in FIXTURES {
        let expected =
            fs::read_to_string(fixture_dir().join(format!("{name}.cfg.expected"))).unwrap();
        let expected: Vec<String> = expected.lines().map(str::to_string).collect();
        let actual = rust_cfg(parse(&fixture_dir().join(name), source_type));
        let d = diff(&expected, &actual);
        assert!(
            d.is_empty(),
            "{name}: CFG differs from Java:\n{}",
            d.join("\n")
        );
    }
}

#[test]
fn missing_if_body_fails_like_java() {
    // jcorn drops the `export` of `if (true) export type {};`, leaving the consequent `null`, on
    // which Java's First.of throws.
    let parsed = parse(
        &fixture_dir().join("null-if-body.js"),
        jcorn::SourceType::Script,
    );
    let err = std::panic::catch_unwind(|| rust_cfg(parsed)).unwrap_err();
    assert_eq!(
        err.downcast_ref::<&str>(),
        Some(
            &"java.lang.NullPointerException: Cannot invoke \"com.semmle.js.ast.Node.accept(\
              com.semmle.js.ast.Visitor, Object)\" because \"nd\" is null"
        )
    );
}

#[test]
#[ignore = "stack measurement: CFG_PROBE_FILE=<script> CFG_PROBE_STACK=<bytes>"]
fn stack_probe() {
    let file = PathBuf::from(std::env::var("CFG_PROBE_FILE").unwrap());
    let stack: usize = std::env::var("CFG_PROBE_STACK").unwrap().parse().unwrap();
    let parsed = parse(&file, jcorn::SourceType::Script);
    let n = std::thread::Builder::new()
        .stack_size(stack)
        .spawn(move || rust_cfg(parsed).len())
        .unwrap()
        .join()
        .unwrap();
    println!("probe ok: {n} tuples");
}
