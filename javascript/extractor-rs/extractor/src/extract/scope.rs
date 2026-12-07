//! Scopes and variable resolution. Port of `com.semmle.js.extractor.ScopeManager`, `ScopeKind` and
//! `DeclaredNames`.
//!
//! The scope manager emits the `scopes`, `scopenodes`, `scopenesting`, `variables`,
//! `local_type_names` and `local_namespace_names` tuples and resolves names to the labels of their
//! declarations. One scope manager is used per file (an HTML file shares it between its scripts).

use std::collections::{HashMap, HashSet};

use codeql_js_ast::{Ast, Identifier, NodeId, NodeKind, NodeType};
use codeql_js_trap::{Label, LocalKey, TrapWriter, Value};

/// A kind of scope, the `@scope` type in the dbscheme. Port of `com.semmle.js.extractor.ScopeKind`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScopeKind {
    Global = 0,
    Function = 1,
    Catch = 2,
    Module = 3,
    Block = 4,
    For = 5,
    ForIn = 6,
    ComprehensionBlock = 7,
    ClassExpr = 8,
    Namespace = 9,
    ClassDecl = 10,
    Interface = 11,
    TypeAlias = 12,
    MappedType = 13,
    Enum = 14,
    ExternalModule = 15,
    ConditionalType = 16,
}

impl ScopeKind {
    /// The kind of scope a node induces (Java `ScopeManager.scopeKinds`, keyed by `getType()`).
    pub fn of(node_type: NodeType) -> Option<ScopeKind> {
        Some(match node_type {
            NodeType::Program => ScopeKind::Global,
            NodeType::FunctionDeclaration
            | NodeType::FunctionExpression
            | NodeType::ArrowFunctionExpression => ScopeKind::Function,
            NodeType::CatchClause => ScopeKind::Catch,
            NodeType::BlockStatement
            | NodeType::SwitchStatement
            | NodeType::LetStatement
            | NodeType::LetExpression => ScopeKind::Block,
            NodeType::ForStatement => ScopeKind::For,
            NodeType::ForInStatement | NodeType::ForOfStatement => ScopeKind::ForIn,
            NodeType::ComprehensionBlock => ScopeKind::ComprehensionBlock,
            NodeType::ClassExpression => ScopeKind::ClassExpr,
            NodeType::NamespaceDeclaration => ScopeKind::Namespace,
            NodeType::ClassDeclaration => ScopeKind::ClassDecl,
            NodeType::InterfaceDeclaration => ScopeKind::Interface,
            NodeType::TypeAliasDeclaration => ScopeKind::TypeAlias,
            NodeType::MappedTypeExpr => ScopeKind::MappedType,
            NodeType::EnumDeclaration => ScopeKind::Enum,
            NodeType::ExternalModuleDeclaration => ScopeKind::ExternalModule,
            NodeType::ConditionalTypeExpr => ScopeKind::ConditionalType,
            _ => return None,
        })
    }
}

/// What a file may contain. Port of `com.semmle.js.extractor.ScopeManager.FileKind`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileKind {
    /// Any file not specific to one of the other file kinds.
    Plain,
    /// A file potentially containing template tags.
    Template,
}

/// The declaration spaces a name is declared in. Port of `ScopeManager.DeclKind`.
pub struct DeclKind;

impl DeclKind {
    pub const NONE: u8 = 0;
    pub const VAR: u8 = 1 << 0;
    pub const TYPE: u8 = 1 << 1;
    pub const NAMESPACE: u8 = 1 << 2;
    pub const VAR_AND_TYPE: u8 = Self::VAR | Self::TYPE;
    pub const VAR_AND_NAMESPACE: u8 = Self::VAR | Self::NAMESPACE;
    pub const ALL: u8 = Self::VAR | Self::TYPE | Self::NAMESPACE;
}

/// A set of names in insertion order (Java `LinkedHashSet<String>`).
#[derive(Clone, Debug, Default)]
pub struct NameSet {
    names: Vec<String>,
    index: HashSet<String>,
}

impl NameSet {
    pub fn insert(&mut self, name: &str) {
        if !self.index.contains(name) {
            self.index.insert(name.to_owned());
            self.names.push(name.to_owned());
        }
    }

    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = &str> {
        self.names.iter().map(String::as_str)
    }
}

/// Names of variables, types and namespaces declared in a scope, indexed like [`SPACES`].
///
/// Port of `com.semmle.js.extractor.DeclaredNames`.
#[derive(Clone, Debug, Default)]
pub struct DeclaredNames([NameSet; 3]);

impl DeclaredNames {
    pub fn is_empty(&self) -> bool {
        self.0.iter().all(NameSet::is_empty)
    }
}

/// The declaration spaces of variables, types and namespaces: the key prefix and relation of their
/// names. Space `i` is bit `1 << i` of a [`DeclKind`].
const SPACES: [(&str, &str); 3] = [
    ("var", "variables"),
    ("local_type_name", "local_type_names"),
    ("local_namespace_name", "local_namespace_names"),
];

const NONE: u8 = DeclKind::NONE;

/// A handle to a scope of a [`ScopeManager`] (Java's `ScopeManager.Scope` objects).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScopeId(u32);

// Port of com.semmle.js.extractor.ScopeManager.Scope
#[derive(Debug)]
struct Scope {
    outer: Option<ScopeId>,
    label: Label,
    /// The variables, types and namespaces declared in this scope, indexed like [`SPACES`].
    names: [HashMap<String, Label>; 3],
}

/// Maintains scoping information during extraction.
///
/// Port of `com.semmle.js.extractor.ScopeManager`. Scopes are never freed while the manager lives:
/// a scope that was left can be re-entered (Java `reenterScope`).
#[derive(Debug)]
pub struct ScopeManager {
    scopes: Vec<Scope>,
    cur: ScopeId,
    toplevel: ScopeId,
    implicit_globals: HashSet<String>,
    implicit_variable_scope: ScopeId,
    file_kind: FileKind,
}

impl ScopeManager {
    /// Creates a manager whose current scope is the global scope, emitting it.
    pub fn new(tw: &mut TrapWriter, file_kind: FileKind) -> Self {
        let label = tw.global_id("global_scope");
        let toplevel = ScopeId(0);
        let mut sm = ScopeManager {
            scopes: Vec::new(),
            cur: toplevel,
            toplevel,
            implicit_globals: HashSet::new(),
            implicit_variable_scope: toplevel,
            file_kind,
        };
        sm.push_scope(tw, None, ScopeKind::Global, label, None);
        sm
    }

    /// Whether the file may contain template tags.
    pub fn is_in_template_file(&self) -> bool {
        self.file_kind == FileKind::Template
    }

    /// Sets the scope in which variables that are referenced without being declared are declared.
    pub fn set_implicit_variable_scope(&mut self, scope: ScopeId) {
        self.implicit_variable_scope = scope;
    }

    /// Resets the implicit variable scope to the global scope.
    pub fn reset_implicit_variable_scope(&mut self) {
        self.implicit_variable_scope = self.toplevel;
    }

    fn push_scope(
        &mut self,
        tw: &mut TrapWriter,
        outer: Option<ScopeId>,
        kind: ScopeKind,
        label: Label,
        node_label: Option<Label>,
    ) -> ScopeId {
        let id = ScopeId(self.scopes.len() as u32);
        self.scopes.push(Scope {
            outer,
            label,
            names: Default::default(),
        });
        self.cur = id;
        tw.add_tuple("scopes", &[label.into(), Value::Int(kind as i64)]);
        if let Some(node_label) = node_label {
            tw.add_tuple("scopenodes", &[node_label.into(), label.into()]);
        }
        if let Some(outer) = outer {
            let outer_label = self.scopes[outer.0 as usize].label;
            tw.add_tuple("scopenesting", &[label.into(), outer_label.into()]);
        }
        id
    }

    /// Enters a new scope with the given label, induced by the node with label `node_label`.
    ///
    /// Port of `ScopeManager#enterScope(ScopeKind, Label, Label)`.
    pub fn enter_scope(
        &mut self,
        tw: &mut TrapWriter,
        kind: ScopeKind,
        label: Label,
        node_label: Option<Label>,
    ) -> ScopeId {
        self.push_scope(tw, Some(self.cur), kind, label, node_label)
    }

    /// Enters the scope induced by a node of type `node_type` whose local label key is `node_key`.
    ///
    /// Port of `ScopeManager#enterScope(Node)`.
    pub fn enter_node_scope(
        &mut self,
        tw: &mut TrapWriter,
        node_type: NodeType,
        node_key: LocalKey,
    ) -> ScopeId {
        let kind = ScopeKind::of(node_type)
            .unwrap_or_else(|| panic!("{} does not induce a scope", node_type.class_name()));
        let label = tw.fresh_label();
        let node_label = tw.local_id(node_key);
        self.enter_scope(tw, kind, label, Some(node_label))
    }

    /// Enters a scope for a `declare global { ... }` block: declarations in it go to the global
    /// scope (it has the global scope's label), but names are still resolved in the enclosing
    /// scopes.
    ///
    /// Port of `ScopeManager#enterGlobalAugmentationScope`.
    pub fn enter_global_augmentation_scope(&mut self) {
        let label = self.scopes[self.toplevel.0 as usize].label;
        let id = ScopeId(self.scopes.len() as u32);
        self.scopes.push(Scope {
            outer: Some(self.cur),
            label,
            names: Default::default(),
        });
        self.cur = id;
    }

    /// Re-enters a scope that was left before. Port of `ScopeManager#reenterScope`.
    pub fn reenter_scope(&mut self, scope: ScopeId) {
        self.cur = scope;
    }

    /// Leaves the innermost scope. Port of `ScopeManager#leaveScope`.
    pub fn leave_scope(&mut self) {
        if let Some(outer) = self.scope(self.cur).outer {
            self.cur = outer;
        }
    }

    /// The current scope.
    pub fn current_scope(&self) -> ScopeId {
        self.cur
    }

    fn scope(&self, id: ScopeId) -> &Scope {
        &self.scopes[id.0 as usize]
    }

    fn scope_mut(&mut self, id: ScopeId) -> &mut Scope {
        &mut self.scopes[id.0 as usize]
    }

    /// Looks a name up in the scope chain (Java `Scope#lookupVariable` and friends).
    fn lookup(&self, name: &str, space: u8) -> Option<Label> {
        let mut scope = Some(self.cur);
        while let Some(id) = scope {
            let s = self.scope(id);
            if let Some(&label) = s.names[space.trailing_zeros() as usize].get(name) {
                return Some(label);
            }
            scope = s.outer;
        }
        None
    }

    /// The label of the variable `name` in the current scope; if it is not declared, it is added
    /// to the implicit variable scope (usually the global scope).
    ///
    /// Port of `ScopeManager#getVarKey`.
    pub fn var_key(&mut self, tw: &mut TrapWriter, name: &str) -> Label {
        if let Some(label) = self.lookup(name, DeclKind::VAR) {
            return label;
        }
        let label = self.add_name(tw, DeclKind::VAR, name, self.implicit_variable_scope);
        if !self.implicit_globals.contains(name) {
            self.implicit_globals.insert(name.to_owned());
        }
        label
    }

    /// The label of the type `name` in the current scope, if it is declared (there are no implicit
    /// global types). Port of `ScopeManager#getTypeKey`.
    pub fn type_key(&self, name: &str) -> Option<Label> {
        self.lookup(name, DeclKind::TYPE)
    }

    /// The label of the namespace `name` in the current scope, if it is declared.
    /// Port of `ScopeManager#getNamespaceKey`.
    pub fn namespace_key(&self, name: &str) -> Option<Label> {
        self.lookup(name, DeclKind::NAMESPACE)
    }

    /// Adds `name` to the declaration space `space` (a single [`DeclKind`]) of `scope`.
    ///
    /// Port of `ScopeManager#addVariable(String, Scope)`, `#addTypeName` and `#addNamespaceName`.
    fn add_name(&mut self, tw: &mut TrapWriter, space: u8, name: &str, scope: ScopeId) -> Label {
        let i = space.trailing_zeros() as usize;
        let (prefix, relation) = SPACES[i];
        let scope_label = self.scope(scope).label;
        let key = tw.global_id_fmt(format_args!("{prefix};{{{name}}};{{{scope_label}}}"));
        self.scope_mut(scope).names[i].insert(name.to_owned(), key);
        tw.add_tuple(relation, &[key.into(), name.into(), scope_label.into()]);
        key
    }

    /// Adds names to the declaration space `space` (a single [`DeclKind`]) of the current scope.
    /// Port of `ScopeManager#addVariables` and `#addTypeNames`.
    pub fn add<'n>(
        &mut self,
        tw: &mut TrapWriter,
        space: u8,
        names: impl IntoIterator<Item = &'n str>,
    ) {
        for name in names {
            self.add_name(tw, space, name, self.cur);
        }
    }

    /// Adds declared variables, types and namespaces to the current scope.
    /// Port of `ScopeManager#addNames`.
    pub fn add_names(&mut self, tw: &mut TrapWriter, names: &DeclaredNames) {
        for (i, names) in names.0.iter().enumerate() {
            self.add(tw, 1 << i, names.iter());
        }
    }

    /// Whether the current scope declares the variable `name`.
    /// Port of `ScopeManager#declaredInCurrentScope`.
    pub fn declared_in_current_scope(&self, name: &str) -> bool {
        self.scope(self.cur).names[0].contains_key(name)
    }

    /// Whether a declaration of `name` is in scope, not counting implicit globals.
    /// Port of `ScopeManager#isStrictlyInScope`.
    pub fn is_strictly_in_scope(&self, name: &str) -> bool {
        let mut scope = Some(self.cur);
        while let Some(id) = scope {
            let s = self.scope(id);
            if s.names[0].contains_key(name)
                && !(id == self.toplevel && self.implicit_globals.contains(name))
            {
                return true;
            }
            scope = s.outer;
        }
        false
    }

    /// Collects the variables, types and namespaces declared in the given subtrees (`None`
    /// entries are skipped).
    ///
    /// `is_strict` tells whether the code is strict-mode code, which decides how function
    /// declarations are scoped. With `blockscope`, only block-scoped declarations are collected,
    /// and the traversal stops at block scopes; otherwise only hoisted declarations are collected,
    /// and the traversal stops at nested functions. A non-zero `decl_kind` makes the roots
    /// themselves declarations of that kind.
    ///
    /// Port of `ScopeManager#collectDeclaredNames`. The traversal uses an explicit stack, so deep
    /// nesting cannot overflow the native stack.
    // One match arm per method of Java's visitor.
    #[allow(clippy::too_many_lines)]
    pub fn collect_declared_names(
        ast: &Ast,
        roots: impl IntoIterator<Item = Option<NodeId>>,
        is_strict: bool,
        blockscope: bool,
        decl_kind: u8,
    ) -> DeclaredNames {
        // Children are pushed in reverse, so they are visited in order.
        fn push(
            stack: &mut Vec<(NodeId, u8)>,
            children: impl IntoIterator<Item = (Option<NodeId>, u8)>,
        ) {
            let mark = stack.len();
            stack.extend(children.into_iter().filter_map(|(c, k)| c.map(|c| (c, k))));
            stack[mark..].reverse();
        }
        fn list(nodes: &[NodeId]) -> impl Iterator<Item = (Option<NodeId>, u8)> + '_ {
            nodes.iter().map(|&n| (Some(n), NONE))
        }
        let mut names = DeclaredNames::default();
        let roots: Vec<_> = roots.into_iter().flatten().collect();
        let mut stack: Vec<(NodeId, u8)> =
            roots.into_iter().rev().map(|r| (r, decl_kind)).collect();
        while let Some((id, kind)) = stack.pop() {
            let s = &mut stack;
            match ast.kind(id) {
                NodeKind::Identifier(Identifier { name }) => {
                    let name = ast.js_str(*name);
                    let name = name.to_string_lossy();
                    for (i, set) in names.0.iter_mut().enumerate() {
                        if kind & (1 << i) != 0 {
                            set.insert(&name);
                        }
                    }
                }
                // Strict-mode functions are block-scoped, non-strict-mode ones are not.
                NodeKind::FunctionDeclaration(f) if blockscope == is_strict => {
                    push(s, [(f.function.id, DeclKind::VAR)]);
                }
                NodeKind::ClassDeclaration(c) if blockscope => {
                    push(s, [(c.class.id, DeclKind::VAR_AND_TYPE)]);
                }
                NodeKind::VariableDeclarator(d) => push(s, [(d.id, DeclKind::VAR)]),
                NodeKind::InterfaceDeclaration(i) if blockscope => {
                    push(s, [(i.name, DeclKind::TYPE)]);
                }
                NodeKind::BlockStatement(b) if !blockscope => push(s, list(&b.body)),
                NodeKind::SwitchStatement(w) if !blockscope => push(s, list(&w.cases)),
                NodeKind::ForStatement(f) if !blockscope => {
                    push(s, [(f.init, NONE), (f.body, NONE)]);
                }
                NodeKind::ForInStatement(_) | NodeKind::ForOfStatement(_) if !blockscope => {
                    let f = ast
                        .get::<codeql_js_ast::EnhancedForStatement>(id)
                        .expect("for-in/of statement");
                    push(s, [(f.left, NONE), (f.body, NONE)]);
                }
                // In block scoping mode, only process `let` and friends; otherwise only `var`.
                NodeKind::VariableDeclaration(d) if blockscope == d.is_block_scoped(ast) => {
                    push(s, list(&d.declarations));
                }
                NodeKind::LetExpression(l) if blockscope => push(s, list(&l.head)),
                NodeKind::LetStatement(l) if blockscope => push(s, list(&l.head)),
                // Properties only declare something if they are part of an object pattern.
                NodeKind::Property(p) if kind & DeclKind::VAR != 0 => {
                    push(s, [(p.value, DeclKind::VAR)]);
                }
                NodeKind::ClassBody(b) if !blockscope => push(s, list(&b.body)),
                NodeKind::NamespaceDeclaration(n) if !blockscope => {
                    let k = if n.is_instantiated {
                        DeclKind::VAR_AND_NAMESPACE
                    } else {
                        DeclKind::NAMESPACE
                    };
                    push(s, [(n.name, k)]);
                }
                NodeKind::ArrayPattern(p) => {
                    let elements = p.elements.iter().map(|&e| (e, kind));
                    push(s, elements.chain([(p.rest_pattern, kind)]));
                }
                NodeKind::ObjectPattern(p) => {
                    let properties = p.properties.iter().map(|&e| (Some(e), kind));
                    push(s, properties.chain([(p.rest_pattern, kind)]));
                }
                NodeKind::IfStatement(i) => push(s, [(i.consequent, NONE), (i.alternate, NONE)]),
                NodeKind::LabeledStatement(l) => push(s, [(l.body, NONE)]),
                NodeKind::WithStatement(w) => push(s, [(w.body, NONE)]),
                NodeKind::WhileStatement(w) => push(s, [(w.body, NONE)]),
                NodeKind::DoWhileStatement(d) => push(s, [(d.body, NONE)]),
                NodeKind::Program(p) => push(s, list(&p.body)),
                NodeKind::TryStatement(t) => {
                    let children = [(t.block, NONE), (t.handler, NONE)]
                        .into_iter()
                        .chain(list(&t.guarded_handlers))
                        .chain([(t.finalizer, NONE)]);
                    push(s, children);
                }
                NodeKind::CatchClause(c) => push(s, [(c.body, NONE)]),
                NodeKind::SwitchCase(c) => push(s, list(&c.consequent)),
                NodeKind::ExportDefaultDeclaration(e) => push(s, [(e.declaration, NONE)]),
                NodeKind::ExportNamedDeclaration(e) => push(s, [(e.declaration, NONE)]),
                NodeKind::ImportDeclaration(i) => push(s, list(&i.specifiers)),
                NodeKind::ImportSpecifier(i)
                | NodeKind::ImportDefaultSpecifier(i)
                | NodeKind::ImportNamespaceSpecifier(i) => push(s, [(i.local, DeclKind::ALL)]),
                NodeKind::ImportWholeDeclaration(i) => push(s, [(i.lhs, DeclKind::ALL)]),
                // Enums always occupy all three declaration spaces. Referencing the enum name is an
                // error in some contexts (such as a const enum used as a namespace), but the scope
                // analysis need not model that.
                NodeKind::EnumDeclaration(e) if blockscope => push(s, [(e.id, DeclKind::ALL)]),
                NodeKind::TypeAliasDeclaration(t) if blockscope => {
                    push(s, [(t.name, DeclKind::TYPE)]);
                }
                _ => {}
            }
        }
        names
    }

    /// Collects the names declared by `infer R` types in a type, without descending into the
    /// condition of nested conditional types (they bind there).
    ///
    /// Port of `ScopeManager#collectDeclaredInferTypes`, with an explicit stack.
    pub fn collect_declared_infer_types(ast: &Ast, expr: NodeId) -> NameSet {
        fn push(stack: &mut Vec<NodeId>, children: impl IntoIterator<Item = Option<NodeId>>) {
            let mark = stack.len();
            stack.extend(children.into_iter().flatten());
            stack[mark..].reverse();
        }
        let mut result = NameSet::default();
        let mut stack = vec![expr];
        while let Some(id) = stack.pop() {
            let s = &mut stack;
            match ast.kind(id) {
                NodeKind::InferTypeExpr(t) => {
                    let name = t
                        .type_parameter
                        .and_then(|tp| ast.get::<codeql_js_ast::TypeParameter>(tp))
                        .and_then(|tp| tp.id)
                        .and_then(|i| ast.get::<Identifier>(i));
                    if let Some(name) = name {
                        result.insert(&ast.js_str(name.name).to_string_lossy());
                    }
                }
                NodeKind::ConditionalTypeExpr(t) => push(s, [t.true_type, t.false_type]),
                NodeKind::ArrayTypeExpr(t) => push(s, [t.element_type]),
                NodeKind::FunctionTypeExpr(t) => push(s, [t.function]),
                NodeKind::FunctionExpression(f) => {
                    let f = &f.function;
                    // `infer` types cannot occur in type parameter bounds.
                    let types = [f.return_type]
                        .into_iter()
                        .chain(f.parameter_types.iter().copied());
                    push(s, types);
                }
                NodeKind::GenericTypeExpr(t) => push(s, t.type_arguments.iter().copied().map(Some)),
                NodeKind::IndexedAccessTypeExpr(t) => push(s, [t.object_type, t.index_type]),
                // Java visits the members, but no member kind contributes.
                NodeKind::InterfaceTypeExpr(_) => {}
                NodeKind::IntersectionTypeExpr(t) => {
                    push(s, t.element_types.iter().copied().map(Some));
                }
                NodeKind::PredicateTypeExpr(t) => {
                    let Some(ty) = t.type_ else {
                        // `asserts x` has no type; Java dereferences it anyway.
                        panic!(
                            "java.lang.NullPointerException: Cannot invoke \
                             \"com.semmle.ts.ast.ITypeExpression.accept(com.semmle.js.ast.Visitor, Object)\" \
                             because the return value of \"com.semmle.ts.ast.PredicateTypeExpr.getTypeExpr()\" is null"
                        );
                    };
                    s.push(ty);
                }
                NodeKind::ParenthesizedTypeExpr(t) => push(s, [t.element_type]),
                NodeKind::TupleTypeExpr(t) => push(s, t.element_types.iter().copied().map(Some)),
                NodeKind::UnionTypeExpr(t) => push(s, t.element_types.iter().copied().map(Some)),
                _ => {}
            }
        }
        result
    }
}
