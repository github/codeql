//! The labels of labeled statements and loops, for resolving labeled `break` and `continue`.

use std::collections::HashMap;

use codeql_js_ast::{JavaString, NodeId};

/// The set of labels of each statement (Java's per-function `loopLabels`, a map from statements to
/// `LinkedHashSet`s, which is only queried with `contains`).
///
/// Java copies the labels of a labeled statement into the set of its body, so `n` directly nested
/// labels take O(n²) time and memory. Here a set is a chain of entries that shares its tail with
/// the set of the enclosing labeled statement, so both are linear, and a lookup walks one chain per
/// jump, as Java's `findTarget` walks the context. So no heap guard (deviation D6) is needed: with
/// its default heap (27 GiB on a 108 GiB host), Java extracts 30,375 nested labels and fails from
/// 30,750 with a `StackOverflowError` in the CFG extractor (and an `OutOfMemoryError` from 33,000);
/// here nesting is bounded only by [`super::MAX_DEPTH`] (about 200,000 labels), beyond which
/// extraction fails like that `StackOverflowError`.
#[derive(Default)]
pub(super) struct LabelSets<'a> {
    /// A label and the index of the rest of its set.
    entries: Vec<(JavaString<'a>, Option<usize>)>,
    /// The first entry of each statement's set.
    sets: HashMap<NodeId, usize>,
}

impl<'a> LabelSets<'a> {
    /// Whether `label` is a label of `stmt`.
    pub(super) fn contains(&self, stmt: NodeId, label: &JavaString<'_>) -> bool {
        let mut next = self.sets.get(&stmt).copied();
        while let Some(i) = next {
            let (l, rest) = &self.entries[i];
            if l == label {
                return true;
            }
            next = *rest;
        }
        false
    }

    /// Adds the labels of labeled statement `stmt` and its own `label` to the labels of its body.
    ///
    /// Port of the `loopLabels` part of `WriteSuccessorsVisitor#visit(LabeledStatement)`.
    pub(super) fn add_labeled(&mut self, stmt: NodeId, label: JavaString<'a>, body: NodeId) {
        let mut head = self.sets.get(&stmt).copied();
        if let Some(existing) = self.sets.get(&body).copied() {
            // The body has labels already (only possible for a node with two parents): copy those
            // of `stmt` on top of them.
            let mut copy = Some(existing);
            while let Some(i) = head {
                let (l, rest) = self.entries[i].clone();
                copy = Some(self.push(l, copy));
                head = rest;
            }
            head = copy;
        }
        let set = self.push(label, head);
        self.sets.insert(body, set);
    }

    fn push(&mut self, label: JavaString<'a>, rest: Option<usize>) -> usize {
        self.entries.push((label, rest));
        self.entries.len() - 1
    }
}

#[cfg(test)]
mod tests {
    use codeql_js_ast::{Ast, JavaString, NodeKind, SourceLocation, Super};

    use super::LabelSets;

    #[test]
    fn bodies_get_the_labels_of_enclosing_labeled_statements() {
        let mut ast = Ast::new("".into());
        let mut node = || ast.alloc_at(SourceLocation::default(), NodeKind::Super(Super));
        let (outer, middle, inner, other) = (node(), node(), node(), node());
        let label = |s: &'static str| JavaString::from(s);
        let mut sets = LabelSets::default();
        // x: y: <inner>, i.e. `outer` labels `middle` and `middle` labels `inner`
        sets.add_labeled(outer, label("x"), middle);
        sets.add_labeled(middle, label("y"), inner);
        let has = |sets: &LabelSets<'_>, stmt, name| sets.contains(stmt, &label(name));
        assert!(has(&sets, inner, "x") && has(&sets, inner, "y"));
        assert!(has(&sets, middle, "x") && !has(&sets, middle, "y"));
        assert!(!has(&sets, outer, "x") && !has(&sets, other, "x"));
        // a body that has labels already keeps them and gains the new ones
        sets.add_labeled(other, label("z"), inner);
        assert!(has(&sets, inner, "x") && has(&sets, inner, "y") && has(&sets, inner, "z"));
        assert!(!has(&sets, inner, "w"));
    }

    #[test]
    fn deeply_nested_labels_take_linear_space() {
        let mut ast = Ast::new("".into());
        let stmts: Vec<_> = (0..=50_000)
            .map(|_| ast.alloc_at(SourceLocation::default(), NodeKind::Super(Super)))
            .collect();
        let mut sets = LabelSets::default();
        for (i, w) in stmts.windows(2).enumerate() {
            sets.add_labeled(w[0], JavaString::from(format!("l{i}")), w[1]);
        }
        assert_eq!(sets.entries.len(), 50_000);
        let last = stmts[50_000];
        assert!(sets.contains(last, &JavaString::from("l0")));
        assert!(sets.contains(last, &JavaString::from("l49999")));
        assert!(!sets.contains(stmts[1], &JavaString::from("l1")));
    }
}
