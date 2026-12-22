//! Human-readable corpus dumps for input and translated trees.

use std::fmt::Write;
use yeast::{Ast, Node, Range, Schema, Shape};

pub fn dump<N: Shape>(ast: &Ast<N>, source: &str, schema: Option<&Schema>) -> String {
    let mut out = String::new();
    Dump {
        ast,
        source,
        schema,
        out: &mut out,
    }
    .node(ast.get_root(), 0, None);
    out
}

struct Dump<'a, N: Shape> {
    ast: &'a Ast<N>,
    source: &'a str,
    schema: Option<&'a Schema>,
    out: &'a mut String,
}

fn leaf<N: Shape>(node: &Node<N>) -> bool {
    let mut leaf = true;
    node.data.fields(|_, _| leaf = false);
    leaf
}

impl<N: Shape> Dump<'_, N> {
    fn node(&mut self, id: N::Id, indent: usize, parent: Option<(N::Id, &str)>) {
        let node = &self.ast[id];
        let prefix = "  ".repeat(indent);
        if node.kind_name() == "_token" {
            let text = node.text().unwrap_or_default();
            writeln!(
                self.out,
                "{}",
                if text.is_empty() { "endOfFile" } else { text }
            )
            .unwrap();
            return;
        }
        write!(self.out, "{}", node.kind_name()).unwrap();
        if leaf(node) {
            let text = self.ast.source_text(id);
            if !text.is_empty() {
                write!(self.out, " {text:?}").unwrap();
            }
        }
        if let Some(schema) = self.schema {
            self.skeleton(node);
            if let Some((id, field)) = parent {
                let parent = &self.ast[id];
                if let (Some(p), Some(c)) = (parent.source_range(), node.source_range())
                    && (c.start_byte < p.start_byte || c.end_byte > p.end_byte)
                {
                    self.out.push_str(" (external)");
                }
                let ty = &schema.nodes[parent.kind_name()].fields[field].ty;
                if !schema.accepts(ty, node.kind_name()) {
                    write!(
                        self.out,
                        " <-- ERROR: {}.{field} expects {ty:?}, got {}",
                        parent.kind_name(),
                        node.kind_name()
                    )
                    .unwrap();
                }
            }
        }
        self.out.push('\n');
        node.data.fields(|name, ids| {
            write!(self.out, "{prefix}  {name}:").unwrap();
            if let [child] = ids
                && leaf(&self.ast[*child])
            {
                self.out.push(' ');
                self.node(*child, indent + 2, Some((id, name)));
            } else {
                self.out.push('\n');
                for &child in ids {
                    write!(self.out, "{prefix}    ").unwrap();
                    self.node(child, indent + 2, Some((id, name)));
                }
            }
        });
    }

    fn skeleton(&mut self, node: &Node<N>) {
        let Some(Range {
            start_byte: mut cursor,
            end_byte,
            ..
        }) = node.source_range()
        else {
            self.out.push_str(" source=<no location>");
            return;
        };
        let mut children = Vec::new();
        node.data.fields(|name, ids| {
            for &child in ids {
                if let Some(r) = self.ast[child].source_range()
                    && !r.is_empty()
                    && cursor <= r.start_byte
                    && r.end_byte <= end_byte
                {
                    children.push((r.start_byte, r.end_byte, name));
                }
            }
        });
        children.sort_unstable();
        let mut text = String::new();
        for (start, end, name) in children {
            if cursor < start {
                text.push_str(&self.source[cursor..start]);
            }
            write!(text, "⟨{name}⟩").unwrap();
            cursor = cursor.max(end);
        }
        text.push_str(&self.source[cursor..end_byte]);
        write!(self.out, " source={text:?}").unwrap();
    }
}
