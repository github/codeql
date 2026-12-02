//! Control-flow successors and guards. Port of `com.semmle.js.extractor.CFGExtractor`.
//!
//! The nodes of the intra-procedural CFG are the expressions and statements, plus synthetic entry
//! and exit nodes for every function and toplevel and guard nodes recording the outcome of a
//! condition. Extraction runs after AST extraction and refers to the AST nodes by the labels the AST
//! extractor gave them (see [`ast::NodeLabels`]).
//!
//! The model, as described by the Java class:
//!
//! - Exceptional control flow is modelled (mostly) conservatively inside `try`-`catch`: most
//!   constructs that can throw get an edge to the enclosing `catch`, but not accesses to undeclared
//!   globals or implicitly invoked conversion methods. A `throw` that no `catch` handles has no
//!   successor, unless it passes through a `finally` (the Java class comment claims an edge to the
//!   exit node, but Java emits none either).
//! - There is a single copy of each `finally` block, so different paths through it merge there.
//! - Compound constructs follow runtime evaluation order. Most statements come before the
//!   expressions they contain; `return` and `throw` come after their operand, since they happen once
//!   it is evaluated.
//! - An assignment node is the store itself: `lhs = rhs` flows `lhs -> rhs -> lhs = rhs`. In
//!   `var x = 23`, the declarator is the store: `var x = 23 -> x -> 23 -> x = 23`. Most binary
//!   operators likewise come after their operands; short-circuiting operators come first and act
//!   like an `if`.
//! - In a function, the parameters and their defaults (after the name of a named function
//!   expression) come before the names of the function declarations hoisted to the top of its
//!   body: they are hoisted, but initialised after the parameters are assigned. A toplevel starts
//!   with the import specifiers (imports are resolved before the module is evaluated), then the
//!   names of its hoisted function declarations.

mod first;
mod labels;
mod succ;

use std::collections::{HashMap, HashSet};

use codeql_js_ast::visitor::{self, Visitor};
#[allow(clippy::wildcard_imports)]
use codeql_js_ast::*;
use codeql_js_java::exception::STACK_OVERFLOW;
use codeql_js_trap::Label;

use crate::extract::ast;
use crate::extract::metrics::ExtractionPhase;
use crate::extract::textual::TextualExtractor;

use first::{
    first, first_element, first_of, hoisted_fun_decls, is_concrete, is_constructor,
    is_destructuring_pattern, is_parameter_field, jsx_opening_element, member, req,
};
use labels::LabelSets;
use succ::{CfgNode, Nodes, SuccessorInfo, one, union, union_node_nodes, union_nodes_node};

/// The nesting depth (of `accept` calls) beyond which extraction fails like Java's
/// `StackOverflowError`.
///
/// The visitor recurses once per nesting level, as Java does, and only into descendants, so its
/// depth is at most the AST's depth plus one (the `Program`). With `-Xss16m` and a warm JIT (the
/// shape extracted 300 times at depth 2,000 in the same JVM, then bisected through jcorn and
/// `JSExtractor`), Java's CFG extractor handled at most 129,750 nested array patterns
/// (`let [[…x]] = y`), 114,420 nested blocks and 96,000 `new` operators of 33 JS and JSX shapes;
/// most stop earlier, in jcorn or CFG (member chains 38.0k), and a cold JVM stops much earlier
/// (blocks 19.1k). Flow types add no AST nodes. The depth varies from run to run.
///
/// The guard is one above the AST extractor's ([`ast::MAX_DEPTH`]), so the CFG extractor never
/// fails on an AST that AST extraction accepted; that is well above every depth Java's CFG
/// extractor was seen to handle, as D5 asks.
pub const MAX_DEPTH: usize = ast::MAX_DEPTH as usize + 1;

/// A stack on which [`CfgExtractor::extract`] handles ASTs [`MAX_DEPTH`] deep, with room to spare.
///
/// An AST level takes at most about 730 bytes in release builds (nested arrow functions; 230 to 600
/// bytes per AST node for the other shapes measured, e.g. 600 for functions, 540 for class
/// methods, 280 for `!`), so 300,000 levels need about 210 MiB; unoptimised builds need several
/// times more. CFG extraction runs on the driver's worker thread right after AST extraction.
pub const CFG_STACK_SIZE: usize = 256 << 20;

// The driver's workers run AST and then CFG extraction; budget both.
const _: () =
    assert!(crate::driver::runner::WORKER_STACK_SIZE >= ast::AST_STACK_SIZE + CFG_STACK_SIZE);

/// Writes the `successor`, `guard_node`, `entry_cfg_node` and `exit_cfg_node` tuples of one
/// parsed toplevel.
///
/// Port of com.semmle.js.extractor.CFGExtractor; Java's constructor takes the trap writer, location
/// manager, metrics and toplevel label from the `ASTExtractor`, here they come from the AST
/// extraction's [`TextualExtractor`], toplevel label and node keys.
///
/// AST nodes have the AST extractor's labels (Java's `trapwriter.localID(node)`): a label exists
/// once the AST extractor has visited the node, and is created on first use otherwise, as in Java.
pub struct CfgExtractor<'t, 'a> {
    textual: &'t mut TextualExtractor<'a>,
    toplevel: Label,
    keys: ast::NodeLabels,
}

impl<'t, 'a> CfgExtractor<'t, 'a> {
    pub fn new(
        textual: &'t mut TextualExtractor<'a>,
        toplevel: Label,
        keys: ast::NodeLabels,
    ) -> Self {
        CfgExtractor {
            textual,
            toplevel,
            keys,
        }
    }

    /// Extracts the CFG of `root`, a `Program`, after the default-constructor pre-pass and AST
    /// extraction. Port of com.semmle.js.extractor.CFGExtractor#extract.
    pub fn extract(self, ast: &Ast, root: NodeId) {
        self.textual
            .metrics
            .start_phase(ExtractionPhase::CfgExtractorExtract);
        let mut v = WriteSuccessors {
            ast,
            out: self,
            depth: 0,
            ctxt: Vec::new(),
            hoisted_fns: HashSet::new(),
            hoisted_imports: HashSet::new(),
            loop_labels: LabelSets::default(),
            following: HashMap::new(),
            chain_roots: HashMap::new(),
            entry_nodes: HashMap::new(),
            exit_nodes: HashMap::new(),
            constructor_class: HashMap::new(),
            instance_fields: Vec::new(),
        };
        v.accept(root, &SuccessorInfo::Simple(Vec::new()));
        v.out
            .textual
            .metrics
            .stop_phase(ExtractionPhase::CfgExtractorExtract);
    }
}

/// Java's `NullPointerException`, which fails the extraction of the file.
#[cold]
fn npe() -> ! {
    panic!("java.lang.NullPointerException")
}

/// Java's `IndexOutOfBoundsException` from `List#get`.
#[cold]
fn out_of_bounds(index: isize, length: usize) -> ! {
    panic!("java.lang.IndexOutOfBoundsException: Index {index} out of bounds for length {length}")
}

/// Java's `StackOverflowError`, see [`MAX_DEPTH`].
#[cold]
fn stack_overflow() -> ! {
    std::panic::panic_any(STACK_OVERFLOW)
}

/// The kinds of jumps resolved by [`WriteSuccessors::find_target`].
#[derive(Clone, Copy, PartialEq, Eq)]
enum JumpType {
    Break,
    Continue,
    Return,
    Throw,
}

/// An element of the syntactic context of [`WriteSuccessors`].
#[derive(Clone, Copy)]
enum Ctxt {
    /// A `Program`, function, loop, `switch`, `try` or labeled statement.
    Node(NodeId),
    /// The `catch` clauses of a `try` statement with this `finally` block (Java's `Finally`
    /// pseudo-node).
    Finally(NodeId),
}

/// Builds a `Vec<Option<NodeId>>` from single nodes and node lists, for `visit_sequence` (Java's
/// `visitSequence(Object...)` takes the same mix).
macro_rules! seq {
    ($($part:expr),* $(,)?) => {{
        let mut v: Vec<Option<NodeId>> = Vec::new();
        $(SeqPart::push_to($part, &mut v);)*
        v
    }};
}

trait SeqPart {
    fn push_to(self, v: &mut Vec<Option<NodeId>>);
}

impl SeqPart for Option<NodeId> {
    fn push_to(self, v: &mut Vec<Option<NodeId>>) {
        v.push(self);
    }
}

impl SeqPart for NodeId {
    fn push_to(self, v: &mut Vec<Option<NodeId>>) {
        v.push(Some(self));
    }
}

impl SeqPart for &[NodeId] {
    fn push_to(self, v: &mut Vec<Option<NodeId>>) {
        v.extend(self.iter().copied().map(Some));
    }
}

impl SeqPart for &Vec<NodeId> {
    fn push_to(self, v: &mut Vec<Option<NodeId>>) {
        v.extend(self.iter().copied().map(Some));
    }
}

impl SeqPart for &[Option<NodeId>] {
    fn push_to(self, v: &mut Vec<Option<NodeId>>) {
        v.extend_from_slice(self);
    }
}

impl SeqPart for &Vec<Option<NodeId>> {
    fn push_to(self, v: &mut Vec<Option<NodeId>>) {
        v.extend_from_slice(self);
    }
}

/// Recursively visits the AST from the `Program` and writes the `successor` relation.
///
/// Port of com.semmle.js.extractor.CFGExtractor.WriteSuccessorsVisitor; Java's identity maps are
/// keyed by `NodeId`.
struct WriteSuccessors<'a, 't, 'x> {
    ast: &'a Ast,
    out: CfgExtractor<'t, 'x>,
    /// The number of nested `accept` calls, see [`MAX_DEPTH`].
    depth: usize,
    /// Syntactic context for resolving jumps.
    ctxt: Vec<Ctxt>,
    /// Hoisted function declarations of the enclosing statement containers (`None` for anonymous
    /// ones, like Java's `null` element).
    hoisted_fns: HashSet<Option<NodeId>>,
    /// Hoisted import declarations of the toplevel.
    hoisted_imports: HashSet<NodeId>,
    /// The labels of each labeled statement and loop (per function).
    loop_labels: LabelSets<'a>,
    /// The normal successors of each node (per function), Java's `followingCache`. Only the nodes
    /// it is read for are recorded, see [`WriteSuccessors::records_following`].
    following: HashMap<NodeId, Nodes>,
    /// For each node of an optional chain, the successor info of the chain's root (per function).
    chain_roots: HashMap<NodeId, SuccessorInfo>,
    entry_nodes: HashMap<NodeId, Label>,
    exit_nodes: HashMap<NodeId, Label>,
    /// The class (declaration or expression) of each concrete constructor function.
    constructor_class: HashMap<NodeId, NodeId>,
    /// The first and last concrete instance fields of each enclosing class body, if any.
    instance_fields: Vec<Option<(NodeId, NodeId)>>,
}

impl<'a> WriteSuccessors<'a, '_, '_> {
    /// Java `nd.accept(this, i)`.
    fn accept(&mut self, id: NodeId, i: &SuccessorInfo) {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            stack_overflow();
        }
        let ast = self.ast;
        visitor::accept(self, ast, id, i);
        self.depth -= 1;
    }

    fn label(&mut self, n: CfgNode) -> Label {
        match n {
            // Java labels a `null` successor like any other object.
            CfgNode::Null => self.out.textual.tw.local_id(ast::NULL_OBJECT_KEY),
            CfgNode::Ast(id) => self.out.keys.label(self.out.textual.tw, id),
            CfgNode::Synthetic(label) => label,
        }
    }

    /// Port of CFGExtractor#writeSuccessors.
    fn write_successors(&mut self, prev: CfgNode, succs: &[CfgNode]) {
        let prev = self.label(prev);
        for &succ in succs {
            self.write_successor_key(prev, succ);
        }
    }

    /// Port of CFGExtractor#writeSuccessor(INode, Node).
    fn write_successor(&mut self, prev: CfgNode, succ: CfgNode) {
        if succ.is_null() {
            return;
        }
        let prev = self.label(prev);
        self.write_successor_key(prev, succ);
    }

    /// Port of CFGExtractor#writeSuccessor(Label, Node).
    fn write_successor_key(&mut self, prev: Label, succ: CfgNode) {
        let succ = self.label(succ);
        self.out
            .textual
            .tw
            .add_tuple("successor", &[prev.into(), succ.into()]);
    }

    /// Emits the location of a synthetic node from `start` to `end` (Java
    /// `new SourceLocation(.., start, end)`).
    fn emit_location(&mut self, label: Label, start: Position, end: Option<Position>) {
        let loc = SourceLocation {
            source: None,
            start,
            end,
        };
        self.out.textual.emit_node_location(label, &loc);
    }

    fn first(&self, id: NodeId) -> CfgNode {
        first(self.ast, id).into()
    }

    fn first_of(&self, id: Option<NodeId>) -> CfgNode {
        first_of(self.ast, id).into()
    }

    /// Port of SuccessorInfo#getGuardedSuccessors.
    fn guarded_successors(&mut self, i: &SuccessorInfo, guard: NodeId) -> Nodes {
        match i {
            SuccessorInfo::Simple(succs) => succs.clone(),
            SuccessorInfo::Split { on_true, on_false } => {
                let true_guard = self.add_guard(guard, true, on_true.clone());
                let false_guard = self.add_guard(guard, false, on_false.clone());
                union(true_guard, false_guard)
            }
        }
    }

    /// Creates a guard node stating that `test` evaluates to `outcome`, with `succs` as its
    /// successors.
    ///
    /// The guard is simplified by the shape of `test`: `(a)` guards `a`, `!a` guards `a` with the
    /// opposite outcome, and `a, b` guards `b`. `a && b` being true becomes guards that `a` and `b`
    /// are true, and `a || b` being false guards that both are false; `a && b` being false and
    /// `a || b` being true get no guard, as they are not useful on their own. Guards are placed
    /// bottom-up, but this is still needed: the CFG of `!a` is `a -> !a`, so `a` has a single
    /// successor and gets no guard of its own; only the guard of `!a` can recover a condition on
    /// `a`.
    ///
    /// Port of CFGExtractor#addGuard. Java recurses into the right operand of `a && b` (when
    /// `true`) and `a || b` (when `false`) and then continues with the left one; `pending` holds
    /// the left operands still to do.
    fn add_guard(&mut self, mut test: NodeId, mut outcome: bool, mut succs: Nodes) -> Nodes {
        let ast = self.ast;
        let mut pending = Vec::new();
        loop {
            match ast.kind(test) {
                NodeKind::ParenthesizedExpression(e) => {
                    test = req(e.expression);
                    continue;
                }
                NodeKind::UnaryExpression(e) if ast.text(e.operator) == "!" => {
                    test = req(e.argument);
                    outcome = !outcome;
                    continue;
                }
                NodeKind::LogicalExpression(e) => {
                    let op = ast.text(e.operator);
                    if outcome && op == "&&" || !outcome && op == "||" {
                        pending.push((e.left, outcome));
                        test = e.right;
                        continue;
                    }
                }
                NodeKind::SequenceExpression(e) => {
                    let n = e.expressions.len();
                    test = *e.expressions.last().unwrap_or_else(|| out_of_bounds(-1, n));
                    continue;
                }
                _ => {
                    let guard = self.guard_node(test, outcome);
                    self.write_successors(guard, &succs);
                    succs = one(guard);
                }
            }
            match pending.pop() {
                Some((left, left_outcome)) => {
                    test = left;
                    outcome = left_outcome;
                }
                None => return succs,
            }
        }
    }

    /// Port of CFGExtractor#guardNode.
    fn guard_node(&mut self, nd: NodeId, outcome: bool) -> CfgNode {
        let loc = *self.ast.node_loc(nd);
        let label = self.out.textual.tw.fresh_label();
        let guarded = self.label(nd.into());
        self.out.textual.tw.add_tuple(
            "guard_node",
            &[label.into(), i32::from(outcome).into(), guarded.into()],
        );
        self.emit_location(label, loc.start, loc.end);
        CfgNode::Synthetic(label)
    }

    /// The label of the toplevel or function `nd` for the `entry_cfg_node`/`exit_cfg_node` tuples.
    fn container_label(&mut self, nd: NodeId) -> Label {
        if self.ast.node_type(nd) == NodeType::Program {
            self.out.toplevel
        } else {
            self.label(nd.into())
        }
    }

    /// The entry node of a function or toplevel. Port of WriteSuccessorsVisitor#getEntryNode.
    fn entry_node(&mut self, nd: NodeId) -> CfgNode {
        if let Some(&label) = self.entry_nodes.get(&nd) {
            return CfgNode::Synthetic(label);
        }
        let start = self.ast.node_loc(nd).start;
        let label = self.out.textual.tw.fresh_label();
        self.entry_nodes.insert(nd, label);
        let container = self.container_label(nd);
        self.out
            .textual
            .tw
            .add_tuple("entry_cfg_node", &[label.into(), container.into()]);
        self.emit_location(label, start, Some(start));
        CfgNode::Synthetic(label)
    }

    /// The exit node of a function or toplevel. Port of WriteSuccessorsVisitor#getExitNode.
    fn exit_node(&mut self, nd: NodeId) -> CfgNode {
        if let Some(&label) = self.exit_nodes.get(&nd) {
            return CfgNode::Synthetic(label);
        }
        let end = self.ast.node_loc(nd).end;
        let label = self.out.textual.tw.fresh_label();
        let container = self.container_label(nd);
        self.out
            .textual
            .tw
            .add_tuple("exit_cfg_node", &[label.into(), container.into()]);
        self.emit_location(label, end.unwrap_or_else(|| npe()), end);
        self.exit_nodes.insert(nd, label);
        CfgNode::Synthetic(label)
    }

    /// The targets of a jump of type `ty` (with the target label of a labeled `break` or
    /// `continue`), from the syntactic context.
    ///
    /// Port of WriteSuccessorsVisitor#findTarget. Java's `find(i)` recurses outwards and, at each
    /// enclosing `finally`, adds the outer targets to the normal successors of the `finally` block
    /// and returns its first node instead; here the walk outwards collects those blocks and the
    /// updates are made on the way back, innermost last.
    fn find_target(&mut self, ty: JumpType, label: Option<&JavaString<'_>>) -> Nodes {
        let ast = self.ast;
        let mut finallies = Vec::new();
        let mut result = Vec::new();
        for &c in self.ctxt.iter().rev() {
            let nd = match c {
                Ctxt::Finally(finalizer) => {
                    finallies.push(finalizer);
                    continue;
                }
                Ctxt::Node(nd) => nd,
            };
            let ntype = ast.node_type(nd);
            if ntype.is(NodeClass::Loop) {
                let labelled = || label.is_some_and(|l| self.loop_labels.contains(nd, l));
                if ty == JumpType::Continue && (label.is_none() || labelled()) {
                    let target = ast.continue_target(nd);
                    result = one(first_of(ast, target).into());
                    break;
                } else if ty == JumpType::Break && label.is_none() {
                    result = self.following.get(&nd).cloned().unwrap_or_default();
                    break;
                }
            } else if ntype == NodeType::Program || ntype.is(NodeClass::IFunction) {
                if ty == JumpType::Return {
                    result = one(self.exit_node(nd));
                }
                break;
            } else {
                match ast.kind(nd) {
                    NodeKind::SwitchStatement(_) => {
                        if ty == JumpType::Break && label.is_none() {
                            result = self.following.get(&nd).cloned().unwrap_or_default();
                            break;
                        }
                    }
                    NodeKind::LabeledStatement(l) => {
                        let name = identifier_name(ast, req(l.label));
                        if ty == JumpType::Break && label == Some(&name) {
                            result = self.following.get(&nd).cloned().unwrap_or_default();
                            break;
                        }
                    }
                    NodeKind::TryStatement(t) => {
                        if ty == JumpType::Throw && !t.all_handlers.is_empty() {
                            result = one(self.first(t.all_handlers[0]));
                            break;
                        }
                        if let Some(finalizer) = t.finalizer {
                            finallies.push(finalizer);
                        }
                    }
                    _ => break,
                }
            }
        }
        // There is one copy of each `finally` block, so every jump through it merges there.
        for &finalizer in finallies.iter().rev() {
            let following = self.following.remove(&finalizer).unwrap_or_default();
            self.following.insert(finalizer, union(following, result));
            result = one(self.first(finalizer));
        }
        result
    }

    /// Whether Java's `followingCache` entry for `id` is ever read: for loops, `switch` and labeled
    /// statements (break targets), `switch` cases, and `finally` blocks. (`switch` case tests are
    /// recorded explicitly.) Other entries would never be read, so they are not recorded.
    fn records_following(&self, id: NodeId) -> bool {
        let ntype = self.ast.node_type(id);
        ntype.is(NodeClass::Loop)
            || matches!(
                ntype,
                NodeType::SwitchStatement
                    | NodeType::LabeledStatement
                    | NodeType::SwitchCase
                    | NodeType::BlockStatement
            )
    }

    fn add_following(&mut self, id: NodeId, succs: impl FnOnce() -> Nodes) {
        if self.records_following(id) {
            let following = self.following.remove(&id).unwrap_or_default();
            self.following.insert(id, union(following, succs()));
        }
    }

    /// Visits `nd` with `successors` and returns its first node. Port of
    /// WriteSuccessorsVisitor#visitWithSuccessors(Node, Collection).
    fn visit_with(&mut self, nd: Option<NodeId>, successors: Nodes) -> CfgNode {
        let Some(nd) = nd else {
            return CfgNode::Null;
        };
        self.add_following(nd, || successors.clone());
        self.accept(nd, &SuccessorInfo::Simple(successors));
        self.first(nd)
    }

    /// Visits `nd` with separate successors for its truthy and falsy outcomes. Port of
    /// WriteSuccessorsVisitor#visitWithSuccessors(Node, Collection, Collection).
    fn visit_with_split(&mut self, nd: Option<NodeId>, on_true: Nodes, on_false: Nodes) -> CfgNode {
        let Some(nd) = nd else {
            return CfgNode::Null;
        };
        self.add_following(nd, || union(on_true.clone(), on_false.clone()));
        self.accept(nd, &SuccessorInfo::Split { on_true, on_false });
        self.first(nd)
    }

    /// Visits `nodes` in reverse order, each with the first node of the next non-empty one as
    /// successor (the last with `last`), and returns the first node of the sequence.
    ///
    /// Port of WriteSuccessorsVisitor#visitSequence; Java's arguments, nodes and collections, are
    /// flattened into `nodes`, with its last argument as `last` (see [`last`]).
    fn visit_sequence(&mut self, nodes: &[Option<NodeId>], last: Nodes) -> Nodes {
        let mut fst = last;
        for &nd in nodes.iter().rev() {
            let first = self.visit_with(nd, fst.clone());
            if !first.is_null() {
                fst = one(first);
            }
        }
        fst
    }

    /// Port of WriteSuccessorsVisitor#buildFunctionCreation.
    fn build_function_creation(&mut self, nd: NodeId, f: &AFunction, i: &SuccessorInfo) {
        let is_function_expression = self.ast.node_type(nd).is(NodeClass::AFunctionExpression);
        let mut tail = CfgNode::Ast(nd);
        if !is_function_expression && !self.hoisted_fns.contains(&f.id) {
            self.write_successor(tail, f.id.into());
            tail = f.id.into();
        }
        let succs = if is_function_expression {
            i.get(true)
        } else {
            i.all()
        };
        self.write_successors(tail, &succs);
    }

    /// Port of WriteSuccessorsVisitor#buildFunctionBody.
    fn build_function_body(&mut self, nd: NodeId, f: &'a AFunction) {
        self.ctxt.push(Ctxt::Node(nd));
        // the parameters, each preceded by its default (if any), then the rest parameter
        let mut params_and_defaults = Vec::new();
        for (j, &param) in f.params.iter().enumerate() {
            if j < f.defaults.len() {
                params_and_defaults.push(f.defaults[j]);
            }
            params_and_defaults.push(Some(param));
        }
        if f.rest.is_some() {
            params_and_defaults.push(f.rest);
        }

        let entry = self.entry_node(nd);

        // The constructor of a class without a superclass initialises the instance fields before
        // running its body; with a superclass, that happens after `super` calls.
        let mut first_field = None;
        if let Some(&class) = self.constructor_class.get(&nd)
            && aclass(self.ast, class).super_class.is_none()
        {
            let fields = *self
                .instance_fields
                .last()
                .unwrap_or_else(|| panic!("java.util.EmptyStackException"));
            if let Some((first_field_id, last_field)) = fields {
                first_field = Some(first_field_id);
                let body_first = self.first_of(f.body);
                self.write_successor(last_field.into(), body_first);
            }
        }

        let exit = self.exit_node(nd);
        let mut fst = self.visit_sequence(&[f.body], one(exit));
        if let Some(first_field) = first_field {
            fst = one(self.first(first_field));
        }
        let id = if self.ast.node_type(nd) == NodeType::FunctionDeclaration {
            None
        } else {
            f.id
        };
        // The body's hoisted function declarations come after the parameters (see the module
        // documentation).
        fst = self.visit_sequence(&seq![id, &params_and_defaults], fst);
        self.write_successors(entry, &fst);

        self.ctxt.pop();
    }

    /// Port of `WriteSuccessorsVisitor#visit(Node, AClass, SuccessorInfo)`.
    fn visit_class(&mut self, nd: NodeId, ac: &'a AClass, i: &SuccessorInfo) {
        let ast = self.ast;
        let body = class_body(ast, ac);
        for &md in &body.body {
            if is_constructor(ast, md)
                && is_concrete(ast, md)
                && let Some(value) = member(ast, md).value
            {
                self.constructor_class.insert(value, nd);
            }
        }
        self.visit_sequence(&[ac.id, ac.super_class, ac.body], one(nd.into()));
        let succs = self.visit_sequence(
            &seq![
                &static_initializers(ast, body),
                &decorators_of_class(ast, ac, body)
            ],
            i.all(),
        );
        self.write_successors(nd.into(), &succs);
    }

    /// The assignment node is the store, so it comes after both sides; a destructuring pattern is
    /// visited after the value it destructures.
    ///
    /// Port of WriteSuccessorsVisitor#visitAssign.
    fn visit_assign(&mut self, assign: NodeId, lhs: Option<NodeId>, rhs: Option<NodeId>) {
        if is_destructuring_pattern(self.ast, lhs) {
            self.visit_sequence(&[rhs, lhs], one(assign.into()));
        } else {
            self.visit_sequence(&[lhs, rhs], one(assign.into()));
        }
    }

    /// Port of WriteSuccessorsVisitor#visitArrayLike.
    fn visit_array_like(&mut self, nd: NodeId, elements: &[Option<NodeId>], following: Nodes) {
        // `nd` is followed by the first non-omitted element, if any
        match elements.iter().flatten().next() {
            Some(&element) => {
                let first = self.first(element);
                self.write_successor(nd.into(), first);
            }
            None => self.write_successors(nd.into(), &following),
        }
        self.visit_sequence(elements, following);
    }

    /// Port of WriteSuccessorsVisitor#visitObjectLike.
    fn visit_object_like(&mut self, nd: NodeId, properties: &[Option<NodeId>], i: &SuccessorInfo) {
        match properties.first() {
            None => self.write_successors(nd.into(), &i.all()),
            Some(&property) => {
                let first = self.first_of(property);
                self.write_successor(nd.into(), first);
            }
        }
        self.visit_sequence(properties, i.all());
    }

    /// Port of WriteSuccessorsVisitor#preVisitChainable.
    fn pre_visit_chainable(
        &mut self,
        chainable: NodeId,
        on_optional_chain: bool,
        base: Option<NodeId>,
        i: &SuccessorInfo,
    ) {
        // bookkeeping is only needed for optional chains
        if !on_optional_chain {
            return;
        }
        // start of chain
        let root = self
            .chain_roots
            .entry(chainable)
            .or_insert_with(|| i.clone())
            .clone();
        // next step in chain
        if let Some(base) = base
            && self.ast.node_type(base).is(NodeClass::Chainable)
        {
            self.chain_roots.insert(base, root);
        }
    }

    /// Port of WriteSuccessorsVisitor#postVisitChainable.
    fn post_visit_chainable(&mut self, chainable: NodeId, base: Option<NodeId>, optional: bool) {
        if optional {
            let succs = self
                .chain_roots
                .get(&chainable)
                .unwrap_or_else(|| npe())
                .get(false);
            self.write_successors(base.into(), &succs);
        }
        self.chain_roots.remove(&chainable);
    }

    /// Port of WriteSuccessorsVisitor#visitComprehensionBlock.
    fn visit_comprehension_block(
        &mut self,
        nd: &'a ComprehensionExpression,
        index: usize,
        follow: Nodes,
    ) -> CfgNode {
        let Some(&block) = nd.blocks.get(index) else {
            return self.visit_comprehension_filter(nd, follow);
        };
        let b = self
            .ast
            .get::<ComprehensionBlock>(block)
            .unwrap_or_else(|| npe());
        let right_first = self.first_of(b.right);
        self.write_successor(block.into(), right_first);
        let follow = union_node_nodes(self.first_of(b.left), follow);
        self.visit_sequence(&[b.right], follow.clone());
        let next = self.visit_comprehension_block(nd, index + 1, follow);
        self.visit_sequence(&[b.left], last(next));
        self.first(block)
    }

    /// Port of WriteSuccessorsVisitor#visitComprehensionFilter.
    fn visit_comprehension_filter(
        &mut self,
        nd: &'a ComprehensionExpression,
        follow: Nodes,
    ) -> CfgNode {
        match nd.filter {
            Some(filter) => {
                let body = self.visit_comprehension_body(nd, follow.clone());
                self.visit_with_split(Some(filter), one(body), follow);
                self.first(filter)
            }
            None => self.visit_comprehension_body(nd, follow),
        }
    }

    /// Port of WriteSuccessorsVisitor#visitComprehensionBody.
    fn visit_comprehension_body(
        &mut self,
        nd: &'a ComprehensionExpression,
        back: Nodes,
    ) -> CfgNode {
        self.visit_sequence(&[nd.body], back);
        self.first_of(nd.body)
    }

    /// Visits a node whose only CFG children are `children`, which run before it, and which is
    /// followed by `succs` (the common shape `visitSequence(children..., nd); writeSuccessors(nd,
    /// succs)`).
    fn visit_after_children(&mut self, nd: NodeId, children: &[Option<NodeId>], succs: &[CfgNode]) {
        self.visit_sequence(children, one(nd.into()));
        self.write_successors(nd.into(), succs);
    }

    /// The shape `writeSuccessor(nd, First.of(child)); visitSequence(child, i.getAllSuccessors())`.
    fn visit_before_child(&mut self, nd: NodeId, child: Option<NodeId>, i: &SuccessorInfo) {
        let first = self.first_of(child);
        self.write_successor(nd.into(), first);
        self.visit_sequence(&[child], i.all());
    }
}

/// Java's `visitSequence` turns a last argument that is a single node into a singleton, or an
/// empty set if it is `null`.
fn last(n: CfgNode) -> Nodes {
    if n.is_null() { Vec::new() } else { one(n) }
}

fn identifier_name(ast: &Ast, id: NodeId) -> JavaString<'_> {
    ast.js_str(ast.get::<Identifier>(id).unwrap_or_else(|| npe()).name)
}

fn aclass(ast: &Ast, id: NodeId) -> &AClass {
    match ast.kind(id) {
        NodeKind::ClassDeclaration(c) => &c.class,
        NodeKind::ClassExpression(c) => &c.class,
        _ => npe(),
    }
}

fn class_body<'a>(ast: &'a Ast, ac: &AClass) -> &'a ClassBody {
    ast.get::<ClassBody>(req(ac.body)).unwrap_or_else(|| npe())
}

/// The static fields and the bodies of the static initializer blocks of a class.
///
/// Port of WriteSuccessorsVisitor#getStaticInitializers.
fn static_initializers(ast: &Ast, body: &ClassBody) -> Vec<Option<NodeId>> {
    let mut nodes = Vec::new();
    for &m in &body.body {
        match ast.kind(m) {
            NodeKind::FieldDefinition(f) if f.base.is_static() => nodes.push(Some(m)),
            NodeKind::StaticInitializer(s) => nodes.push(s.base.value),
            _ => {}
        }
    }
    nodes
}

/// The decorators of a member, including parameter decorators. Port of
/// WriteSuccessorsVisitor#getMemberDecorators.
fn member_decorators(ast: &Ast, m: NodeId, out: &mut Vec<Option<NodeId>>) {
    match ast.kind(m) {
        NodeKind::MethodDefinition(md) => {
            let value = req(md.base.value);
            let function = ast.function(value).unwrap_or_else(|| npe());
            out.extend_from_slice(&function.parameter_decorators);
            out.extend(md.base.decorators.iter().copied().map(Some));
        }
        _ => out.extend(member(ast, m).decorators.iter().copied().map(Some)),
    }
}

/// The decorators of a class and its members, in evaluation order. Only the evaluation of each
/// decorator is modelled, not its call.
///
/// Port of WriteSuccessorsVisitor#getDecoratorsOfClass.
fn decorators_of_class(ast: &Ast, ac: &AClass, body: &ClassBody) -> Vec<Option<NodeId>> {
    let mut instance = Vec::new();
    let mut statics = Vec::new();
    let mut constructor_parameters = Vec::new();
    for &m in &body.body {
        if !is_concrete(ast, m) {
            continue;
        }
        let out = if is_constructor(ast, m) {
            &mut constructor_parameters
        } else if member(ast, m).is_static() {
            &mut statics
        } else {
            &mut instance
        };
        member_decorators(ast, m, out);
    }
    instance.append(&mut statics);
    instance.append(&mut constructor_parameters);
    instance.extend(ac.decorators.iter().copied().map(Some));
    instance
}

impl<'a, 'i> Visitor<'a, &'i SuccessorInfo, ()> for WriteSuccessors<'a, '_, '_> {
    fn visit_node(&mut self, _: &'a Ast, id: NodeId, c: &'i SuccessorInfo) {
        self.write_successors(id.into(), &c.all());
    }

    fn visit_expression(&mut self, _: &'a Ast, id: NodeId, c: &'i SuccessorInfo) {
        let succs = self.guarded_successors(c, id);
        self.write_successors(id.into(), &succs);
    }

    fn visit_program(&mut self, ast: &'a Ast, id: NodeId, nd: &'a Program, _: &'i SuccessorInfo) {
        self.ctxt.push(Ctxt::Node(id));
        let entry = self.entry_node(id);

        // Only toplevel import declarations are hoisted. jcorn also accepts nested ones, which
        // stay where they are.
        let imports: Vec<NodeId> = nd
            .body
            .iter()
            .copied()
            .filter(|&s| ast.node_type(s) == NodeType::ImportDeclaration)
            .collect();
        self.hoisted_imports.extend(imports.iter().copied());
        let mut import_specifiers = Vec::new();
        for &import in &imports {
            if let Some(d) = ast.get::<ImportDeclaration>(import) {
                import_specifiers.extend(d.specifiers.iter().copied());
            }
        }

        let fns = hoisted_fun_decls(ast, nd.body.iter().copied().map(Some));
        self.hoisted_fns.extend(fns.iter().copied());

        let exit = self.exit_node(id);
        let fst = self.visit_sequence(&seq![&import_specifiers, &fns, &nd.body], one(exit));
        self.write_successors(entry, &fst);
        self.ctxt.pop();
    }

    fn visit_function(&mut self, ast: &'a Ast, id: NodeId, c: &'i SuccessorInfo) {
        let Some(f) = ast.function(id) else {
            npe();
        };
        // per-function caches
        let loop_labels = std::mem::take(&mut self.loop_labels);
        let following = std::mem::take(&mut self.following);
        let chain_roots = std::mem::take(&mut self.chain_roots);

        if let NodeKind::FunctionDeclaration(d) = ast.kind(id)
            && d.has_declare_keyword
        {
            // All 'declared' statements have a no-op CFG node, but their children should not be
            // processed. (Java returns without restoring the caches.)
            self.write_successors(id.into(), &c.all());
            return;
        }
        self.build_function_creation(id, f, c);
        self.build_function_body(id, f);

        self.loop_labels = loop_labels;
        self.following = following;
        self.chain_roots = chain_roots;
    }

    fn visit_class_declaration(
        &mut self,
        _: &'a Ast,
        id: NodeId,
        nd: &'a ClassDeclaration,
        c: &'i SuccessorInfo,
    ) {
        if nd.has_declare_keyword {
            self.write_successors(id.into(), &c.all());
        } else {
            self.visit_class(id, &nd.class, c);
        }
    }

    fn visit_class_expression(
        &mut self,
        _: &'a Ast,
        id: NodeId,
        nd: &'a ClassExpression,
        c: &'i SuccessorInfo,
    ) {
        self.visit_class(id, &nd.class, c);
    }

    fn visit_namespace_declaration(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a NamespaceDeclaration,
        c: &'i SuccessorInfo,
    ) {
        if nd.has_declare_keyword {
            self.write_successors(id.into(), &c.all());
        } else {
            let hoisted = hoisted_fun_decls(ast, nd.body.iter().copied());
            self.hoisted_fns.extend(hoisted.iter().copied());
            self.write_successor(nd.name.into(), id.into());
            let succs = self.visit_sequence(&seq![&hoisted, &nd.body], c.all());
            self.write_successors(id.into(), &succs);
        }
    }

    fn visit_literal(&mut self, ast: &'a Ast, id: NodeId, nd: &'a Literal, c: &'i SuccessorInfo) {
        let succs = c.get(!nd.is_falsy(ast));
        self.write_successors(id.into(), &succs);
    }

    fn visit_block_statement(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a BlockStatement,
        c: &'i SuccessorInfo,
    ) {
        // Hoist function declarations in a block statement to the top of the block. This reflects
        // non-standard behaviour implemented by most engines. See also: ECMAScript "B.3.2
        // Block-Level Function Declarations Web Legacy Compatibility Semantics".
        let hoisted = hoisted_fun_decls(ast, nd.body.iter().copied().map(Some));
        self.hoisted_fns.extend(hoisted.iter().copied());
        let succs = self.visit_sequence(&seq![&hoisted, &nd.body], c.all());
        self.write_successors(id.into(), &succs);
    }

    fn visit_catch_clause(
        &mut self,
        _: &'a Ast,
        id: NodeId,
        nd: &'a CatchClause,
        c: &'i SuccessorInfo,
    ) {
        if nd.guard.is_some() {
            // a guarded catch: the guard may fail and execution continue with the next catch
            // clause (if any)
            self.write_successor(id.into(), nd.param.into());
            let follow = union_node_nodes(self.first_of(nd.body), c.get(false));
            self.visit_sequence(&[nd.param, nd.guard], follow);
            self.visit_sequence(&[nd.body], c.get(true));
        } else if nd.param.is_some() {
            // unguarded catch clauses always execute their body
            self.write_successor(id.into(), nd.param.into());
            self.visit_sequence(&[nd.param, nd.body], c.all());
        } else {
            self.visit_before_child(id, nd.body, c);
        }
    }

    fn visit_labeled_statement(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a LabeledStatement,
        c: &'i SuccessorInfo,
    ) {
        let body = req(nd.body);
        let label = identifier_name(ast, req(nd.label));
        self.loop_labels.add_labeled(id, label, body);
        let first = self.first(body);
        self.write_successor(id.into(), first);
        self.ctxt.push(Ctxt::Node(id));
        self.visit_sequence(&[Some(body)], c.all());
        self.ctxt.pop();
    }

    fn visit_expression_statement(
        &mut self,
        _: &'a Ast,
        id: NodeId,
        nd: &'a ExpressionStatement,
        c: &'i SuccessorInfo,
    ) {
        let first = self.first_of(nd.expression);
        self.write_successor(id.into(), first);
        self.visit_with(nd.expression, c.all());
    }

    fn visit_parenthesized_expression(
        &mut self,
        _: &'a Ast,
        id: NodeId,
        nd: &'a ParenthesizedExpression,
        c: &'i SuccessorInfo,
    ) {
        let expression = req(nd.expression);
        let first = self.first(expression);
        self.write_successor(id.into(), first);
        self.accept(expression, c);
    }

    fn visit_if_statement(
        &mut self,
        _: &'a Ast,
        id: NodeId,
        nd: &'a IfStatement,
        c: &'i SuccessorInfo,
    ) {
        let test = req(nd.test);
        let first = self.first(test);
        self.write_successor(id.into(), first);
        let following = c.all();
        let on_true = one(self.first_of(nd.consequent));
        let on_false = match nd.alternate {
            Some(alternate) => one(self.first(alternate)),
            None => following.clone(),
        };
        self.visit_with_split(Some(test), on_true, on_false);
        self.visit_with(nd.consequent, following.clone());
        self.visit_with(nd.alternate, following);
    }

    fn visit_conditional_expression(
        &mut self,
        _: &'a Ast,
        id: NodeId,
        nd: &'a ConditionalExpression,
        c: &'i SuccessorInfo,
    ) {
        let test = req(nd.test);
        let first = self.first(test);
        self.write_successor(id.into(), first);
        let on_true = one(self.first_of(nd.consequent));
        let on_false = one(self.first_of(nd.alternate));
        self.visit_with_split(Some(test), on_true, on_false);
        self.accept(req(nd.consequent), c);
        self.accept(req(nd.alternate), c);
    }

    fn visit_jump_statement(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a JumpStatement,
        _: &'i SuccessorInfo,
    ) {
        let ty = if ast.node_type(id) == NodeType::BreakStatement {
            JumpType::Break
        } else {
            JumpType::Continue
        };
        let label = nd.label.map(|l| identifier_name(ast, l));
        let succs = self.find_target(ty, label.as_ref());
        self.write_successors(id.into(), &succs);
    }

    fn visit_with_statement(
        &mut self,
        _: &'a Ast,
        id: NodeId,
        nd: &'a WithStatement,
        c: &'i SuccessorInfo,
    ) {
        let first = self.first_of(nd.object);
        self.write_successor(id.into(), first);
        self.visit_sequence(&[nd.object, nd.body], c.all());
    }

    fn visit_switch_statement(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a SwitchStatement,
        c: &'i SuccessorInfo,
    ) {
        self.ctxt.push(Ctxt::Node(id));
        let first = self.first_of(nd.discriminant);
        self.write_successor(id.into(), first);

        let case = |c: NodeId| ast.get::<SwitchCase>(c).unwrap_or_else(|| npe());
        // find all default cases (in a valid program there is only one, but we want to gracefully
        // handle switches with multiple defaults)
        let mut default = Vec::new();
        for &cse in &nd.cases {
            if case(cse).test.is_none() {
                default = union_nodes_node(default, cse.into());
            }
        }

        // compute 'following' for every case label
        for (j, &cse) in nd.cases.iter().enumerate() {
            let Some(test) = case(cse).test else {
                continue;
            };
            // the next non-default clause, else the default clause, else the code after the
            // `switch`
            let following = match nd.cases[j + 1..].iter().find(|&&k| case(k).test.is_some()) {
                Some(&next) => one(next.into()),
                None if !default.is_empty() => default.clone(),
                None => c.all(),
            };
            self.following.insert(test, following);
        }

        let succs = match nd.cases.as_slice() {
            [] => c.all(),
            [c0, c1, ..] if case(*c0).test.is_none() => one(self.first(*c1)),
            [c0, ..] => one(self.first(*c0)),
        };
        self.visit_with(nd.discriminant, succs);
        self.visit_sequence(&seq![&nd.cases], c.all());
        self.ctxt.pop();
    }

    fn visit_switch_case(
        &mut self,
        _: &'a Ast,
        id: NodeId,
        nd: &'a SwitchCase,
        c: &'i SuccessorInfo,
    ) {
        if let Some(test) = nd.test {
            let first = self.first(test);
            self.write_successor(id.into(), first);
        } else if let Some(&stmt) = nd.consequent.first() {
            let first = self.first(stmt);
            self.write_successor(id.into(), first);
        } else {
            let succs = self.following.get(&id).cloned().unwrap_or_else(|| npe());
            self.write_successors(id.into(), &succs);
        }
        let following = nd
            .test
            .and_then(|t| self.following.get(&t).cloned())
            .unwrap_or_default();
        let fst = match nd.consequent.first() {
            None => union(c.all(), following),
            Some(&stmt) => union_node_nodes(self.first(stmt), following),
        };
        self.visit_sequence(&[nd.test], fst);
        self.visit_sequence(&seq![&nd.consequent], c.all());
    }

    fn visit_return_statement(
        &mut self,
        _: &'a Ast,
        id: NodeId,
        nd: &'a ReturnStatement,
        _: &'i SuccessorInfo,
    ) {
        // `return` comes after its operand: it happens once the operand is evaluated.
        self.visit_with(nd.argument, one(id.into()));
        let succs = self.find_target(JumpType::Return, None);
        self.write_successors(id.into(), &succs);
    }

    fn visit_throw_statement(
        &mut self,
        _: &'a Ast,
        id: NodeId,
        nd: &'a ThrowStatement,
        _: &'i SuccessorInfo,
    ) {
        self.visit_with(nd.argument, one(id.into()));
        let succs = self.find_target(JumpType::Throw, None);
        self.write_successors(id.into(), &succs);
    }

    fn visit_try_statement(
        &mut self,
        _: &'a Ast,
        id: NodeId,
        nd: &'a TryStatement,
        c: &'i SuccessorInfo,
    ) {
        let first = self.first_of(nd.block);
        self.write_successor(id.into(), first);
        if let Some(finalizer) = nd.finalizer {
            self.following.insert(finalizer, c.all());
        }

        self.ctxt.push(Ctxt::Node(id));
        let fst = match nd.finalizer {
            Some(finalizer) => one(self.first(finalizer)),
            None => c.all(),
        };
        self.visit_with(nd.block, fst.clone());
        self.ctxt.pop();

        if let Some(finalizer) = nd.finalizer {
            self.ctxt.push(Ctxt::Finally(finalizer));
        }
        let handlers = &nd.all_handlers;
        for (j, &handler) in handlers.iter().enumerate() {
            match handlers.get(j + 1) {
                Some(&next) => self.visit_with_split(Some(handler), fst.clone(), one(next.into())),
                None => self.visit_with(Some(handler), fst.clone()),
            };
        }

        if let Some(finalizer) = nd.finalizer {
            self.ctxt.pop();
            let following = self.following.get(&finalizer).cloned().unwrap_or_default();
            self.visit_with(Some(finalizer), following);
        }
    }

    fn visit_variable_declaration(
        &mut self,
        _: &'a Ast,
        id: NodeId,
        nd: &'a VariableDeclaration,
        c: &'i SuccessorInfo,
    ) {
        if nd.has_declare_keyword {
            self.write_successors(id.into(), &c.all());
        } else {
            let first = self.first(first_element(&nd.declarations));
            self.write_successor(id.into(), first);
            self.visit_sequence(&seq![&nd.declarations], c.all());
        }
    }

    fn visit_import_whole_declaration(
        &mut self,
        _: &'a Ast,
        id: NodeId,
        nd: &'a ImportWholeDeclaration,
        c: &'i SuccessorInfo,
    ) {
        self.visit_after_children(id, &[nd.lhs, nd.rhs], &c.all());
    }

    fn visit_export_whole_declaration(
        &mut self,
        _: &'a Ast,
        id: NodeId,
        nd: &'a ExportWholeDeclaration,
        c: &'i SuccessorInfo,
    ) {
        self.visit_before_child(id, nd.rhs, c);
    }

    fn visit_let_statement(
        &mut self,
        _: &'a Ast,
        id: NodeId,
        nd: &'a LetStatement,
        c: &'i SuccessorInfo,
    ) {
        let first = self.first(first_element(&nd.head));
        self.write_successor(id.into(), first);
        self.visit_sequence(&seq![&nd.head, nd.body], c.all());
    }

    fn visit_let_expression(
        &mut self,
        _: &'a Ast,
        id: NodeId,
        nd: &'a LetExpression,
        c: &'i SuccessorInfo,
    ) {
        let first = self.first(first_element(&nd.head));
        self.write_successor(id.into(), first);
        let succs = self.guarded_successors(c, id);
        self.visit_sequence(&seq![&nd.head, nd.body], succs);
    }

    fn visit_while_statement(
        &mut self,
        _: &'a Ast,
        id: NodeId,
        nd: &'a WhileStatement,
        c: &'i SuccessorInfo,
    ) {
        let test = req(nd.test);
        let test_start = self.first(test);
        self.write_successor(id.into(), test_start);
        self.ctxt.push(Ctxt::Node(id));
        self.visit_with(nd.body, one(test_start));
        let body_first = self.first_of(nd.body);
        self.visit_with_split(Some(test), one(body_first), c.all());
        self.ctxt.pop();
    }

    fn visit_do_while_statement(
        &mut self,
        _: &'a Ast,
        id: NodeId,
        nd: &'a DoWhileStatement,
        c: &'i SuccessorInfo,
    ) {
        let body = self.first_of(nd.body);
        self.write_successor(id.into(), body);
        self.ctxt.push(Ctxt::Node(id));
        let test_first = self.first_of(nd.test);
        self.visit_with(nd.body, one(test_first));
        self.visit_with_split(nd.test, one(body), c.all());
        self.ctxt.pop();
    }

    fn visit_enhanced_for_statement(
        &mut self,
        _: &'a Ast,
        id: NodeId,
        nd: &'a EnhancedForStatement,
        c: &'i SuccessorInfo,
    ) {
        self.visit_sequence(&[nd.right], one(id.into()));
        let first = self.first_of(nd.left);
        self.write_successor(id.into(), first);
        self.write_successors(id.into(), &c.all());
        self.ctxt.push(Ctxt::Node(id));
        self.visit_sequence(&[nd.left, nd.default_value, nd.body], one(id.into()));
        self.ctxt.pop();
    }

    fn visit_for_statement(
        &mut self,
        _: &'a Ast,
        id: NodeId,
        nd: &'a ForStatement,
        c: &'i SuccessorInfo,
    ) {
        let first = self.first_of(nd.init.or(nd.test).or(nd.body));
        self.write_successor(id.into(), first);
        self.ctxt.push(Ctxt::Node(id));
        let fst = self.first_of(nd.test.or(nd.body));
        self.visit_with(nd.init, one(fst));
        if let Some(test) = nd.test {
            let body_first = self.first_of(nd.body);
            self.visit_with_split(Some(test), one(body_first), c.all());
        }
        self.visit_sequence(&[nd.body, nd.update], last(fst));
        self.ctxt.pop();
    }

    fn visit_sequence_expression(
        &mut self,
        _: &'a Ast,
        id: NodeId,
        nd: &'a SequenceExpression,
        c: &'i SuccessorInfo,
    ) {
        let expressions = &nd.expressions;
        let first = self.first(first_element(expressions));
        self.write_successor(id.into(), first);
        let n = expressions.len() - 1;
        self.accept(expressions[n], c);
        let mut next = self.first(expressions[n]);
        for &e in expressions[..n].iter().rev() {
            next = self.visit_with(Some(e), one(next));
        }
    }

    fn visit_array_expression(
        &mut self,
        _: &'a Ast,
        id: NodeId,
        nd: &'a ArrayExpression,
        c: &'i SuccessorInfo,
    ) {
        self.visit_array_like(id, &nd.elements, c.all());
    }

    fn visit_array_pattern(
        &mut self,
        _: &'a Ast,
        id: NodeId,
        nd: &'a ArrayPattern,
        c: &'i SuccessorInfo,
    ) {
        // all pattern elements and default expressions in order, with the default expressions
        // preceding their corresponding elements
        let mut elements_and_defaults = Vec::new();
        for (j, &element) in nd.elements.iter().enumerate() {
            let default = nd
                .defaults
                .get(j)
                .copied()
                .unwrap_or_else(|| out_of_bounds(j as isize, nd.defaults.len()));
            elements_and_defaults.push(default);
            elements_and_defaults.push(element);
        }
        if nd.rest_pattern.is_some() {
            elements_and_defaults.push(nd.rest_pattern);
        }
        self.visit_array_like(id, &elements_and_defaults, c.all());
    }

    fn visit_object_expression(
        &mut self,
        _: &'a Ast,
        id: NodeId,
        nd: &'a ObjectExpression,
        c: &'i SuccessorInfo,
    ) {
        self.visit_object_like(id, &seq![&nd.properties], c);
    }

    fn visit_object_pattern(
        &mut self,
        _: &'a Ast,
        id: NodeId,
        nd: &'a ObjectPattern,
        c: &'i SuccessorInfo,
    ) {
        let mut properties = seq![&nd.properties];
        if nd.rest_pattern.is_some() {
            properties.push(nd.rest_pattern);
        }
        self.visit_object_like(id, &properties, c);
    }

    fn visit_class_body(
        &mut self,
        ast: &'a Ast,
        _: NodeId,
        nd: &'a ClassBody,
        c: &'i SuccessorInfo,
    ) {
        let fields: Vec<NodeId> = nd
            .body
            .iter()
            .copied()
            .filter(|&m| {
                matches!(ast.kind(m), NodeKind::FieldDefinition(f) if !f.base.is_static() && f.is_concrete())
            })
            .collect();
        match (fields.first(), fields.last()) {
            (Some(&first), Some(&last)) => {
                self.visit_sequence(&seq![&fields], Vec::new());
                self.instance_fields.push(Some((first, last)));
            }
            _ => self.instance_fields.push(None),
        }
        let methods: Vec<Option<NodeId>> = nd
            .body
            .iter()
            .copied()
            .filter(|&m| ast.node_type(m) == NodeType::MethodDefinition)
            .map(Some)
            .collect();
        self.visit_sequence(&methods, c.all());
        self.instance_fields.pop();
    }

    fn visit_property(&mut self, _: &'a Ast, id: NodeId, nd: &'a Property, c: &'i SuccessorInfo) {
        self.visit_after_children(
            id,
            &seq![nd.key, nd.value, nd.default_value, &nd.decorators],
            &c.all(),
        );
    }

    fn visit_member_definition(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a MemberDefinition,
        c: &'i SuccessorInfo,
    ) {
        if is_concrete(ast, id) && !is_parameter_field(ast, id) {
            self.visit_sequence(&[nd.key, nd.value], one(id.into()));
        }
        self.write_successors(id.into(), &c.all());
    }

    fn visit_assignment_expression(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a ABinaryExpression,
        c: &'i SuccessorInfo,
    ) {
        // `a &&= b` expands to `a && (a = b);` The CFG is a conditional assignment, so we go
        // through the assignment `nd` last.
        let op = ast.text(nd.operator);
        if matches!(op, "&&=" | "||=" | "??=") {
            let right_first = self.first(nd.right);
            if op == "&&=" {
                // from lhs to rhs on truthy. from lhs to false-branch on falsy.
                self.visit_with_split(Some(nd.left), one(right_first), c.get(false));
            } else if op == "||=" {
                // from lhs to true-branch on truthy. from lhs to rhs on falsy.
                self.visit_with_split(Some(nd.left), c.get(true), one(right_first));
            } else {
                // the union of the above - truthyness is unknown.
                self.visit_with(Some(nd.left), union_node_nodes(right_first, c.all()));
            }
            // from right to assignment.
            self.visit_with(Some(nd.right), one(id.into()));
        } else {
            self.visit_assign(id, Some(nd.left), Some(nd.right));
        }
        let succs = self.guarded_successors(c, id);
        self.write_successors(id.into(), &succs);
    }

    fn visit_binary_expression(
        &mut self,
        _: &'a Ast,
        id: NodeId,
        nd: &'a ABinaryExpression,
        c: &'i SuccessorInfo,
    ) {
        if self.ast.text(nd.operator) == "??" {
            // the nullish coalescing operator is short-circuiting, but we do not add guards for it
            let first = self.first(nd.left);
            self.write_successor(id.into(), first);
            // short-circuiting happens with both truthy and falsy values
            let left_succs = union_node_nodes(self.first(nd.right), c.all());
            self.visit_with(Some(nd.left), left_succs);
            self.accept(nd.right, c);
        } else {
            self.visit_sequence(&[Some(nd.left), Some(nd.right)], one(id.into()));
            let succs = self.guarded_successors(c, id);
            self.write_successors(id.into(), &succs);
        }
    }

    fn visit_variable_declarator(
        &mut self,
        _: &'a Ast,
        id: NodeId,
        nd: &'a VariableDeclarator,
        c: &'i SuccessorInfo,
    ) {
        self.visit_assign(id, nd.id, nd.init);
        self.write_successors(id.into(), &c.all());
    }

    // A short-circuiting operator acts like an `if`: it comes before its operands, and the left
    // operand's outcome decides whether the right one is evaluated.
    fn visit_logical_expression(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a ABinaryExpression,
        c: &'i SuccessorInfo,
    ) {
        let first = self.first(nd.left);
        self.write_successor(id.into(), first);
        let right_first = self.first(nd.right);
        if ast.text(nd.operator) == "&&" {
            self.visit_with_split(Some(nd.left), one(right_first), c.get(false));
        } else {
            self.visit_with_split(Some(nd.left), c.get(true), one(right_first));
        }
        self.accept(nd.right, c);
    }

    fn visit_spread_element(
        &mut self,
        _: &'a Ast,
        id: NodeId,
        nd: &'a SpreadElement,
        c: &'i SuccessorInfo,
    ) {
        self.visit_with(nd.argument, one(id.into()));
        self.write_successors(id.into(), &c.all());
    }

    fn visit_unary_expression(
        &mut self,
        _: &'a Ast,
        id: NodeId,
        nd: &'a UnaryExpression,
        c: &'i SuccessorInfo,
    ) {
        self.visit_with(nd.argument, one(id.into()));
        let succs = self.guarded_successors(c, id);
        self.write_successors(id.into(), &succs);
    }

    fn visit_update_expression(
        &mut self,
        _: &'a Ast,
        id: NodeId,
        nd: &'a UpdateExpression,
        c: &'i SuccessorInfo,
    ) {
        self.visit_with(nd.argument, one(id.into()));
        let succs = self.guarded_successors(c, id);
        self.write_successors(id.into(), &succs);
    }

    fn visit_yield_expression(
        &mut self,
        _: &'a Ast,
        id: NodeId,
        nd: &'a YieldExpression,
        c: &'i SuccessorInfo,
    ) {
        self.visit_with(nd.argument, one(id.into()));
        // yield expressions may throw
        let throw = self.find_target(JumpType::Throw, None);
        let succs = self.guarded_successors(c, id);
        self.write_successors(id.into(), &union(throw, succs));
    }

    fn visit_member_expression(
        &mut self,
        _: &'a Ast,
        id: NodeId,
        nd: &'a MemberExpression,
        c: &'i SuccessorInfo,
    ) {
        self.pre_visit_chainable(id, nd.on_optional_chain, nd.object, c);
        self.visit_sequence(&[nd.object, nd.property], one(id.into()));
        // property accesses may throw
        let throw = self.find_target(JumpType::Throw, None);
        let succs = self.guarded_successors(c, id);
        self.write_successors(id.into(), &union(throw, succs));
        self.post_visit_chainable(id, nd.object, nd.optional);
    }

    fn visit_invoke_expression(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a InvokeExpression,
        c: &'i SuccessorInfo,
    ) {
        self.pre_visit_chainable(id, nd.on_optional_chain, nd.callee, c);
        self.visit_sequence(&seq![nd.callee, &nd.arguments], one(id.into()));
        let mut succs = self.guarded_successors(c, id);
        if ast.node_type(id) == NodeType::CallExpression
            && nd
                .callee
                .is_some_and(|c| ast.node_type(c) == NodeType::Super)
            && let Some(&Some((first_field, last_field))) = self.instance_fields.last()
        {
            self.write_successors(last_field.into(), &succs);
            succs = one(self.first(first_field));
        }
        // calls may throw
        let throw = self.find_target(JumpType::Throw, None);
        self.write_successors(id.into(), &union(throw, succs));
        self.post_visit_chainable(id, nd.callee, nd.optional);
    }

    fn visit_tagged_template_expression(
        &mut self,
        _: &'a Ast,
        id: NodeId,
        nd: &'a TaggedTemplateExpression,
        c: &'i SuccessorInfo,
    ) {
        let first = self.first_of(nd.tag);
        self.write_successor(id.into(), first);
        let succs = self.guarded_successors(c, id);
        self.visit_sequence(&[nd.tag, nd.quasi], succs);
    }

    fn visit_template_literal(
        &mut self,
        _: &'a Ast,
        id: NodeId,
        nd: &'a TemplateLiteral,
        c: &'i SuccessorInfo,
    ) {
        match nd.children.first() {
            None => self.write_successors(id.into(), &c.get(false)),
            Some(&child) => {
                let first = self.first(child);
                self.write_successor(id.into(), first);
                let succs = self.guarded_successors(c, id);
                self.visit_sequence(&seq![&nd.children], succs);
            }
        }
    }

    fn visit_comprehension_expression(
        &mut self,
        _: &'a Ast,
        id: NodeId,
        nd: &'a ComprehensionExpression,
        c: &'i SuccessorInfo,
    ) {
        let first = self.visit_comprehension_block(nd, 0, c.get(true));
        self.write_successor(id.into(), first);
    }

    fn visit_export_all_declaration(
        &mut self,
        _: &'a Ast,
        id: NodeId,
        nd: &'a ExportAllDeclaration,
        c: &'i SuccessorInfo,
    ) {
        self.visit_before_child(id, nd.source, c);
    }

    fn visit_export_default_declaration(
        &mut self,
        _: &'a Ast,
        id: NodeId,
        nd: &'a ExportDefaultDeclaration,
        c: &'i SuccessorInfo,
    ) {
        self.visit_before_child(id, nd.declaration, c);
    }

    fn visit_export_named_declaration(
        &mut self,
        _: &'a Ast,
        id: NodeId,
        nd: &'a ExportNamedDeclaration,
        c: &'i SuccessorInfo,
    ) {
        if nd.declaration.is_some() {
            self.visit_before_child(id, nd.declaration, c);
        } else if let Some(source) = nd.source {
            let first = self.first(source);
            self.write_successor(id.into(), first);
            self.visit_sequence(&seq![source, &nd.specifiers], c.all());
        } else if let Some(&specifier) = nd.specifiers.first() {
            let first = self.first(specifier);
            self.write_successor(id.into(), first);
            self.visit_sequence(&seq![&nd.specifiers], c.all());
        } else {
            self.write_successors(id.into(), &c.all());
        }
    }

    fn visit_export_specifier(
        &mut self,
        _: &'a Ast,
        id: NodeId,
        nd: &'a ExportSpecifier,
        c: &'i SuccessorInfo,
    ) {
        let first = self.first_of(nd.local);
        self.write_successor(id.into(), first);
        self.visit_sequence(&[nd.local, nd.exported], c.all());
    }

    fn visit_export_default_specifier(
        &mut self,
        _: &'a Ast,
        id: NodeId,
        nd: &'a ExportSpecifier,
        c: &'i SuccessorInfo,
    ) {
        self.visit_before_child(id, nd.exported, c);
    }

    fn visit_export_namespace_specifier(
        &mut self,
        _: &'a Ast,
        id: NodeId,
        nd: &'a ExportSpecifier,
        c: &'i SuccessorInfo,
    ) {
        self.visit_before_child(id, nd.exported, c);
    }

    fn visit_import_declaration(
        &mut self,
        _: &'a Ast,
        id: NodeId,
        nd: &'a ImportDeclaration,
        c: &'i SuccessorInfo,
    ) {
        match nd.specifiers.first() {
            Some(&specifier) if !self.hoisted_imports.contains(&id) => {
                let first = self.first(specifier);
                self.write_successor(id.into(), first);
                self.visit_sequence(&seq![&nd.specifiers], c.all());
            }
            _ => self.write_successors(id.into(), &c.all()),
        }
    }

    fn visit_import_specifier(
        &mut self,
        _: &'a Ast,
        id: NodeId,
        _: &'a ImportSpecifier,
        c: &'i SuccessorInfo,
    ) {
        self.write_successors(id.into(), &c.all());
    }

    fn visit_jsx_element(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a JSXElement,
        c: &'i SuccessorInfo,
    ) {
        let open = jsx_opening_element(ast, req(nd.opening_element));
        let children = match open.name {
            None => seq![&nd.children],
            Some(name) => seq![name, &open.attributes, &nd.children],
        };
        self.visit_after_children(id, &children, &c.get(true));
    }

    fn visit_jsx_member_expression(
        &mut self,
        _: &'a Ast,
        id: NodeId,
        nd: &'a JSXMemberExpression,
        c: &'i SuccessorInfo,
    ) {
        self.visit_after_children(id, &[nd.object, nd.property], &c.all());
    }

    fn visit_jsx_namespaced_name(
        &mut self,
        _: &'a Ast,
        id: NodeId,
        nd: &'a JSXNamespacedName,
        c: &'i SuccessorInfo,
    ) {
        self.visit_after_children(id, &[nd.namespace, nd.name], &c.all());
    }

    fn visit_jsx_attribute(
        &mut self,
        _: &'a Ast,
        id: NodeId,
        nd: &'a JSXAttribute,
        c: &'i SuccessorInfo,
    ) {
        self.visit_after_children(id, &[nd.name, nd.value], &c.all());
    }

    fn visit_jsx_spread_attribute(
        &mut self,
        _: &'a Ast,
        id: NodeId,
        nd: &'a JSXSpreadAttribute,
        c: &'i SuccessorInfo,
    ) {
        self.visit_with(nd.argument, one(id.into()));
        let key = self.out.keys.key(id);
        let prop = self
            .out
            .textual
            .tw
            .local_id(key.with_kind("JSXSpreadAttribute"));
        let spread = self.out.textual.tw.local_id(key);
        self.out
            .textual
            .tw
            .add_tuple("successor", &[spread.into(), prop.into()]);
        for succ in c.all() {
            self.write_successor_key(prop, succ);
        }
    }

    fn visit_jsx_expression_container(
        &mut self,
        _: &'a Ast,
        _: NodeId,
        nd: &'a JSXExpressionContainer,
        c: &'i SuccessorInfo,
    ) {
        self.accept(req(nd.expression), c);
    }

    fn visit_await_expression(
        &mut self,
        _: &'a Ast,
        id: NodeId,
        nd: &'a AwaitExpression,
        c: &'i SuccessorInfo,
    ) {
        self.visit_sequence(&[nd.argument], one(id.into()));
        // `await` may throw
        let throw = self.find_target(JumpType::Throw, None);
        let succs = self.guarded_successors(c, id);
        self.write_successors(id.into(), &union(throw, succs));
    }

    fn visit_decorator(&mut self, _: &'a Ast, id: NodeId, nd: &'a Decorator, c: &'i SuccessorInfo) {
        self.visit_after_children(id, &[nd.expression], &c.all());
    }

    fn visit_bind_expression(
        &mut self,
        _: &'a Ast,
        id: NodeId,
        nd: &'a BindExpression,
        c: &'i SuccessorInfo,
    ) {
        self.visit_after_children(id, &[nd.object, nd.callee], &c.get(true));
    }

    fn visit_external_module_reference(
        &mut self,
        _: &'a Ast,
        id: NodeId,
        nd: &'a ExternalModuleReference,
        c: &'i SuccessorInfo,
    ) {
        self.visit_after_children(id, &[nd.expression], &c.all());
    }

    fn visit_dynamic_import(
        &mut self,
        _: &'a Ast,
        id: NodeId,
        nd: &'a DynamicImport,
        c: &'i SuccessorInfo,
    ) {
        self.visit_after_children(id, &[nd.source], &c.get(true));
    }

    fn visit_expression_with_type_arguments(
        &mut self,
        _: &'a Ast,
        id: NodeId,
        nd: &'a ExpressionWithTypeArguments,
        c: &'i SuccessorInfo,
    ) {
        self.visit_after_children(id, &[nd.expression], &c.all());
    }

    fn visit_type_assertion(
        &mut self,
        _: &'a Ast,
        id: NodeId,
        nd: &'a TypeAssertion,
        c: &'i SuccessorInfo,
    ) {
        self.visit_after_children(id, &[nd.expression], &c.all());
    }

    fn visit_satisfies_expr(
        &mut self,
        _: &'a Ast,
        id: NodeId,
        nd: &'a SatisfiesExpr,
        c: &'i SuccessorInfo,
    ) {
        self.visit_after_children(id, &[nd.expression], &c.all());
    }

    fn visit_non_null_assertion(
        &mut self,
        _: &'a Ast,
        id: NodeId,
        nd: &'a NonNullAssertion,
        c: &'i SuccessorInfo,
    ) {
        self.visit_after_children(id, &[nd.expression], &c.all());
    }

    fn visit_enum_declaration(
        &mut self,
        _: &'a Ast,
        id: NodeId,
        nd: &'a EnumDeclaration,
        c: &'i SuccessorInfo,
    ) {
        self.visit_after_children(id, &seq![nd.id, &nd.members, &nd.decorators], &c.all());
    }

    fn visit_enum_member(
        &mut self,
        _: &'a Ast,
        id: NodeId,
        nd: &'a EnumMember,
        c: &'i SuccessorInfo,
    ) {
        self.visit_after_children(id, &[nd.id, nd.initializer], &c.all());
    }

    fn visit_decorator_list(
        &mut self,
        _: &'a Ast,
        id: NodeId,
        nd: &'a DecoratorList,
        c: &'i SuccessorInfo,
    ) {
        self.visit_after_children(id, &seq![&nd.decorators], &c.all());
    }

    fn visit_xml_any_name(
        &mut self,
        _: &'a Ast,
        id: NodeId,
        _: &'a XMLAnyName,
        c: &'i SuccessorInfo,
    ) {
        self.write_successors(id.into(), &c.all());
    }

    fn visit_xml_attribute_selector(
        &mut self,
        _: &'a Ast,
        id: NodeId,
        nd: &'a XMLAttributeSelector,
        c: &'i SuccessorInfo,
    ) {
        self.visit_after_children(id, &[nd.attribute], &c.all());
    }

    fn visit_xml_filter_expression(
        &mut self,
        _: &'a Ast,
        id: NodeId,
        nd: &'a XMLFilterExpression,
        c: &'i SuccessorInfo,
    ) {
        self.visit_after_children(id, &[nd.left, nd.right], &c.all());
    }

    fn visit_xml_dot_dot_expression(
        &mut self,
        _: &'a Ast,
        id: NodeId,
        nd: &'a XMLDotDotExpression,
        c: &'i SuccessorInfo,
    ) {
        self.visit_after_children(id, &[nd.left, nd.right], &c.all());
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::Arc;

    use codeql_js_ast::{
        AFunctionExpression, Ast, BlockStatement, ExpressionStatement, Identifier, JumpStatement,
        LabeledStatement, NodeId, NodeKind, Position, Program, SourceLocation, Text,
        WhileStatement,
    };
    use codeql_js_trap::{LocationManager, PathTransformer, TrapWriter};

    use super::{CFG_STACK_SIZE, CfgExtractor, MAX_DEPTH};
    use crate::extract::ast::NodeLabels;
    use crate::extract::metrics::ExtractionMetrics;
    use crate::extract::textual::TextualExtractor;

    fn loc() -> SourceLocation {
        SourceLocation::new(
            Text::in_source(0, 2),
            Position::new(1, 0, 0),
            Position::new(1, 2, 2),
        )
    }

    /// The `successor` tuples of a program consisting of `stmt`, and the labels of `watch`.
    fn successors(mut ast: Ast, stmt: NodeId, watch: &[NodeId]) -> (Vec<String>, Vec<String>) {
        let program = ast.alloc_at(
            loc(),
            NodeKind::Program(Box::new(Program {
                body: vec![stmt],
                source_type: None,
            })),
        );
        let mut tw = TrapWriter::in_memory(Arc::new(PathTransformer::new(None, false)));
        let file = tw.fresh_label();
        let toplevel = tw.fresh_label();
        let watched = watch
            .iter()
            .map(|&id| NodeLabels { parse: 0 }.label(&mut tw, id).to_string())
            .collect();
        let mut lm = LocationManager::new("f.js".into(), file);
        let mut metrics = ExtractionMetrics::new();
        let mut textual = TextualExtractor::new(
            &mut tw,
            &mut lm,
            ast.source(),
            false,
            &mut metrics,
            Path::new("f.js"),
        );
        CfgExtractor::new(&mut textual, toplevel, NodeLabels { parse: 0 }).extract(&ast, program);
        let trap = String::from_utf8(tw.finish().unwrap()).unwrap();
        let succs = trap
            .lines()
            .filter(|l| l.starts_with("successor("))
            .map(str::to_owned)
            .collect();
        (succs, watched)
    }

    /// The number of `successor` tuples for `{{...{}...}}` with `n` nested blocks.
    fn nested_blocks(n: usize) -> usize {
        let mut ast = Ast::new("{}".into());
        let mut block = ast.alloc_at(
            loc(),
            NodeKind::BlockStatement(BlockStatement { body: Vec::new() }),
        );
        for _ in 1..n {
            let body: Vec<NodeId> = vec![block];
            block = ast.alloc_at(loc(), NodeKind::BlockStatement(BlockStatement { body }));
        }
        successors(ast, block, &[]).0.len()
    }

    fn on_big_stack<T: Send + 'static>(
        f: impl FnOnce() -> T + Send + 'static,
    ) -> std::thread::Result<T> {
        std::thread::Builder::new()
            .stack_size(1 << 30)
            .spawn(f)
            .unwrap()
            .join()
    }

    /// The number of `successor` tuples for `x = a => a => ... => x` with `n` arrow functions, the
    /// shape taking the most stack per level, extracted on a [`CFG_STACK_SIZE`] stack. The deepest
    /// `accept` is at depth `n + 3` (program, statement, arrows, innermost identifier).
    fn nested_arrows(n: usize) -> std::thread::Result<usize> {
        std::thread::Builder::new()
            .stack_size(CFG_STACK_SIZE)
            .spawn(move || {
                let mut ast = Ast::new("{}".into());
                let name = ast.alloc_text("x").into();
                let mut body = ast.alloc_at(loc(), NodeKind::Identifier(Identifier { name }));
                for _ in 0..n {
                    let mut function = ast.make_function(Vec::new());
                    function.body = Some(body);
                    body = ast.alloc_at(
                        loc(),
                        NodeKind::ArrowFunctionExpression(Box::new(AFunctionExpression {
                            function,
                        })),
                    );
                }
                let stmt = ast.alloc_at(
                    loc(),
                    NodeKind::ExpressionStatement(ExpressionStatement {
                        expression: Some(body),
                    }),
                );
                successors(ast, stmt, &[]).0.len()
            })
            .unwrap()
            .join()
    }

    #[test]
    #[cfg_attr(debug_assertions, ignore = "needs a release build for CFG_STACK_SIZE")]
    fn nesting_up_to_the_guard_is_extracted() {
        assert!(nested_arrows(MAX_DEPTH - 3).unwrap() > MAX_DEPTH);
    }

    #[test]
    #[cfg_attr(debug_assertions, ignore = "needs a release build for CFG_STACK_SIZE")]
    fn nesting_beyond_the_guard_fails_like_java() {
        let err = nested_arrows(MAX_DEPTH - 2).unwrap_err();
        assert_eq!(
            err.downcast_ref::<&str>(),
            Some(&"java.lang.StackOverflowError")
        );
    }

    #[test]
    fn nested_blocks_are_extracted() {
        // entry -> program's block -> ... -> innermost block -> exit
        assert_eq!(on_big_stack(|| nested_blocks(10_000)).unwrap(), 10_001);
    }

    #[test]
    fn deeply_nested_labels_are_cheap() {
        // l0: l1: ... l<n-1>: while (x) continue l0;
        // Java copies the enclosing labels into every nested statement's set (quadratic) and fails
        // from about 30,750 such labels with its default heap; the Rust sets share their tails.
        let n = 34_000;
        let result = on_big_stack(move || {
            let mut ast = Ast::new("{}".into());
            let ident = |ast: &mut Ast, name: &str| {
                let name = ast.alloc_text(name).into();
                ast.alloc_at(loc(), NodeKind::Identifier(Identifier { name }))
            };
            let l0 = ident(&mut ast, "l0");
            let jump = ast.alloc_at(
                loc(),
                NodeKind::ContinueStatement(JumpStatement { label: Some(l0) }),
            );
            let test = ident(&mut ast, "x");
            let mut stmt = ast.alloc_at(
                loc(),
                NodeKind::WhileStatement(WhileStatement {
                    body: Some(jump),
                    test: Some(test),
                }),
            );
            for i in (0..n).rev() {
                let label = ident(&mut ast, &format!("l{i}"));
                stmt = ast.alloc_at(
                    loc(),
                    NodeKind::LabeledStatement(LabeledStatement {
                        label: Some(label),
                        body: Some(stmt),
                    }),
                );
            }
            successors(ast, stmt, &[jump, test])
        });
        let (succs, watched) = result.unwrap();
        // `continue l0` goes to the loop test, which needs the loop's labels from all n levels
        let edge = format!("successor({},{})", watched[0], watched[1]);
        assert!(succs.contains(&edge), "missing {edge}");
    }
}
