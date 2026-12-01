//! Calibrates the parser's nesting guard (`jcorn::MAX_STACK`).
//!
//! `jcorn_depth <kind> <n> <stack-mb>` parses `n` levels of a nesting construct on a thread with the
//! given stack and prints the outcome (`Ok(true)`, or `Err(StackOverflow)` from the guard); a native
//! stack overflow aborts the process. Bisecting `n` with a large stack gives the depth the guard
//! allows, and with a small stack the stack cost per level.
use codeql_js_parser::jcorn::{Config, SourceType, parse};

fn generate(kind: &str, n: usize) -> String {
    let r = |s: &str, k: usize| s.repeat(k);
    match kind {
        "parens" => format!("{}x{};", r("(", n), r(")", n)),
        "arrays" => format!("{}{};", r("[", n), r("]", n)),
        "objects" => format!("x = {}1{};", r("{a:", n), r("}", n)),
        "blocks" => format!("{}{}", r("{", n), r("}", n)),
        "ifs" => format!("{};", r("if (x) ", n)),
        "unary" => format!("{}x;", r("!", n)),
        "assign" => format!("{}1;", r("a = ", n)),
        "binary" => format!("1{};", r(" + 1", n)),
        "calls" => format!("{}{};", r("f(", n), r(")", n)),
        "arrows" => format!("{}x;", r("x => ", n)),
        "functions" => format!("{}{}", r("function f() {", n), r("}", n)),
        "ternary" => format!("{}c;", r("a ? b : ", n)),
        "templates" => format!("{}x{};", r("`${", n), r("}`", n)),
        "patterns" => format!("let {}x{} = y;", r("[", n), r("]", n)),
        "new" => format!("{}X;", r("new ", n)),
        "members" => format!("x{};", r("[0]", n)),
        "await" => format!("{}x;", r("await ", n)),
        "htmlcomments" => format!("x\n{}y;", r("<!--\n", n)),
        "htmlclose" => format!("x\n{}y;", r("-->\n", n)),
        "classes" => format!("{}{}", r("class A { m() {", n), r("}}", n)),
        "objmethods" => format!("x = {}1{};", r("{m() { return ", n), r("}}", n)),
        _ => panic!("unknown kind"),
    }
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let src = generate(&a[1], a[2].parse().unwrap());
    let mb: usize = a[3].parse().unwrap();
    let res = std::thread::Builder::new()
        .stack_size(mb << 20)
        .spawn(move || {
            parse(&Config::new(true), SourceType::Script, ".js", src.into())
                .map(|r| r.root.is_some())
        })
        .unwrap()
        .join()
        .unwrap();
    println!("{res:?}");
}
