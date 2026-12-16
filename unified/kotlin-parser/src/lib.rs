//! A lossless Kotlin parser. Node and token names follow the Kotlin compiler's `LightTree`.
use std::ops::Range;

mod declarations;
mod expr;
mod lexer;
mod types;

pub trait SyntaxSink {
    type Node;

    fn node(&mut self, kind: &str, range: Range<usize>, children: Vec<Self::Node>) -> Self::Node;
}

#[cfg(test)]
mod tests {
    use super::*;

    struct CheckRanges<'a>(&'a str);

    impl SyntaxSink for CheckRanges<'_> {
        type Node = Range<usize>;

        fn node(&mut self, _: &str, range: Range<usize>, children: Vec<Self::Node>) -> Self::Node {
            assert!(self.0.get(range.clone()).is_some());
            if !children.is_empty() {
                let mut offset = range.start;
                for child in children {
                    assert_eq!(child.start, offset);
                    offset = child.end;
                }
                assert_eq!(offset, range.end);
            }
            range
        }
    }

    #[test]
    fn recovery_preserves_coverage_at_depth_and_speculation_limits() {
        for (prefix, suffix) in [
            ("(", ")"),
            ("@A({ ", " }) x"),
            ("object : B { val x = ", " }"),
        ] {
            let text = format!("fun f() = {}x{}\n", prefix.repeat(256), suffix.repeat(256));
            assert_eq!(parse(&text, false, &mut CheckRanges(&text)), 0..text.len());
        }
        let incomplete = "fun f() { val result = { x: Int -> [ { ";
        assert_eq!(
            parse(incomplete, false, &mut CheckRanges(incomplete)),
            0..incomplete.len()
        );
    }
}

/// Parse a `.kt` source file, or a `.kts` script when `is_script` is true.
pub fn parse<S: SyntaxSink>(text: &str, is_script: bool, sink: &mut S) -> S::Node {
    let tokens = lexer::lex(text);
    let significant = tokens
        .iter()
        .enumerate()
        .filter_map(|(i, t)| (!t.is_trivia()).then_some(i))
        .collect::<Vec<_>>();
    let mut p = Parser {
        text,
        limit: significant.len(),
        backtrack_budget: significant.len().saturating_mul(16).saturating_add(256),
        tokens,
        significant,
        pos: 0,
        depth: 0,
        nesting: 0,
        delegation_level: None,
        newlines: true,
        arena: Vec::new(),
        forest: Vec::new(),
    };
    p.file(is_script);
    p.emit(sink)
}

/// Raw token intervals allow the grammar to ignore trivia during speculation.
/// The emitter reinserts each trivia token exactly once, between its siblings.
struct Node {
    kind: &'static str,
    raw: Range<usize>,
    children: Vec<usize>,
    leaf: bool,
}

#[derive(Clone, Copy)]
struct Mark {
    pos: usize,
    forest: usize,
    arena: usize,
    nesting: usize,
}

struct Parser<'a> {
    text: &'a str,
    tokens: Vec<lexer::Token>,
    significant: Vec<usize>,
    pos: usize,
    limit: usize,
    backtrack_budget: usize,
    depth: usize,
    nesting: usize,
    delegation_level: Option<usize>,
    newlines: bool,
    arena: Vec<Node>,
    forest: Vec<usize>,
}

impl<'a> Parser<'a> {
    fn start(&self) -> Mark {
        Mark {
            pos: self.pos,
            forest: self.forest.len(),
            arena: self.arena.len(),
            nesting: self.nesting,
        }
    }

    fn rewind(&mut self, m: Mark) {
        // Ambiguous nested annotations, lambda parameters, and type arguments
        // can otherwise cause exponential work, even at modest nesting depths.
        self.backtrack_budget = self.backtrack_budget.saturating_sub(self.pos - m.pos);
        self.pos = m.pos;
        self.nesting = m.nesting;
        self.forest.truncate(m.forest);
        self.arena.truncate(m.arena);
    }

    fn enter(&mut self) -> bool {
        if self.depth >= 64 || self.backtrack_budget == 0 {
            return false;
        }
        self.depth += 1;
        true
    }

    fn leave(&mut self) {
        self.depth -= 1;
    }
    fn eof(&self) -> bool {
        self.pos >= self.limit
    }

    fn raw(&self, pos: usize) -> usize {
        self.significant
            .get(pos)
            .copied()
            .unwrap_or(self.tokens.len())
    }

    fn kind(&self) -> &'static str {
        if self.eof() {
            ""
        } else {
            self.tokens[self.raw(self.pos)].kind
        }
    }

    fn nth(&self, n: usize) -> &'a str {
        if n >= self.limit - self.pos {
            return "";
        }
        let t = &self.tokens[self.raw(self.pos + n)];
        &self.text[t.range()]
    }

    fn text(&self) -> &'a str {
        self.nth(0)
    }
    fn at(&self, text: &str) -> bool {
        self.text() == text
    }
    fn nth_at(&self, n: usize, text: &str) -> bool {
        self.nth(n) == text
    }

    fn newline(&self) -> bool {
        if !self.newlines || self.pos == 0 {
            return false;
        }
        let prev = &self.tokens[self.raw(self.pos - 1)];
        let next = self.offset(self.raw(self.pos));
        self.text[prev.end..next].contains('\n')
    }

    fn set_newlines(&mut self, enable: bool) -> bool {
        std::mem::replace(&mut self.newlines, enable)
    }
    fn adjacent_next(&self) -> bool {
        self.pos + 1 < self.limit && self.raw(self.pos + 1) == self.raw(self.pos) + 1
    }
    fn offset(&self, raw: usize) -> usize {
        self.tokens.get(raw).map_or(self.text.len(), |t| t.start)
    }

    fn push(&mut self, kind: &'static str, raw: Range<usize>, children: Vec<usize>, leaf: bool) {
        self.forest.push(self.arena.len());
        self.arena.push(Node {
            kind,
            raw,
            children,
            leaf,
        });
    }

    fn bump(&mut self) {
        self.bump_as(self.kind());
    }
    fn bump_as(&mut self, kind: &'static str) {
        if !self.eof() {
            match kind {
                "LPAR" | "LBRACE" | "LBRACKET" | "LONG_TEMPLATE_ENTRY_START" => self.nesting += 1,
                "RPAR" | "RBRACE" | "RBRACKET" | "LONG_TEMPLATE_ENTRY_END" => {
                    self.nesting = self.nesting.saturating_sub(1);
                }
                _ => {}
            }
            let raw = self.raw(self.pos);
            self.push(kind, raw..raw + 1, vec![], true);
            self.pos += 1;
        }
    }

    fn allow_trailing_lambda(&self) -> bool {
        self.delegation_level != Some(self.nesting)
    }

    fn bump_joined(&mut self, kind: &'static str) {
        debug_assert!(self.adjacent_next());
        let raw = self.raw(self.pos);
        self.push(kind, raw..raw + 2, vec![], true);
        self.pos += 2;
    }

    fn eat(&mut self, text: &str) -> bool {
        if self.at(text) {
            self.bump();
            true
        } else {
            false
        }
    }

    fn keyword(&mut self, name: &'static str) -> bool {
        if self.at(name) {
            self.bump_as(name);
            true
        } else {
            false
        }
    }

    fn identifier(&mut self) -> bool {
        if self.kind() == "IDENTIFIER" {
            self.bump();
            true
        } else {
            false
        }
    }

    fn expect(&mut self, text: &str) {
        if !self.eat(text) {
            self.error();
        }
    }

    fn name(&mut self) {
        if !self.identifier() {
            self.error();
        }
    }

    fn done(&mut self, m: Mark, kind: &'static str) {
        let children = self.forest.split_off(m.forest);
        let start = children.first().map_or_else(
            || self.forest.last().map_or(0, |&i| self.arena[i].raw.end),
            |&c| self.arena[c].raw.start,
        );
        let end = children.last().map_or(start, |&c| self.arena[c].raw.end);
        self.push(kind, start..end, children, false);
    }

    fn error(&mut self) {
        self.done(self.start(), "ERROR_ELEMENT");
    }

    fn reject(&mut self) {
        let m = self.start();
        self.bump();
        self.done(m, "ERROR_ELEMENT");
    }

    fn emit<S: SyntaxSink>(self, sink: &mut S) -> S::Node {
        // The arena is in postorder, including for left-recursive binary/qualified
        // expressions. Emission therefore does not recurse on user-controlled input.
        let mut values: Vec<Option<S::Node>> = Vec::with_capacity(self.arena.len());
        for node in &self.arena {
            let mut children = Vec::new();
            if !node.leaf {
                let mut raw = node.raw.start;
                for &c in &node.children {
                    for t in &self.tokens[raw..self.arena[c].raw.start] {
                        children.push(sink.node(t.kind, t.start..t.end, vec![]));
                    }
                    children.push(values[c].take().unwrap());
                    raw = self.arena[c].raw.end;
                }
                for t in &self.tokens[raw..node.raw.end] {
                    children.push(sink.node(t.kind, t.start..t.end, vec![]));
                }
            }
            let range = self.offset(node.raw.start)..self.offset(node.raw.end);
            values.push(Some(sink.node(node.kind, range, children)));
        }
        values.pop().unwrap().unwrap()
    }
}
