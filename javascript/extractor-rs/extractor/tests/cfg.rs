//! Tests of the CFG extractor against the Java `CFGExtractor`.
//!
//! Each fixture `tests/cfg/<name>` is parsed with jcorn (or, for TypeScript, tsrs), whose ASTs
//! equal the Java parsers'. AST nodes are identified across the two sides by their index in the
//! rendering order of `codeql_js_ast::dump` (pre-order, fields sorted by name, shared nodes once),
//! in which the Java tool that produced the expected files (frozen; it is not in the repository)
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

/// Parses the CFG extractor's TRAP: one label definition (`#n=*` or `#n=@"key"`, where no key
/// contains a quote) or tuple (`rel(a,b,…)`, whose arguments are labels and integers) per line.
/// Keyed labels are named by their keys, in which a reference to the label `file` reads `{file}`.
fn parse_trap<'a>(
    text: &'a str,
    file: u32,
    names: &mut HashMap<u32, String>,
) -> Vec<(&'a str, Vec<&'a str>)> {
    let mut tuples = Vec::new();
    for line in text.lines() {
        if let Some((n, def)) = line.strip_prefix('#').and_then(|l| l.split_once('=')) {
            if let Some(key) = def.strip_prefix("@\"") {
                let key = key.strip_suffix('"').unwrap();
                names.insert(
                    n.parse().unwrap(),
                    key.replace(&format!("{{#{file}}}"), "{file}"),
                );
            }
        } else {
            let (rel, args) = line.strip_suffix(')').unwrap().split_once('(').unwrap();
            tuples.push((rel, args.split(',').collect()));
        }
    }
    tuples
}

const CFG_RELATIONS: [&str; 4] = ["successor", "guard_node", "entry_cfg_node", "exit_cfg_node"];

/// The CFG relations of `tuples` as sorted text lines. `names` names the AST node labels, the
/// toplevel, the file and the keyed labels; other labels are synthetic CFG nodes (named by their
/// attributes).
fn normalise(tuples: &[(&str, Vec<&str>)], names: &HashMap<u32, String>) -> Vec<String> {
    let plain_name = |l: u32| names.get(&l).cloned().unwrap_or_else(|| format!("?{l}"));
    let label = |a: &str| a.strip_prefix('#').unwrap().parse::<u32>().unwrap();
    // synthetic nodes, in order of definition
    let mut synthetic: HashMap<u32, String> = HashMap::new();
    let mut ordinals: HashMap<String, usize> = HashMap::new();
    for (rel, args) in tuples {
        let base = match *rel {
            "entry_cfg_node" | "exit_cfg_node" => {
                format!("{}({})", &rel[..rel.len() - 9], plain_name(label(args[1])))
            }
            "guard_node" => format!("guard{}({})", args[1], plain_name(label(args[2]))),
            _ => continue,
        };
        let ord = ordinals.entry(base.clone()).or_default();
        *ord += 1;
        synthetic.insert(label(args[0]), format!("{base}#{ord}"));
    }
    let name = |l: u32| synthetic.get(&l).cloned().unwrap_or_else(|| plain_name(l));
    let mut lines = Vec::new();
    for (rel, args) in tuples {
        let keep = CFG_RELATIONS.contains(rel)
            || *rel == "hasLocation" && synthetic.contains_key(&label(args[0]));
        if !keep {
            continue;
        }
        let mut line = format!("{rel}(");
        for (k, a) in args.iter().enumerate() {
            if k > 0 {
                line.push(',');
            }
            match a.strip_prefix('#') {
                Some(l) => line.push_str(&name(l.parse().unwrap())),
                None => line.push_str(a),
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
    let mut metrics = ExtractionMetrics::default();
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
    let tuples = parse_trap(&text, file.id(), &mut names);
    normalise(&tuples, &names)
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
