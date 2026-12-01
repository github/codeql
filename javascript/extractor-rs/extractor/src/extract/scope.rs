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
    /// A `.d.ts` file, containing TypeScript ambient declarations.
    TypeScriptDeclaration,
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

/// Names of variables, types and namespaces declared in a scope.
///
/// Port of `com.semmle.js.extractor.DeclaredNames`.
#[derive(Clone, Debug, Default)]
pub struct DeclaredNames {
    pub variables: NameSet,
    pub types: NameSet,
    pub namespaces: NameSet,
}

impl DeclaredNames {
    pub fn is_empty(&self) -> bool {
        self.variables.is_empty() && self.types.is_empty() && self.namespaces.is_empty()
    }
}

const NONE: u8 = DeclKind::NONE;

/// A handle to a scope of a [`ScopeManager`] (Java's `ScopeManager.Scope` objects).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScopeId(u32);

// Port of com.semmle.js.extractor.ScopeManager.Scope
#[derive(Debug)]
struct Scope {
    outer: Option<ScopeId>,
    label: Label,
    variables: HashMap<String, Label>,
    types: HashMap<String, Label>,
    namespaces: HashMap<String, Label>,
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
    /// Whether the ECMAScript version is 2015 or later, so that `const` is block-scoped.
    ecma2015: bool,
    implicit_globals: HashSet<String>,
    implicit_variable_scope: ScopeId,
    file_kind: FileKind,
}

impl ScopeManager {
    /// Creates a manager whose current scope is the global scope, emitting it.
    ///
    /// `ecma_version` is the `ExtractorConfig.ECMAVersion` year or edition (3, 5, 2015, ...).
    pub fn new(tw: &mut TrapWriter, ecma_version: u32, file_kind: FileKind) -> Self {
        let label = tw.global_id("global_scope");
        let toplevel = ScopeId(0);
        let mut sm = ScopeManager {
            scopes: Vec::new(),
            cur: toplevel,
            toplevel,
            ecma2015: ecma_version >= 2015,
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

    pub fn is_in_typescript_declaration_file(&self) -> bool {
        self.file_kind == FileKind::TypeScriptDeclaration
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
            variables: HashMap::new(),
            types: HashMap::new(),
            namespaces: HashMap::new(),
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
            variables: HashMap::new(),
            types: HashMap::new(),
            namespaces: HashMap::new(),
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

    pub fn toplevel_scope(&self) -> ScopeId {
        self.toplevel
    }

    fn scope(&self, id: ScopeId) -> &Scope {
        &self.scopes[id.0 as usize]
    }

    fn scope_mut(&mut self, id: ScopeId) -> &mut Scope {
        &mut self.scopes[id.0 as usize]
    }

    /// Looks a name up in the scope chain (Java `Scope#lookupVariable` and friends).
    fn lookup(&self, name: &str, space: fn(&Scope) -> &HashMap<String, Label>) -> Option<Label> {
        let mut scope = Some(self.cur);
        while let Some(id) = scope {
            let s = self.scope(id);
            if let Some(&label) = space(s).get(name) {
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
        if let Some(label) = self.lookup(name, |s| &s.variables) {
            return label;
        }
        let label = self.add_variable(tw, name, self.implicit_variable_scope);
        if !self.implicit_globals.contains(name) {
            self.implicit_globals.insert(name.to_owned());
        }
        label
    }

    /// The label of the type `name` in the current scope, if it is declared (there are no implicit
    /// global types). Port of `ScopeManager#getTypeKey`.
    pub fn type_key(&self, name: &str) -> Option<Label> {
        self.lookup(name, |s| &s.types)
    }

    /// The label of the namespace `name` in the current scope, if it is declared.
    /// Port of `ScopeManager#getNamespaceKey`.
    pub fn namespace_key(&self, name: &str) -> Option<Label> {
        self.lookup(name, |s| &s.namespaces)
    }

    // Port of ScopeManager#addVariable(String, Scope)
    fn add_variable(&mut self, tw: &mut TrapWriter, name: &str, scope: ScopeId) -> Label {
        let scope_label = self.scope(scope).label;
        let key = tw.global_id_fmt(format_args!("var;{{{name}}};{{{scope_label}}}"));
        self.scope_mut(scope).variables.insert(name.to_owned(), key);
        tw.add_tuple("variables", &[key.into(), name.into(), scope_label.into()]);
        key
    }

    /// Adds variables to the current scope. Port of `ScopeManager#addVariables`.
    pub fn add_variables<'n>(
        &mut self,
        tw: &mut TrapWriter,
        names: impl IntoIterator<Item = &'n str>,
    ) {
        for name in names {
            self.add_variable(tw, name, self.cur);
        }
    }

    /// Adds a type name to the current scope. Port of `ScopeManager#addTypeName`.
    pub fn add_type_name(&mut self, tw: &mut TrapWriter, name: &str) -> Label {
        let scope_label = self.scope(self.cur).label;
        let key = tw.global_id_fmt(format_args!("local_type_name;{{{name}}};{{{scope_label}}}"));
        self.scope_mut(self.cur).types.insert(name.to_owned(), key);
        tw.add_tuple(
            "local_type_names",
            &[key.into(), name.into(), scope_label.into()],
        );
        key
    }

    /// Adds type names to the current scope. Port of `ScopeManager#addTypeNames`.
    pub fn add_type_names<'n>(
        &mut self,
        tw: &mut TrapWriter,
        names: impl IntoIterator<Item = &'n str>,
    ) {
        for name in names {
            self.add_type_name(tw, name);
        }
    }

    // Port of ScopeManager#addNamespaceName
    fn add_namespace_name(&mut self, tw: &mut TrapWriter, name: &str) -> Label {
        let scope_label = self.scope(self.cur).label;
        let key = tw.global_id_fmt(format_args!(
            "local_namespace_name;{{{name}}};{{{scope_label}}}"
        ));
        self.scope_mut(self.cur)
            .namespaces
            .insert(name.to_owned(), key);
        tw.add_tuple(
            "local_namespace_names",
            &[key.into(), name.into(), scope_label.into()],
        );
        key
    }

    /// Adds declared variables, types and namespaces to the current scope.
    /// Port of `ScopeManager#addNames`.
    pub fn add_names(&mut self, tw: &mut TrapWriter, names: &DeclaredNames) {
        self.add_variables(tw, names.variables.iter());
        self.add_type_names(tw, names.types.iter());
        for name in names.namespaces.iter() {
            self.add_namespace_name(tw, name);
        }
    }

    /// Whether the current scope declares the variable `name`.
    /// Port of `ScopeManager#declaredInCurrentScope`.
    pub fn declared_in_current_scope(&self, name: &str) -> bool {
        self.scope(self.cur).variables.contains_key(name)
    }

    /// Whether a declaration of `name` is in scope, not counting implicit globals.
    /// Port of `ScopeManager#isStrictlyInScope`.
    pub fn is_strictly_in_scope(&self, name: &str) -> bool {
        let mut scope = Some(self.cur);
        while let Some(id) = scope {
            let s = self.scope(id);
            if s.variables.contains_key(name)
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
        &self,
        ast: &Ast,
        roots: impl IntoIterator<Item = Option<NodeId>>,
        is_strict: bool,
        blockscope: bool,
        decl_kind: u8,
    ) -> DeclaredNames {
        let mut names = DeclaredNames::default();
        let roots: Vec<_> = roots.into_iter().flatten().collect();
        let mut stack: Vec<(NodeId, u8)> =
            roots.into_iter().rev().map(|r| (r, decl_kind)).collect();
        // Children are pushed in reverse, so they are visited in order.
        let push = |stack: &mut Vec<(NodeId, u8)>,
                    children: &mut dyn Iterator<Item = (Option<NodeId>, u8)>| {
            let mark = stack.len();
            stack.extend(children.filter_map(|(c, k)| c.map(|c| (c, k))));
            stack[mark..].reverse();
        };
        while let Some((id, kind)) = stack.pop() {
            match ast.kind(id) {
                NodeKind::Identifier(Identifier { name }) => {
                    let name = ast.js_str(*name);
                    let name = name.to_string_lossy();
                    if kind & DeclKind::VAR != 0 {
                        names.variables.insert(&name);
                    }
                    if kind & DeclKind::TYPE != 0 {
                        names.types.insert(&name);
                    }
                    if kind & DeclKind::NAMESPACE != 0 {
                        names.namespaces.insert(&name);
                    }
                }
                NodeKind::FunctionDeclaration(f) => {
                    // Strict-mode functions are block-scoped, non-strict-mode ones are not.
                    if blockscope == is_strict {
                        push(
                            &mut stack,
                            &mut [(f.function.id, DeclKind::VAR)].into_iter(),
                        );
                    }
                }
                NodeKind::ClassDeclaration(c) => {
                    if blockscope {
                        push(
                            &mut stack,
                            &mut [(c.class.id, DeclKind::VAR_AND_TYPE)].into_iter(),
                        );
                    }
                }
                NodeKind::VariableDeclarator(d) => {
                    push(&mut stack, &mut [(d.id, DeclKind::VAR)].into_iter());
                }
                NodeKind::InterfaceDeclaration(i) => {
                    if blockscope {
                        push(&mut stack, &mut [(i.name, DeclKind::TYPE)].into_iter());
                    }
                }
                NodeKind::BlockStatement(b) => {
                    if !blockscope {
                        push(&mut stack, &mut b.body.iter().map(|&s| (Some(s), NONE)));
                    }
                }
                NodeKind::SwitchStatement(s) => {
                    if !blockscope {
                        push(&mut stack, &mut s.cases.iter().map(|&c| (Some(c), NONE)));
                    }
                }
                NodeKind::ForStatement(f) => {
                    if !blockscope {
                        push(
                            &mut stack,
                            &mut [(f.init, NONE), (f.body, NONE)].into_iter(),
                        );
                    }
                }
                NodeKind::ForInStatement(_) | NodeKind::ForOfStatement(_) => {
                    if !blockscope {
                        let f = ast
                            .get::<codeql_js_ast::EnhancedForStatement>(id)
                            .expect("for-in/of statement");
                        push(
                            &mut stack,
                            &mut [(f.left, NONE), (f.body, NONE)].into_iter(),
                        );
                    }
                }
                NodeKind::VariableDeclaration(d) => {
                    // In block scoping mode, only process `let` and friends; otherwise only `var`.
                    if blockscope == d.is_block_scoped(ast, self.ecma2015) {
                        push(
                            &mut stack,
                            &mut d.declarations.iter().map(|&d| (Some(d), NONE)),
                        );
                    }
                }
                NodeKind::LetExpression(l) => {
                    if blockscope {
                        push(&mut stack, &mut l.head.iter().map(|&d| (Some(d), NONE)));
                    }
                }
                NodeKind::LetStatement(l) => {
                    if blockscope {
                        push(&mut stack, &mut l.head.iter().map(|&d| (Some(d), NONE)));
                    }
                }
                NodeKind::Property(p) => {
                    // Properties only declare something if they are part of an object pattern.
                    if kind & DeclKind::VAR != 0 {
                        push(&mut stack, &mut [(p.value, DeclKind::VAR)].into_iter());
                    }
                }
                NodeKind::ClassBody(b) => {
                    if !blockscope {
                        push(&mut stack, &mut b.body.iter().map(|&m| (Some(m), NONE)));
                    }
                }
                NodeKind::NamespaceDeclaration(n) => {
                    if !blockscope {
                        let k = if n.is_instantiated {
                            DeclKind::VAR_AND_NAMESPACE
                        } else {
                            DeclKind::NAMESPACE
                        };
                        push(&mut stack, &mut [(n.name, k)].into_iter());
                    }
                }
                NodeKind::ArrayPattern(p) => {
                    let elements = p.elements.iter().map(|&e| (e, kind));
                    push(&mut stack, &mut elements.chain([(p.rest_pattern, kind)]));
                }
                NodeKind::ObjectPattern(p) => {
                    let properties = p.properties.iter().map(|&e| (Some(e), kind));
                    push(&mut stack, &mut properties.chain([(p.rest_pattern, kind)]));
                }
                NodeKind::IfStatement(s) => {
                    push(
                        &mut stack,
                        &mut [(s.consequent, NONE), (s.alternate, NONE)].into_iter(),
                    );
                }
                NodeKind::LabeledStatement(s) => {
                    push(&mut stack, &mut [(s.body, NONE)].into_iter());
                }
                NodeKind::WithStatement(s) => {
                    push(&mut stack, &mut [(s.body, NONE)].into_iter());
                }
                NodeKind::WhileStatement(s) => {
                    push(&mut stack, &mut [(s.body, NONE)].into_iter());
                }
                NodeKind::DoWhileStatement(s) => {
                    push(&mut stack, &mut [(s.body, NONE)].into_iter());
                }
                NodeKind::Program(p) => {
                    push(&mut stack, &mut p.body.iter().map(|&s| (Some(s), NONE)));
                }
                NodeKind::TryStatement(t) => {
                    let children = [(t.block, NONE), (t.handler, NONE)]
                        .into_iter()
                        .chain(t.guarded_handlers.iter().map(|&h| (Some(h), NONE)))
                        .chain([(t.finalizer, NONE)]);
                    push(&mut stack, &mut children.into_iter());
                }
                NodeKind::CatchClause(c) => {
                    push(&mut stack, &mut [(c.body, NONE)].into_iter());
                }
                NodeKind::SwitchCase(c) => {
                    push(
                        &mut stack,
                        &mut c.consequent.iter().map(|&s| (Some(s), NONE)),
                    );
                }
                NodeKind::ExportDefaultDeclaration(e) => {
                    push(&mut stack, &mut [(e.declaration, NONE)].into_iter());
                }
                NodeKind::ExportNamedDeclaration(e) => {
                    push(&mut stack, &mut [(e.declaration, NONE)].into_iter());
                }
                NodeKind::ImportDeclaration(i) => {
                    push(
                        &mut stack,
                        &mut i.specifiers.iter().map(|&s| (Some(s), NONE)),
                    );
                }
                NodeKind::ImportSpecifier(s)
                | NodeKind::ImportDefaultSpecifier(s)
                | NodeKind::ImportNamespaceSpecifier(s) => {
                    push(&mut stack, &mut [(s.local, DeclKind::ALL)].into_iter());
                }
                NodeKind::ImportWholeDeclaration(i) => {
                    push(&mut stack, &mut [(i.lhs, DeclKind::ALL)].into_iter());
                }
                NodeKind::EnumDeclaration(e) => {
                    // Enums occupy all three declaration spaces.
                    if blockscope {
                        push(&mut stack, &mut [(e.id, DeclKind::ALL)].into_iter());
                    }
                }
                NodeKind::TypeAliasDeclaration(t) if blockscope => {
                    push(&mut stack, &mut [(t.name, DeclKind::TYPE)].into_iter());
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
    pub fn collect_declared_infer_types(&self, ast: &Ast, expr: NodeId) -> NameSet {
        let mut result = NameSet::default();
        let mut stack = vec![expr];
        let push = |stack: &mut Vec<NodeId>, children: &mut dyn Iterator<Item = Option<NodeId>>| {
            let mark = stack.len();
            stack.extend(children.flatten());
            stack[mark..].reverse();
        };
        while let Some(id) = stack.pop() {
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
                NodeKind::ConditionalTypeExpr(t) => {
                    push(&mut stack, &mut [t.true_type, t.false_type].into_iter());
                }
                NodeKind::ArrayTypeExpr(t) => push(&mut stack, &mut [t.element_type].into_iter()),
                NodeKind::FunctionTypeExpr(t) => push(&mut stack, &mut [t.function].into_iter()),
                NodeKind::FunctionExpression(f) => {
                    let f = &f.function;
                    // `infer` types cannot occur in type parameter bounds.
                    let types = [f.return_type]
                        .into_iter()
                        .chain(f.parameter_types.iter().copied());
                    push(&mut stack, &mut types.into_iter());
                }
                NodeKind::GenericTypeExpr(t) => {
                    push(&mut stack, &mut t.type_arguments.iter().map(|&a| Some(a)));
                }
                NodeKind::IndexedAccessTypeExpr(t) => {
                    push(&mut stack, &mut [t.object_type, t.index_type].into_iter());
                }
                // Java visits the members, but no member kind contributes.
                NodeKind::InterfaceTypeExpr(_) => {}
                NodeKind::IntersectionTypeExpr(t) => {
                    push(&mut stack, &mut t.element_types.iter().map(|&a| Some(a)));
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
                    stack.push(ty);
                }
                NodeKind::ParenthesizedTypeExpr(t) => {
                    push(&mut stack, &mut [t.element_type].into_iter());
                }
                NodeKind::TupleTypeExpr(t) => {
                    push(&mut stack, &mut t.element_types.iter().map(|&a| Some(a)));
                }
                NodeKind::UnionTypeExpr(t) => {
                    push(&mut stack, &mut t.element_types.iter().map(|&a| Some(a)));
                }
                _ => {}
            }
        }
        result
    }
}
