//! The statement being extracted, its container and the targets of `break` and `continue`.
//!
//! Port of `com.semmle.js.extractor.SyntacticContextManager`.

use std::collections::HashSet;

use codeql_js_ast::{Ast, Identifier, NodeClass, NodeId, NodeKind};
use codeql_js_trap::Label;

/// A jump target: the nearest enclosing statement with a label (`""` for the nearest loop or
/// `switch`).
#[derive(Debug)]
struct JumpTarget {
    label: String,
    node: NodeId,
}

/// The syntactic context within one function or toplevel.
#[derive(Debug)]
struct Context {
    container: Label,
    current_statement: Option<NodeId>,
    /// Innermost last (Java's linked lists of `JumpTarget`s).
    break_targets: Vec<JumpTarget>,
    continue_targets: Vec<JumpTarget>,
}

/// Port of `com.semmle.js.extractor.SyntacticContextManager`.
#[derive(Debug, Default)]
pub struct SyntacticContextManager {
    /// Innermost last.
    contexts: Vec<Context>,
    loop_labels: HashSet<NodeId>,
}

fn label_name(ast: &Ast, label: Option<NodeId>) -> String {
    label
        .and_then(|l| ast.get::<Identifier>(l))
        .map_or_else(String::new, |i| {
            ast.js_str(i.name).to_string_lossy().into_owned()
        })
}

impl SyntacticContextManager {
    fn context(&self) -> &Context {
        self.contexts.last().expect("no syntactic container")
    }

    fn context_mut(&mut self) -> &mut Context {
        self.contexts.last_mut().expect("no syntactic container")
    }

    pub fn enter_container(&mut self, container: Label) {
        self.contexts.push(Context {
            container,
            current_statement: None,
            break_targets: Vec::new(),
            continue_targets: Vec::new(),
        });
    }

    pub fn leave_container(&mut self) {
        self.contexts.pop();
    }

    pub fn current_statement(&self) -> Option<NodeId> {
        self.context().current_statement
    }

    pub fn set_current_statement(&mut self, stmt: NodeId) {
        self.context_mut().current_statement = Some(stmt);
    }

    pub fn current_container(&self) -> Label {
        self.context().container
    }

    pub fn enter_switch_statement(&mut self, stmt: NodeId) {
        self.context_mut().break_targets.push(JumpTarget {
            label: String::new(),
            node: stmt,
        });
    }

    pub fn leave_switch_statement(&mut self) {
        self.context_mut().break_targets.pop();
    }

    pub fn enter_loop_stmt(&mut self, stmt: NodeId) {
        let ctx = self.context_mut();
        ctx.break_targets.push(JumpTarget {
            label: String::new(),
            node: stmt,
        });
        ctx.continue_targets.push(JumpTarget {
            label: String::new(),
            node: stmt,
        });
    }

    pub fn leave_loop_stmt(&mut self) {
        let ctx = self.context_mut();
        ctx.break_targets.pop();
        ctx.continue_targets.pop();
    }

    pub fn enter_labeled_statement(&mut self, ast: &Ast, stmt: NodeId) {
        let NodeKind::LabeledStatement(ls) = ast.kind(stmt) else {
            return;
        };
        let label = label_name(ast, ls.label);
        // Does this statement (directly or through other labels) label a loop, and may thus be
        // the target of a `continue`?
        let mut body = ls.body;
        while let Some(NodeKind::LabeledStatement(inner)) = body.map(|b| ast.kind(b)) {
            body = inner.body;
        }
        let labels_loop = body.is_some_and(|b| ast.node_type(b).is(NodeClass::Loop));
        if labels_loop {
            self.loop_labels.insert(stmt);
        }
        let ctx = self.context_mut();
        if labels_loop {
            ctx.continue_targets.push(JumpTarget {
                label: label.clone(),
                node: stmt,
            });
        }
        ctx.break_targets.push(JumpTarget { label, node: stmt });
    }

    pub fn leave_labeled_statement(&mut self, stmt: NodeId) {
        let labels_loop = self.loop_labels.contains(&stmt);
        let ctx = self.context_mut();
        ctx.break_targets.pop();
        if labels_loop {
            ctx.continue_targets.pop();
        }
    }

    /// The target of a `break` or `continue` statement, or `None` (Java `null`) if there is none.
    ///
    /// Port of `SyntacticContextManager#getTarget`.
    pub fn target(&self, ast: &Ast, jump: NodeId) -> Option<NodeId> {
        let (label, is_break) = match ast.kind(jump) {
            NodeKind::BreakStatement(j) => (j.label, true),
            NodeKind::ContinueStatement(j) => (j.label, false),
            _ => return None,
        };
        let label = label_name(ast, label);
        let ctx = self.context();
        let targets = if is_break {
            &ctx.break_targets
        } else {
            &ctx.continue_targets
        };
        targets
            .iter()
            .rev()
            .find(|t| t.label == label)
            .map(|t| t.node)
    }
}
