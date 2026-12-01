//! Differential tests of the CFG extractor against the Java `CFGExtractor`.
//!
//! The ASTs come from the Java parser via JDUMP dumps (`codeql_js_ast::load`). Since the Rust AST
//! extractor is not available yet, AST nodes are identified across the two sides by their index in
//! the dump's rendering order (pre-order, fields sorted by name, shared nodes once): the Java
//! oracle `jcfg` (`$BENCH/experiments/x2/jcfg`) reports the AST node of every local label of its
//! TRAP, and here every node is labelled up front in that order. Nodes that `ASTExtractor` adds
//! (default constructors) are numbered after the original ones, in the order of the mutated tree;
//! the default-constructor pre-pass, which belongs to the AST extractor, is reproduced here.
//!
//! Both sides' CFG relations (`successor`, `guard_node`, `entry_cfg_node`, `exit_cfg_node` and the
//! locations of the synthetic nodes) are normalised to text, with AST labels named `n<index>`,
//! synthetic nodes named by their attributes, and location labels by their keys, and compared as
//! sorted lists, so that the comparison holds up to the numbering of labels.
//!
//! - `fixtures`: hermetic; `tests/cfg/<name>.jdump.json` (a JDUMP line) against
//!   `tests/cfg/<name>.cfg.expected` (the normalised CFG of the Java extractor).
//! - `oracle` (ignored): `JCFG_JDUMP=<jdump.jsonl> JCFG_CFG=<cfg.jsonl>`, as written by `jcfg`;
//!   reports agreement per file. With `CFG_BLESS=<dir>`, also writes fixtures from the Java side.

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use codeql_js_ast::dump::Value;
use codeql_js_ast::load::{JdumpOutcome, from_jdump_line};
use codeql_js_ast::{
    AClass, AFunctionExpression, Ast, BlockStatement, ClassBody, ExpressionStatement, Identifier,
    InvokeExpression, MemberDefinition, MethodDefinition, MethodKind, NodeId, NodeKind, NodeType,
    ParseResult, RestElement, SourceLocation, SpreadElement, Super,
};
use codeql_js_extractor::extract::cfg::{CfgExtractor, NULL_KEY, node_key};
use codeql_js_extractor::extract::metrics::ExtractionMetrics;
use codeql_js_extractor::extract::textual::TextualExtractor;
use codeql_js_trap::{LocationManager, PathTransformer, TrapWriter};

// ---------------------------------------------------------------------------------------------
// Default constructors

/// Adds `constructor() {}` (or `constructor(...args) { super(...args); }`) to every class without
/// a constructor, as `ASTExtractor#addDefaultConstructor` does before extracting the class body.
#[allow(clippy::too_many_lines)]
fn add_default_constructors(ast: &mut Ast) {
    let classes: Vec<NodeId> = ast
        .node_ids()
        .filter(|&id| {
            matches!(
                ast.node_type(id),
                NodeType::ClassDeclaration | NodeType::ClassExpression
            )
        })
        .collect();
    for class in classes {
        let ac: &AClass = match ast.kind(class) {
            NodeKind::ClassDeclaration(c) => &c.class,
            NodeKind::ClassExpression(c) => &c.class,
            _ => unreachable!(),
        };
        let has_super_class = ac.super_class.is_some();
        let body = ac.body.expect("class body");
        if ast
            .get::<ClassBody>(body)
            .unwrap()
            .constructor(ast)
            .is_some()
        {
            continue;
        }
        let pos = ast.node_loc(body).start;
        let fake = |ast: &mut Ast, src: &str| {
            let text = ast.alloc_text(src);
            ast.alloc_loc(SourceLocation::new(text, pos, pos))
        };
        let ident = |ast: &mut Ast, name: &str, loc| {
            let name = ast.alloc_text(name).into();
            ast.alloc(loc, NodeKind::Identifier(Identifier { name }))
        };
        let loc = fake(ast, "constructor");
        let id = ident(ast, "constructor", loc);
        let mut stmts = Vec::new();
        if has_super_class {
            let loc = fake(ast, "args");
            let args_ref = ident(ast, "args", loc);
            let loc = fake(ast, "...args");
            let spread = ast.alloc(
                loc,
                NodeKind::SpreadElement(SpreadElement {
                    argument: Some(args_ref),
                }),
            );
            let loc = fake(ast, "super");
            let sup = ast.alloc(loc, NodeKind::Super(Super));
            let loc = fake(ast, "super(...args)");
            let call = ast.alloc(
                loc,
                NodeKind::CallExpression(Box::new(InvokeExpression {
                    callee: Some(sup),
                    type_arguments: Vec::new(),
                    arguments: vec![spread],
                    optional: false,
                    on_optional_chain: false,
                })),
            );
            let loc = fake(ast, "super(...args);");
            stmts.push(ast.alloc(
                loc,
                NodeKind::ExpressionStatement(ExpressionStatement {
                    expression: Some(call),
                }),
            ));
        }
        let loc = fake(
            ast,
            if has_super_class {
                "{ super(...args); }"
            } else {
                "{}"
            },
        );
        let block = ast.alloc(
            loc,
            NodeKind::BlockStatement(BlockStatement { body: stmts }),
        );
        let mut params = Vec::new();
        if has_super_class {
            let loc = fake(ast, "args");
            let args_decl = ident(ast, "args", loc);
            let loc = fake(ast, "...args");
            params.push(ast.alloc(
                loc,
                NodeKind::RestElement(RestElement {
                    argument: Some(args_decl),
                }),
            ));
        }
        let mut function = ast.make_function(params);
        function.body = Some(block);
        let loc = fake(
            ast,
            if has_super_class {
                "(...args) { super(...args); }"
            } else {
                "() {}"
            },
        );
        let fun = ast.alloc(
            loc,
            NodeKind::FunctionExpression(Box::new(AFunctionExpression { function })),
        );
        let loc = fake(
            ast,
            if has_super_class {
                "constructor(...args) { super(...args); }"
            } else {
                "constructor() {}"
            },
        );
        let ctor = ast.alloc(
            loc,
            NodeKind::MethodDefinition(Box::new(MethodDefinition {
                base: MemberDefinition {
                    flags: 0,
                    key: Some(id),
                    value: Some(fun),
                    decorators: Vec::new(),
                },
                kind: MethodKind::Constructor,
                parameter_fields: Vec::new(),
            })),
        );
        ast.get_mut::<ClassBody>(body).unwrap().body.push(ctor);
    }
}

// ---------------------------------------------------------------------------------------------
// Dump order

/// Numbers the nodes reachable from `root` in the dump's rendering order (continuing after the
/// nodes numbered already) and returns the class names of all of them in that order.
fn number_nodes(ast: &Ast, root: NodeId, order: &mut HashMap<NodeId, usize>) -> Vec<&'static str> {
    enum Work<'a> {
        Node(NodeId),
        Value(Value<'a>),
    }
    fn push_fields<'a>(mut fields: Vec<(&'static str, Value<'a>)>, stack: &mut Vec<Work<'a>>) {
        fields.sort_by_key(|(name, _)| *name);
        stack.extend(fields.into_iter().rev().map(|(_, v)| Work::Value(v)));
    }
    let mut seen = HashSet::new();
    let mut names = Vec::new();
    let mut stack = vec![Work::Node(root)];
    while let Some(w) = stack.pop() {
        match w {
            Work::Node(id) => {
                if !seen.insert(id) {
                    continue;
                }
                let next = order.len();
                order.entry(id).or_insert(next);
                names.push(ast.node_type(id).class_name());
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
    names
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

/// The Rust side: the normalised CFG and the class names of the mutated tree in dump order.
fn rust_cfg((mut result, start_line): (ParseResult, i32)) -> (Vec<String>, Vec<&'static str>) {
    let root = result.root.expect("an AST");
    let mut order = HashMap::new();
    number_nodes(&result.ast, root, &mut order);
    add_default_constructors(&mut result.ast);
    let ast = &result.ast;
    let classes = number_nodes(ast, root, &mut order);

    let mut tw = TrapWriter::in_memory(Arc::new(PathTransformer::new(None, false)));
    let mut names: HashMap<u32, String> = HashMap::new();
    let file = tw.fresh_label();
    names.insert(file.id(), "file".into());
    let toplevel = tw.fresh_label();
    names.insert(toplevel.id(), "toplevel".into());
    let null = tw.local_id(NULL_KEY);
    names.insert(null.id(), "null".into());
    let mut by_index: Vec<(usize, NodeId)> = order.iter().map(|(&id, &i)| (i, id)).collect();
    by_index.sort_unstable();
    for (i, id) in by_index {
        let key = node_key(0, id);
        names.insert(tw.local_id(key).id(), format!("n{i}"));
        if ast.node_type(id) == NodeType::JSXSpreadAttribute {
            let l = tw.local_id(key.with_kind("JSXSpreadAttribute"));
            names.insert(l.id(), format!("n{i}:JSXSpreadAttribute"));
        }
    }
    let mut locations = LocationManager::new(PathBuf::from("file"), file);
    // ScriptExtractor: positions after a removed shebang line are relative to line 2
    locations.set_start(start_line, 1);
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
    CfgExtractor::new(&mut textual, toplevel, 0).extract(ast, root);
    let text = String::from_utf8(tw.finish().unwrap()).unwrap();
    (normalise(&parse_trap(&text), &names), classes)
}

/// The Java side, from a `jcfg` line: the normalised CFG, the class names of the mutated tree, and
/// whether there are other toplevels than the file's (e.g. Angular templates), whose CFG tuples are
/// left out since their ASTs are not in the dump.
fn java_cfg(line: &serde_json::Value) -> (Vec<String>, String, bool) {
    let trap = parse_trap(line["trap"].as_str().unwrap());
    let mut names: HashMap<u32, String> = HashMap::new();
    for (l, n) in line["labels"].as_object().unwrap() {
        names.insert(l[1..].parse().unwrap(), n.as_str().unwrap().to_string());
    }
    let mut toplevels = 0;
    for (rel, args) in &trap.tuples {
        let name = match rel.as_str() {
            "files" => "file",
            // the file's toplevel comes first
            "toplevels" if toplevels == 0 => {
                toplevels += 1;
                "toplevel"
            }
            "toplevels" => {
                toplevels += 1;
                continue;
            }
            _ => continue,
        };
        if let Arg::Label(l) = args[0] {
            names.insert(l, name.into());
        }
    }
    let mut cfg = normalise(&trap, &names);
    if toplevels > 1 {
        cfg.retain(|l| !l.contains('?') && !l.contains("script;"));
    }
    let order = line["order"].as_str().unwrap().to_string();
    (cfg, order, toplevels > 1)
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

fn parse_dump(line: &str) -> Option<(ParseResult, i32)> {
    match from_jdump_line(line).unwrap().outcome {
        JdumpOutcome::Parsed {
            result, start_line, ..
        } if result.root.is_some() => Some((*result, start_line)),
        _ => None,
    }
}

/// Replaces JSON escapes of unpaired UTF-16 surrogates (which `serde_json` rejects) by U+FFFD.
fn without_lone_surrogates(json: &str) -> String {
    let surrogate = |s: &str, at: usize| {
        s.get(at..at + 6)
            .filter(|e| e.starts_with("\\u"))
            .and_then(|e| u16::from_str_radix(&e[2..], 16).ok())
            .filter(|u| (0xD800..0xE000).contains(u))
    };
    let mut out = String::with_capacity(json.len());
    let mut i = 0;
    while let Some(p) = json[i..].find("\\u") {
        let at = i + p;
        out.push_str(&json[i..at]);
        // an escaped backslash before `u` is not an escape
        let backslashes = json[..at].bytes().rev().take_while(|&b| b == b'\\').count();
        match surrogate(json, at) {
            Some(hi)
                if backslashes % 2 == 0
                    && hi < 0xDC00
                    && surrogate(json, at + 6).is_some_and(|lo| lo >= 0xDC00) =>
            {
                out.push_str(&json[at..at + 12]);
                i = at + 12;
            }
            Some(_) if backslashes % 2 == 0 => {
                out.push_str("\\ufffd");
                i = at + 6;
            }
            _ => {
                out.push_str(&json[at..at + 2]);
                i = at + 2;
            }
        }
    }
    out.push_str(&json[i..]);
    out
}

// ---------------------------------------------------------------------------------------------
// Tests

fn fixture_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/cfg")
}

#[test]
fn fixtures() {
    let mut count = 0;
    for entry in fs::read_dir(fixture_dir()).unwrap() {
        let path = entry.unwrap().path();
        let Some(name) = path
            .file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .strip_suffix(".jdump.json")
        else {
            continue;
        };
        let dump = fs::read_to_string(&path).unwrap();
        let expected =
            fs::read_to_string(fixture_dir().join(format!("{name}.cfg.expected"))).unwrap();
        let expected: Vec<String> = expected.lines().map(str::to_string).collect();
        let (actual, _) = rust_cfg(parse_dump(&dump).expect("an AST"));
        let d = diff(&expected, &actual);
        assert!(
            d.is_empty(),
            "{name}: CFG differs from Java:\n{}",
            d.join("\n")
        );
        count += 1;
    }
    assert!(count > 0);
}

#[test]
fn missing_if_body_fails_like_java() {
    // jcorn drops the `export` of `if (true) export type {};`, leaving the consequent `null`, on
    // which Java's First.of throws.
    let dump = fs::read_to_string(fixture_dir().join("null-if-body.js.jdump.npe")).unwrap();
    let parsed = parse_dump(dump.trim_end()).expect("an AST");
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
#[ignore = "needs jcfg output: JCFG_JDUMP=<jdump.jsonl> JCFG_CFG=<cfg.jsonl>"]
fn oracle() {
    let jdump = fs::read_to_string(std::env::var("JCFG_JDUMP").unwrap()).unwrap();
    let cfg = fs::read_to_string(std::env::var("JCFG_CFG").unwrap()).unwrap();
    let bless = std::env::var("CFG_BLESS").ok().map(PathBuf::from);
    let show: usize = std::env::var("CFG_SHOW").map_or(5, |s| s.parse().unwrap());
    let (mut same, mut different, mut skipped, mut misaligned, mut several, mut tuples) =
        (0, 0, 0, 0, 0, 0);
    let mut report = String::new();
    for (dline, cline) in jdump.lines().zip(cfg.lines()) {
        let c: serde_json::Value = serde_json::from_str(&without_lone_surrogates(cline)).unwrap();
        let file = c["file"].as_str().unwrap().to_string();
        if c.get("trap").is_none() {
            skipped += 1;
            continue;
        }
        let Some(result) = parse_dump(dline) else {
            skipped += 1;
            continue;
        };
        let (java, java_order, other_toplevels) = java_cfg(&c);
        if other_toplevels {
            several += 1;
        }
        let rust = std::panic::catch_unwind(|| rust_cfg(result));
        let Ok((rust, rust_order)) = rust else {
            different += 1;
            writeln!(report, "=== {file}: Rust panicked").unwrap();
            continue;
        };
        if rust_order.join(" ") != java_order {
            misaligned += 1;
            writeln!(
                report,
                "=== {file}: node order differs (default constructors?)"
            )
            .unwrap();
            continue;
        }
        tuples += java.len();
        let d = diff(&java, &rust);
        if d.is_empty() {
            same += 1;
        } else {
            different += 1;
            if different <= show {
                writeln!(report, "=== {file}: {} differences", d.len()).unwrap();
                for l in d.iter().take(40) {
                    writeln!(report, "  {l}").unwrap();
                }
            }
        }
        if let Some(dir) = &bless {
            let name = Path::new(&file).file_name().unwrap().to_str().unwrap();
            fs::write(dir.join(format!("{name}.jdump.json")), format!("{dline}\n")).unwrap();
            fs::write(
                dir.join(format!("{name}.cfg.expected")),
                java.join("\n") + "\n",
            )
            .unwrap();
        }
    }
    println!("{report}");
    println!(
        "cfg oracle: {same} identical, {different} different, {misaligned} misaligned, \
         {skipped} skipped, {several} with other toplevels; {tuples} Java CFG tuples in compared files"
    );
    assert_eq!(different + misaligned, 0);
}

#[test]
#[ignore = "stack measurement: CFG_PROBE_DUMP=<jdump line file> CFG_PROBE_STACK=<bytes>"]
fn stack_probe() {
    let dump = fs::read_to_string(std::env::var("CFG_PROBE_DUMP").unwrap()).unwrap();
    let stack: usize = std::env::var("CFG_PROBE_STACK").unwrap().parse().unwrap();
    let parsed = parse_dump(dump.lines().next().unwrap()).expect("an AST");
    let n = std::thread::Builder::new()
        .stack_size(stack)
        .spawn(move || rust_cfg(parsed).0.len())
        .unwrap()
        .join()
        .unwrap();
    println!("probe ok: {n} tuples");
}
