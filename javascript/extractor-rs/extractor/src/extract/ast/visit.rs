//! The extraction visitor. Port of `com.semmle.js.extractor.ASTExtractor.V`.

use std::borrow::Cow;

use codeql_js_ast::visitor::{self, Visitor};
#[allow(clippy::wildcard_imports)]
use codeql_js_ast::*;
use codeql_js_java::exception::STACK_OVERFLOW;
use codeql_js_java::string::trim;
use codeql_js_parser::jcorn::SourceType;
use codeql_js_trap::{Label, Value};

use super::context::SyntacticContextManager;
use super::kinds::{self, expr_kind, stmt_kind, type_expr_kind};
use super::{
    AstOutput, IdContext, MAX_DEPTH, NULL_OBJECT_KEY, NodeLabels, Platform, make_template_location,
    node_span, predefined_locals,
};
use crate::extract::scope::{DeclKind, ScopeKind};
use crate::extract::source_map::{
    OffsetTranslation, Position as MapPosition, SourceMap, make_string_literal_offsets,
};
use crate::extract::textual::{TextualExtractor, sanitise_to_string};
use crate::extract::{FileError, regexp};
use crate::markup::html::template::find_template_tags;

/// The context a node is visited in. Port of `ASTExtractor.Context`.
#[derive(Clone, Copy, Debug)]
pub(super) struct Context {
    parent: Label,
    child_index: i32,
    idcontext: IdContext,
    /// Whether the node is an operand of a binary expression.
    binop_operand: bool,
}

impl Context {
    fn new(parent: Label, child_index: i32, idcontext: IdContext) -> Self {
        Context {
            parent,
            child_index,
            idcontext,
            binop_operand: false,
        }
    }

    fn is_inside_type(self) -> bool {
        self.idcontext.is_inside_type()
    }
}

use IdContext::{Label as LabelCtx, TypeBind, VarBind};

pub(super) struct V<'o, 'p, 'a> {
    out: &'o mut AstOutput<'p, 'a>,
    toplevel: Label,
    keys: NodeLabels,
    platform: Platform,
    source_type: SourceType,
    is_strict: bool,
    additional_errors: Vec<ParseError>,
    cx: SyntacticContextManager,
    /// The constructors of the enclosing classes.
    ctors: Vec<Option<NodeId>>,
    depth: u32,
    error: Option<FileError>,
}

/// The name of an identifier node.
fn name_of(ast: &Ast, id: Option<NodeId>) -> Option<Cow<'_, str>> {
    let ident = ast.get::<Identifier>(id?)?;
    Some(match ast.js_str(ident.name) {
        JavaString::Str(s) => s,
        other @ JavaString::Utf16(_) => Cow::Owned(other.to_string_lossy().into_owned()),
    })
}

/// The source text of a node's location.
fn source_of(ast: &Ast, id: NodeId) -> &str {
    match ast.node_loc(id).source {
        Some(t) => ast.text(t),
        None => panic!(
            "java.lang.NullPointerException: no source text for {}",
            ast.node_type(id).class_name()
        ),
    }
}

/// The parser position of a node as a 1-based source map position.
fn map_position(p: Position) -> MapPosition {
    MapPosition::new(p.line, p.column + 1, p.offset)
}

/// Is the first statement a `'use strict'` directive? Port of `ASTExtractor.V#hasUseStrict`.
fn has_use_strict(ast: &Ast, body: &[NodeId]) -> bool {
    let Some(&first) = body.first() else {
        return false;
    };
    let Some(ExpressionStatement {
        expression: Some(e),
    }) = ast.get::<ExpressionStatement>(first)
    else {
        return false;
    };
    let Some(lit) = ast.get::<Literal>(*e) else {
        return false;
    };
    let raw = lit.raw.map(|r| ast.text(r));
    raw == Some("'use strict'") || raw == Some("\"use strict\"")
}

/// The value and the offset translation of a string concatenation `a + b + ...` of string
/// literals, provided the value has at most 1000 UTF-16 units.
///
/// Port of `ASTExtractor.V#getStringConcatResult`, which recurses on both operands of each `+`;
/// this folds them in the same order with an explicit stack. Each left operand's value is extended
/// in place, so a chain is folded in linear time rather than copied at every `+`.
fn string_concat_result(ast: &Ast, root: NodeId) -> Option<(Vec<u16>, OffsetTranslation)> {
    enum Work {
        Fold(NodeId),
        /// Combines the folded operands of a `+`.
        Concat(NodeId, NodeId),
    }
    let mut work = vec![Work::Fold(root)];
    let mut folded: Vec<(Vec<u16>, OffsetTranslation)> = Vec::new();
    while let Some(item) = work.pop() {
        match item {
            Work::Fold(id) => match ast.kind(id) {
                NodeKind::BinaryExpression(b) if ast.text(b.operator) == "+" => {
                    work.push(Work::Concat(b.left, b.right));
                    work.push(Work::Fold(b.right));
                    work.push(Work::Fold(b.left));
                }
                NodeKind::Literal(lit) if lit.is_string_literal() => {
                    let raw = utf16(ast.text(lit.raw?));
                    let value = lit.string_value(ast)?.utf16_units();
                    folded.push((value, make_string_literal_offsets(&raw)));
                }
                _ => return None,
            },
            Work::Concat(left, right) => {
                let (right_value, right_offsets) = folded.pop()?;
                let (mut value, offsets) = folded.pop()?;
                let offset = value.len() as i32;
                value.extend(right_value);
                if value.len() > 1000 {
                    return None;
                }
                let delta = ast.node_loc(right).start.offset - ast.node_loc(left).start.offset;
                folded.push((value, offsets.append(&right_offsets, offset, delta)));
            }
        }
    }
    folded.pop()
}

/// The UTF-16 code units of a string.
fn utf16(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

/// Port of `ASTExtractor.V#getMethodKind`.
fn method_kind(kind: MethodKind) -> i32 {
    match kind {
        MethodKind::Method | MethodKind::Constructor => 0,
        MethodKind::Get => 1,
        MethodKind::Set => 2,
        MethodKind::FunctionCallSignature => 4,
        MethodKind::ConstructorCallSignature => 5,
        MethodKind::IndexSignature => 6,
    }
}

/// Is a JSX element name an HTML tag name (it starts with a lower-case letter or contains a dash)?
///
/// Port of `ASTExtractor.V#isTagName`.
fn is_tag_name(ast: &Ast, name: Option<NodeId>) -> bool {
    let Some(name) = name else { return false };
    let NodeKind::JSXIdentifier(ident) = ast.kind(name) else {
        return false;
    };
    let name = ast.js_str(ident.name).to_string_lossy().into_owned();
    // Java tests the first UTF-16 unit, so supplementary characters are not lower-case.
    let first_lower = name
        .chars()
        .next()
        .is_some_and(|c| c.len_utf16() == 1 && c.is_lowercase());
    first_lower || name.contains('-')
}

impl<'o, 'p, 'a> V<'o, 'p, 'a> {
    pub(super) fn new(
        out: &'o mut AstOutput<'p, 'a>,
        toplevel: Label,
        keys: NodeLabels,
        platform: Platform,
        source_type: SourceType,
    ) -> Self {
        let depth = out.depth;
        V {
            out,
            toplevel,
            keys,
            platform,
            source_type,
            is_strict: source_type.is_strict_mode(),
            additional_errors: Vec::new(),
            cx: SyntacticContextManager::default(),
            ctors: Vec::new(),
            depth,
            error: None,
        }
    }

    pub(super) fn extract_root(&mut self, ast: &Ast, root: NodeId) {
        // Java passes no context to the root, which is a `Program`.
        let c = Context::new(self.toplevel, 0, VarBind);
        visitor::accept(self, ast, root, c);
    }

    pub(super) fn finish(self) -> Result<Vec<ParseError>, FileError> {
        match self.error {
            Some(e) => Err(e),
            None => Ok(self.additional_errors),
        }
    }

    fn label(&mut self, id: NodeId) -> Label {
        self.keys.label(self.out.tx.tw, id)
    }

    fn tuple(&mut self, table: &str, values: &[Value<'_>]) {
        self.out.tx.tw.add_tuple(table, values);
    }

    fn emit_location(&mut self, ast: &Ast, id: NodeId, label: Label) {
        let (start, end) = node_span(ast, id);
        self.out
            .tx
            .lm
            .emit_node_location(self.out.tx.tw, label, start, end);
    }

    fn fail(&mut self, e: FileError) {
        self.error.get_or_insert(e);
    }

    /// Visits a child, if any. Port of `ASTExtractor.V#visit(INode, Label, int, IdContext, boolean)`.
    fn child_with(
        &mut self,
        ast: &Ast,
        child: Option<NodeId>,
        parent: Label,
        child_index: i32,
        idcontext: IdContext,
        binop_operand: bool,
    ) -> Option<Label> {
        let child = child?;
        if self.error.is_some() {
            return None;
        }
        if self.depth >= MAX_DEPTH {
            self.fail(FileError::Exception(STACK_OVERFLOW.to_owned()));
            return None;
        }
        self.depth += 1;
        let c = Context {
            parent,
            child_index,
            idcontext,
            binop_operand,
        };
        let res = visitor::accept(self, ast, child, c);
        self.depth -= 1;
        res
    }

    fn child(
        &mut self,
        ast: &Ast,
        child: Option<NodeId>,
        parent: Label,
        idx: i32,
    ) -> Option<Label> {
        self.child_with(ast, child, parent, idx, VarBind, false)
    }

    fn child_ctx(
        &mut self,
        ast: &Ast,
        child: Option<NodeId>,
        parent: Label,
        idx: i32,
        idcontext: IdContext,
    ) -> Option<Label> {
        self.child_with(ast, child, parent, idx, idcontext, false)
    }

    /// Port of `ASTExtractor.V#visitAll(List, Label, IdContext, int, int)`.
    fn all<I>(
        &mut self,
        ast: &Ast,
        children: I,
        parent: Label,
        idcontext: IdContext,
        index: i32,
        step: i32,
    ) where
        I: IntoIterator,
        I::Item: Into<Option<NodeId>>,
    {
        let mut index = index;
        for child in children {
            self.child_ctx(ast, child.into(), parent, index, idcontext);
            index += step;
        }
    }

    /// Port of `ASTExtractor.V#visit(SourceElement, int, String, Context)`.
    fn emit_expr(&mut self, ast: &Ast, id: NodeId, kind: i32, tostring: &str, c: Context) -> Label {
        let lbl = self.label(id);
        let table = if c.is_inside_type() {
            "typeexprs"
        } else {
            "exprs"
        };
        self.tuple(
            table,
            &[
                lbl.into(),
                Value::Int(kind.into()),
                c.parent.into(),
                Value::Int(c.child_index.into()),
                tostring.into(),
            ],
        );
        self.emit_location(ast, id, lbl);
        if let Some(stmt) = self.cx.current_statement() {
            let stmt = self.label(stmt);
            self.tuple("enclosing_stmt", &[lbl.into(), stmt.into()]);
        }
        let container = self.cx.current_container();
        self.tuple("expr_containers", &[lbl.into(), container.into()]);
        lbl
    }

    fn emit_expr_kind(&mut self, ast: &Ast, id: NodeId, kind: i32, c: Context) -> Label {
        let tostring = sanitise_to_string(source_of(ast, id));
        self.emit_expr(ast, id, kind, &tostring, c)
    }

    /// Emits a `properties` tuple. Shared by `visit(Property)`, `visit(MemberDefinition)`,
    /// `visit(EnumMember)`, `visit(JSXAttribute)` and `visit(JSXSpreadAttribute)`.
    fn emit_property(&mut self, ast: &Ast, id: NodeId, key: Label, kind: i32, c: Context) {
        let tostring = sanitise_to_string(source_of(ast, id));
        self.tuple(
            "properties",
            &[
                key.into(),
                c.parent.into(),
                Value::Int(c.child_index.into()),
                Value::Int(kind.into()),
                (&*tostring).into(),
            ],
        );
        self.emit_location(ast, id, key);
    }

    fn flag_tuples(&mut self, key: Label, flags: i32) {
        for i in 0..DeclarationFlags::NUMBER_OF_FLAGS {
            if DeclarationFlags::has_nth_flag(flags, i) {
                self.tuple(DeclarationFlags::RELATION_NAMES[i], &[key.into()]);
            }
        }
    }

    // Port of ASTExtractor.V#addVariableBinding
    fn add_variable_binding(&mut self, relation: &str, key: Label, name: &str) {
        let var = self.out.scopes.var_key(self.out.tx.tw, name);
        self.tuple(relation, &[key.into(), var.into()]);
    }

    // Port of ASTExtractor.V#addTypeBinding
    fn add_type_binding(&mut self, relation: &str, key: Label, name: &str) -> bool {
        match self.out.scopes.type_key(name) {
            Some(t) => {
                self.tuple(relation, &[key.into(), t.into()]);
                true
            }
            None => false,
        }
    }

    // Port of ASTExtractor.V#addNamespaceBinding
    fn add_namespace_binding(&mut self, relation: &str, key: Label, name: &str) -> bool {
        match self.out.scopes.namespace_key(name) {
            Some(t) => {
                self.tuple(relation, &[key.into(), t.into()]);
                true
            }
            None => false,
        }
    }

    fn enter_scope(&mut self, ast: &Ast, id: NodeId) {
        self.out
            .scopes
            .enter_node_scope(self.out.tx.tw, ast.node_type(id), self.keys.key(id));
    }

    fn collect(
        &self,
        ast: &Ast,
        roots: impl IntoIterator<Item = Option<NodeId>>,
        is_strict: bool,
        blockscope: bool,
        decl_kind: u8,
    ) -> crate::extract::scope::DeclaredNames {
        self.out
            .scopes
            .collect_declared_names(ast, roots, is_strict, blockscope, decl_kind)
    }

    fn add_names(&mut self, names: &crate::extract::scope::DeclaredNames) {
        self.out.scopes.add_names(self.out.tx.tw, names);
    }

    fn add_variable(&mut self, name: &str) {
        self.out.scopes.add_variables(self.out.tx.tw, [name]);
    }

    fn add_type_name(&mut self, name: &str) {
        self.out.scopes.add_type_name(self.out.tx.tw, name);
    }

    /// Adds the names of type parameters to the current scope.
    fn add_type_parameter_names(&mut self, ast: &Ast, type_parameters: &[NodeId]) {
        for &tp in type_parameters {
            let id = ast.get::<TypeParameter>(tp).and_then(|tp| tp.id);
            if let Some(name) = name_of(ast, id) {
                self.add_type_name(&name);
            }
        }
    }

    /// Extracts the regular expression `pattern`, failing the file if it is nested too deeply.
    fn extract_regexp(
        &mut self,
        pattern: &[u16],
        source_map: &SourceMap,
        parent: Label,
        speculative: bool,
        flags: &str,
    ) {
        let res = regexp::extract(
            self.out.tx.tw,
            self.out.tx.lm,
            pattern,
            source_map,
            parent,
            speculative,
            flags,
        );
        if let Err(e) = res {
            self.fail(e.into());
        }
    }
}

// Helpers of the visit methods that take several children.
impl V<'_, '_, '_> {
    // Port of ASTExtractor.V#visit(Program, Context)
    fn program(&mut self, ast: &Ast, nd: &Program) -> Option<Label> {
        let toplevel = self.toplevel;
        self.cx.enter_container(toplevel);
        let prev_is_strict = self.is_strict;
        self.is_strict = self.is_strict || has_use_strict(ast, &nd.body);

        // Platform-specific globals.
        self.out.scopes.add_variables(
            self.out.tx.tw,
            self.platform.predefined_globals().iter().copied(),
        );

        // The local scope, if there is one.
        if self.source_type.has_local_scope() {
            let lm = &*self.out.tx.lm;
            let (file, line, column) = (lm.file_label(), lm.start_line(), lm.start_column());
            let module_scope_key = self
                .out
                .tx
                .tw
                .global_id_fmt(format_args!("module;{{{file}}},{line},{column}"));
            let module_scope = self.out.scopes.enter_scope(
                self.out.tx.tw,
                ScopeKind::Module,
                module_scope_key,
                Some(toplevel),
            );
            if self.source_type.has_no_global_scope() {
                self.out.scopes.set_implicit_variable_scope(module_scope);
            }
            let file_name = self
                .out
                .tx
                .lm
                .source_file()
                .file_name()
                .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
            // Only the `.mjs` extension matters (Java `FileUtil.extension`, compared
            // case-sensitively).
            #[allow(clippy::case_sensitive_file_extension_comparisons)]
            let extension = if file_name.ends_with(".mjs") {
                ".mjs"
            } else {
                ""
            };
            let locals = predefined_locals(self.source_type, self.platform, extension);
            self.out
                .scopes
                .add_variables(self.out.tx.tw, locals.iter().copied());
            self.tuple("is_module", &[toplevel.into()]);
        }

        match self.source_type {
            SourceType::ClosureModule => self.tuple("is_closure_module", &[toplevel.into()]),
            SourceType::Module => self.tuple("is_es2015_module", &[toplevel.into()]),
            _ => {}
        }

        // All declared global (or module-scoped) names, non-lexical and lexical.
        let roots = nd.body.iter().map(|&s| Some(s));
        let hoisted = self.collect(ast, roots.clone(), self.is_strict, false, DeclKind::NONE);
        self.add_names(&hoisted);
        let lexical = self.collect(ast, roots, self.is_strict, true, DeclKind::NONE);
        self.add_names(&lexical);
        self.add_variable("this");

        self.all(ast, nd.body.iter().copied(), toplevel, VarBind, 0, 1);

        if self.source_type.has_local_scope() {
            self.out.scopes.leave_scope();
            self.out.scopes.reset_implicit_variable_scope();
        }
        self.cx.leave_container();
        self.is_strict = prev_is_strict;
        Some(toplevel)
    }

    // Port of ASTExtractor.V#visit(Literal, Context)
    fn literal(&mut self, ast: &Ast, id: NodeId, nd: &Literal, c: Context) -> Option<Label> {
        let key = visitor::super_literal(self, ast, id, nd, c)?;
        let source = source_of(ast, id);
        let value = nd.string_value(ast);
        let value = value.as_ref().map(|v| v.to_string_lossy());
        self.tuple(
            "literals",
            &[
                value.as_deref().unwrap_or("null").into(),
                source.into(),
                key.into(),
            ],
        );
        let start = ast.node_loc(id).start;
        let start_pos = map_position(start);
        let raw = nd.raw.map_or("", |r| ast.text(r));
        if nd.is_regexp() {
            let mut offsets = OffsetTranslation::new();
            offsets.set(0, 1); // Skip the initial `/`.
            let source_map = SourceMap::from_text(&utf16(raw))
                .offset_by(0, offsets)
                .with_start_pos(start_pos);
            let slash = match source.rfind('/') {
                Some(slash) if slash >= 1 => slash,
                other => panic!(
                    "java.lang.StringIndexOutOfBoundsException: Range [1, {}) out of bounds for length {}",
                    other.map_or(-1, |i| i as i64),
                    source.encode_utf16().count()
                ),
            };
            self.extract_regexp(
                &utf16(&source[1..slash]),
                &source_map,
                key,
                false,
                &source[slash..],
            );
        } else if nd.is_string_literal()
            && !c.is_inside_type()
            && (raw.len() < 1000 || raw.encode_utf16().count() < 1000)
            && !c.binop_operand
        {
            let raw16 = utf16(raw);
            let source_map = SourceMap::from_text(&raw16)
                .offset_by(0, make_string_literal_offsets(&raw16))
                .with_start_pos(start_pos);
            let pattern = nd
                .string_value(ast)
                .map_or_else(Vec::new, |v| v.utf16_units());
            self.extract_regexp(&pattern, &source_map, key, true, "");

            // Template tags, if they are relevant here.
            if self.out.scopes.is_in_template_file() {
                let offset = start.offset;
                find_template_tags(&raw16, 0, raw16.len(), |tag| {
                    let loc = make_template_location(
                        self.out.tx,
                        offset + tag.begin as i32,
                        offset + tag.end as i32,
                    );
                    self.tuple(
                        "expr_contains_template_tag_location",
                        &[key.into(), loc.into()],
                    );
                });
            }
        }
        Some(key)
    }

    // Port of ASTExtractor.V#extractRegxpFromBinop
    fn extract_regexp_from_binop(&mut self, ast: &Ast, id: NodeId, key: Label, c: Context) {
        if c.binop_operand {
            return;
        }
        // The folded value has at most 1000 characters.
        let Some((folded, offsets)) = string_concat_result(ast, id) else {
            return;
        };
        let start_pos = map_position(ast.node_loc(id).start);
        let source_map = SourceMap::from_text(&utf16(source_of(ast, id)))
            .offset_by(0, offsets)
            .with_start_pos(start_pos);
        self.extract_regexp(&folded, &source_map, key, true, "");
    }

    // Port of ASTExtractor.V#extractLet
    fn extract_let(
        &mut self,
        ast: &Ast,
        id: NodeId,
        key: Label,
        head: &[NodeId],
        body: Option<NodeId>,
    ) -> Option<Label> {
        let lexicals = self.collect(
            ast,
            head.iter().map(|&h| Some(h)),
            self.is_strict,
            true,
            DeclKind::VAR,
        );
        self.enter_scope(ast, id);
        self.add_names(&lexicals);
        self.all(ast, head.iter().copied(), key, VarBind, 0, 1);
        self.child_ctx(ast, body, key, -1, VarBind);
        self.out.scopes.leave_scope();
        Some(key)
    }

    // Port of ASTExtractor.V#extractFunction
    fn extract_function(&mut self, ast: &Ast, id: NodeId, f: &AFunction, key: Label) {
        let ty = ast.node_type(id);
        let is_arrow = ty == NodeType::ArrowFunctionExpression;
        // A function without a body is processed like any other function.
        self.cx.enter_container(key);

        let mut body_is_strict = self.is_strict;
        if !self.is_strict
            && let Some(body) = f.body.and_then(|b| ast.get::<BlockStatement>(b))
        {
            body_is_strict = has_use_strict(ast, &body.body);
        }

        // The name of a function declaration binds in the outer scope.
        if ty == NodeType::FunctionDeclaration {
            self.child_ctx(ast, f.id, key, -1, IdContext::VarDecl);
        }

        let locals = self.collect(ast, [f.body], body_is_strict, false, DeclKind::NONE);
        self.enter_scope(ast, id);
        self.add_names(&locals);
        if !is_arrow {
            self.add_variable("this");
        }

        // The name of a function expression binds in its own scope.
        if ty != NodeType::FunctionDeclaration
            && let Some(name) = name_of(ast, f.id)
        {
            self.add_variable(&name);
            self.child_ctx(ast, f.id, key, -1, IdContext::VarDecl);
        }

        self.add_type_parameter_names(ast, &f.type_parameters);

        let mut i = 0;
        for &param in &f.all_params {
            let names = self.collect(ast, [Some(param)], self.is_strict, false, DeclKind::VAR);
            self.add_names(&names);
            let param_key = self.child_ctx(ast, Some(param), key, i, IdContext::VarDecl);
            if f.optional_parameter_indices.contains(&i)
                && let Some(param_key) = param_key
            {
                self.tuple("is_optional_parameter_declaration", &[param_key.into()]);
            }
            i += 1;
        }

        // The `arguments` object, unless this is an arrow function.
        if !is_arrow {
            if !self.out.scopes.declared_in_current_scope("arguments") {
                self.add_variable("arguments");
            }
            let arguments = self.out.scopes.var_key(self.out.tx.tw, "arguments");
            self.tuple("is_arguments_object", &[arguments.into()]);
        }

        // The return type is at index -3, the `this` type at -4.
        self.child_ctx(ast, f.return_type, key, -3, TypeBind);
        self.child_ctx(ast, f.this_parameter_type, key, -4, TypeBind);

        // Parameter defaults, types, type parameters and decorators from index -5 down.
        // Port of ASTExtractor.V#extractParameterDefaultsAndTypes
        for j in 0..i {
            // Defaults are at -5, -9, ..., types at -6, -10, ...
            self.child(ast, f.default(j as usize), key, -(4 * j + 5));
            self.child_ctx(
                ast,
                f.parameter_type(j as usize),
                key,
                -(4 * j + 6),
                TypeBind,
            );
        }
        // Type parameters are at -7, -11, ..., parameter decorators at -8, -12, ...
        self.all(
            ast,
            f.type_parameters.iter().copied(),
            key,
            IdContext::TypeDecl,
            -7,
            -4,
        );
        self.all(
            ast,
            f.parameter_decorators.iter().copied(),
            key,
            VarBind,
            -8,
            -4,
        );

        // Port of ASTExtractor.V#extractFunctionAttributes
        if f.generator {
            self.tuple("is_generator", &[key.into()]);
        }
        if f.rest.is_some() {
            self.tuple("has_rest_parameter", &[key.into()]);
        }
        if f.is_async {
            self.tuple("is_async", &[key.into()]);
        }
        // Java also emits the symbol and declared signature here, which the TypeScript parser
        // wrapper never provides.

        let old_is_strict = self.is_strict;
        self.is_strict = body_is_strict;
        self.child(ast, f.body, key, -2);
        self.is_strict = old_is_strict;

        self.cx.leave_container();
        self.out.scopes.leave_scope();
    }

    // Port of ASTExtractor.V#visit(AClass, Label, Node, boolean)
    fn class(
        &mut self,
        ast: &Ast,
        ac: &AClass,
        key: Label,
        scope_node: NodeId,
        is_class_expression: bool,
    ) -> Option<Label> {
        self.all(ast, ac.decorators.iter().copied(), key, VarBind, -2, -3);
        // The name of a class declaration is visited outside the class scope: it binds in the
        // enclosing block.
        if !is_class_expression {
            self.child_ctx(ast, ac.id, key, 0, IdContext::VarAndTypeDecl);
        }
        self.enter_scope(ast, scope_node);
        // `this` in static field initialisers refers to the class.
        self.add_variable("this");
        if ac.id.is_some() || !ac.type_parameters.is_empty() {
            if is_class_expression && let Some(name) = name_of(ast, ac.id) {
                // A type parameter with the class's name shadows it; this is not modelled.
                self.add_variable(&name);
                self.add_type_name(&name);
            }
            self.add_type_parameter_names(ast, &ac.type_parameters);
        }
        if is_class_expression {
            self.child_ctx(ast, ac.id, key, 0, IdContext::VarAndTypeDecl);
        }
        self.all(
            ast,
            ac.type_parameters.iter().copied(),
            key,
            IdContext::TypeDecl,
            -3,
            -3,
        );
        self.all(
            ast,
            ac.super_interfaces.iter().copied(),
            key,
            TypeBind,
            -1,
            -3,
        );
        self.child(ast, ac.super_class, key, 1);
        // The default constructor was added by `add_default_constructors`.
        self.child(ast, ac.body, key, 2);
        self.out.scopes.leave_scope();
        Some(key)
    }

    /// Visits the body of a namespace, external module or global augmentation in a new container.
    fn declaration_body(&mut self, ast: &Ast, key: Label, body: &[Option<NodeId>]) {
        self.cx.enter_container(key);
        self.all(ast, body.iter().copied(), key, VarBind, 0, 1);
        self.cx.leave_container();
    }

    /// The hoisted and lexical declarations of a namespace-like body.
    fn body_declarations(
        &self,
        ast: &Ast,
        body: &[Option<NodeId>],
    ) -> [crate::extract::scope::DeclaredNames; 2] {
        [
            self.collect(
                ast,
                body.iter().copied(),
                self.is_strict,
                false,
                DeclKind::NONE,
            ),
            self.collect(
                ast,
                body.iter().copied(),
                self.is_strict,
                true,
                DeclKind::NONE,
            ),
        ]
    }

    // Port of ASTExtractor.V#extractStringValueAsHtml
    fn extract_string_value_as_html(
        &mut self,
        ast: &Ast,
        expr: Option<NodeId>,
        expr_label: Option<Label>,
    ) {
        // No nested snippets, and nothing after an error (Java's exception would have ended the
        // walk).
        if self.out.tx.is_snippet() || self.error.is_some() {
            return;
        }
        let Some(expr) = expr else { return };
        // Port of ASTExtractor.V#tryGetStringValueFromExpression
        let (source, offsets) = match ast.kind(expr) {
            NodeKind::Literal(lit) if lit.is_string_literal() => {
                let (Some(value), Some(raw)) = (lit.string_value(ast), lit.raw) else {
                    return;
                };
                (value, make_string_literal_offsets(&utf16(ast.text(raw))))
            }
            NodeKind::TemplateLiteral(t) if t.expressions.is_empty() && t.quasis.len() == 1 => {
                let Some(element) = ast.get::<TemplateElement>(t.quasis[0]) else {
                    return;
                };
                let Some(cooked) = element.cooked else { return };
                let raw = format!("`{}`", ast.text(element.raw));
                (
                    ast.js_str(cooked),
                    make_string_literal_offsets(&utf16(&raw)),
                )
            }
            _ => return,
        };
        // The snippet is extracted as a virtual file next to the extracted file.
        let start = ast.node_loc(expr).start;
        let original = self.out.tx.extracted_file();
        let mut name = original.file_name().unwrap_or_default().to_os_string();
        name.push(format!(".{}.{}.html", start.line, start.column));
        let vfile = original.with_file_name(name);
        let source_map = self
            .out
            .tx
            .source_map()
            .clone()
            .offset_by(start.offset, offsets);
        let source = source.to_string_lossy();
        let tx = &mut *self.out.tx;
        let mut inner = TextualExtractor::new(
            &mut *tx.tw,
            &mut *tx.lm,
            &source,
            false,
            &mut *tx.metrics,
            &vfile,
        )
        .with_source_map(source_map);
        let roots = match self.out.hooks.extract_embedded_html(
            &mut inner,
            self.out.config_source_type,
            self.depth,
        ) {
            Ok(roots) => roots,
            Err(e) => {
                self.fail(e);
                return;
            }
        };
        let Some(expr_label) = expr_label else { return };
        for (i, root) in roots.into_iter().enumerate() {
            self.tuple(
                "xml_element_parent_expression",
                &[root.into(), expr_label.into(), Value::Int(i as i64)],
            );
        }
    }
}

impl<'a> Visitor<'a, Context, Option<Label>> for V<'_, '_, '_> {
    // Java's `DefaultVisitor#visit(Node)` returns `null`.
    fn visit_node(&mut self, _ast: &'a Ast, _id: NodeId, _c: Context) -> Option<Label> {
        None
    }

    fn visit_expression(&mut self, ast: &'a Ast, id: NodeId, c: Context) -> Option<Label> {
        let kind = if c.is_inside_type() {
            type_expr_kind(ast, id, c.idcontext)
        } else {
            expr_kind(ast, id, c.idcontext)
        };
        // Java also emits the static type, which the TypeScript parser wrapper never provides.
        Some(self.emit_expr_kind(ast, id, kind, c))
    }

    fn visit_type_expression(&mut self, ast: &'a Ast, id: NodeId, c: Context) -> Option<Label> {
        let kind = type_expr_kind(ast, id, c.idcontext);
        Some(self.emit_expr_kind(ast, id, kind, c))
    }

    fn visit_statement(&mut self, ast: &'a Ast, id: NodeId, c: Context) -> Option<Label> {
        let lbl = self.label(id);
        let kind = stmt_kind(ast, id);
        let tostring = sanitise_to_string(source_of(ast, id));
        self.tuple(
            "stmts",
            &[
                lbl.into(),
                Value::Int(kind.into()),
                c.parent.into(),
                Value::Int(c.child_index.into()),
                (&*tostring).into(),
            ],
        );
        self.emit_location(ast, id, lbl);
        let container = self.cx.current_container();
        self.tuple("stmt_containers", &[lbl.into(), container.into()]);
        self.cx.set_current_statement(id);
        Some(lbl)
    }

    fn visit_invoke_expression(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a InvokeExpression,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_invoke_expression(self, ast, id, nd, c)?;
        self.child(ast, nd.callee, key, -1);
        self.all(
            ast,
            nd.type_arguments.iter().copied(),
            key,
            TypeBind,
            -2,
            -1,
        );
        self.all(ast, nd.arguments.iter().copied(), key, VarBind, 0, 1);
        // Java also emits the resolved signature and overload index, which the TypeScript parser
        // wrapper never provides.
        if nd.optional {
            self.tuple("isOptionalChaining", &[key.into()]);
        }
        Some(key)
    }

    fn visit_expression_statement(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a ExpressionStatement,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_expression_statement(self, ast, id, nd, c)?;
        self.child(ast, nd.expression, key, 0)
    }

    fn visit_identifier(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a Identifier,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_identifier(self, ast, id, nd, c)?;
        let name = ast.js_str(nd.name);
        let name = name.to_string_lossy();
        let name = &*name;
        self.tuple("literals", &[name.into(), name.into(), key.into()]);
        match c.idcontext {
            IdContext::VarBind | IdContext::VarInTypeBind => {
                self.add_variable_binding("bind", key, name);
            }
            IdContext::VarDecl => self.add_variable_binding("decl", key, name),
            IdContext::VarAndTypeDecl => {
                self.add_variable_binding("decl", key, name);
                self.add_type_binding("typedecl", key, name);
            }
            IdContext::TypeBind => {
                self.add_type_binding("typebind", key, name);
            }
            IdContext::TypeDecl => {
                self.add_type_binding("typedecl", key, name);
            }
            IdContext::NamespaceBind => {
                self.add_namespace_binding("namespacebind", key, name);
            }
            IdContext::NamespaceDecl => {
                self.add_namespace_binding("namespacedecl", key, name);
            }
            IdContext::VarAndNamespaceDecl => {
                self.add_variable_binding("decl", key, name);
                self.add_namespace_binding("namespacedecl", key, name);
            }
            IdContext::TypeOnlyImport => {
                self.add_type_binding("typedecl", key, name);
                self.add_namespace_binding("namespacedecl", key, name);
            }
            IdContext::TypeOnlyExport => {
                self.add_type_binding("typebind", key, name);
                self.add_namespace_binding("namespacebind", key, name);
            }
            IdContext::VarAndTypeAndNamespaceDecl => {
                self.add_variable_binding("decl", key, name);
                self.add_type_binding("typedecl", key, name);
                self.add_namespace_binding("namespacedecl", key, name);
            }
            IdContext::Export | IdContext::ExportBase => {
                // This kind of export is only allowed at the top level.
                let mut resolved = false;
                if c.idcontext != IdContext::ExportBase {
                    resolved |= self.add_type_binding("typebind", key, name);
                }
                resolved |= self.add_namespace_binding("namespacebind", key, name);
                // Implicit globals are only referenced if nothing else is in scope.
                if self.out.scopes.is_strictly_in_scope(name) || !resolved {
                    self.add_variable_binding("bind", key, name);
                }
            }
            IdContext::Label | IdContext::TypeLabel => {}
        }
        Some(key)
    }

    fn visit_literal(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a Literal,
        c: Context,
    ) -> Option<Label> {
        self.literal(ast, id, nd, c)
    }

    fn visit_member_expression(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a MemberExpression,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_member_expression(self, ast, id, nd, c)?;
        if c.is_inside_type() {
            // The context is TypeBind, NamespaceBind or VarInTypeBind.
            let base = if c.idcontext == IdContext::VarInTypeBind {
                IdContext::VarInTypeBind
            } else {
                IdContext::NamespaceBind
            };
            self.child_ctx(ast, nd.object, key, 0, base);
            // The property name is not a type access, so that a qualified type access is not
            // also a type access of its last name.
            self.child_ctx(ast, nd.property, key, 1, IdContext::TypeLabel);
        } else {
            let base = if matches!(c.idcontext, IdContext::Export | IdContext::ExportBase) {
                IdContext::ExportBase
            } else {
                VarBind
            };
            self.child_ctx(ast, nd.object, key, 0, base);
            let property = if nd.computed { VarBind } else { LabelCtx };
            self.child_ctx(ast, nd.property, key, 1, property);
        }
        if nd.optional {
            self.tuple("isOptionalChaining", &[key.into()]);
        }
        Some(key)
    }

    fn visit_program(
        &mut self,
        ast: &'a Ast,
        _id: NodeId,
        nd: &'a Program,
        _c: Context,
    ) -> Option<Label> {
        self.program(ast, nd)
    }

    fn visit_assignment_expression(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a ABinaryExpression,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_assignment_expression(self, ast, id, nd, c)?;
        self.child(ast, Some(nd.left), key, 0);
        self.child(ast, Some(nd.right), key, 1);
        Some(key)
    }

    fn visit_binary_expression(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a ABinaryExpression,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_binary_expression(self, ast, id, nd, c)?;
        let private_brand_check = ast.text(nd.operator) == "in"
            && name_of(ast, Some(nd.left)).is_some_and(|n| n.starts_with('#'));
        if private_brand_check {
            // An ergonomic brand check `#f in obj` is the only use of a private name that is not a
            // field access.
            self.child_with(ast, Some(nd.left), key, 0, LabelCtx, true);
        } else {
            self.child_with(ast, Some(nd.left), key, 0, VarBind, true);
        }
        self.child_with(ast, Some(nd.right), key, 1, VarBind, true);
        if self.error.is_none() {
            self.extract_regexp_from_binop(ast, id, key, c);
        }
        Some(key)
    }

    fn visit_comprehension_block(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a ComprehensionBlock,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_comprehension_block(self, ast, id, nd, c)?;
        let lexicals = self.collect(ast, [nd.left], self.is_strict, true, DeclKind::VAR);
        self.enter_scope(ast, id);
        self.add_names(&lexicals);
        self.child_ctx(ast, nd.left, key, 0, IdContext::VarDecl);
        self.child(ast, nd.right, key, 1);
        Some(key)
    }

    fn visit_comprehension_expression(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a ComprehensionExpression,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_comprehension_expression(self, ast, id, nd, c)?;
        self.all(ast, nd.blocks.iter().copied(), key, VarBind, 1, 1);
        self.child(ast, nd.filter, key, -1);
        self.child(ast, nd.body, key, 0);
        for _ in 0..nd.blocks.len() {
            self.out.scopes.leave_scope();
        }
        Some(key)
    }

    fn visit_logical_expression(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a ABinaryExpression,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_logical_expression(self, ast, id, nd, c)?;
        self.child(ast, Some(nd.left), key, 0);
        self.child(ast, Some(nd.right), key, 1);
        Some(key)
    }

    fn visit_unary_expression(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a UnaryExpression,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_unary_expression(self, ast, id, nd, c)?;
        self.child(ast, nd.argument, key, 0);
        Some(key)
    }

    fn visit_spread_element(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a SpreadElement,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_spread_element(self, ast, id, nd, c)?;
        self.child(ast, nd.argument, key, 0);
        Some(key)
    }

    fn visit_update_expression(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a UpdateExpression,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_update_expression(self, ast, id, nd, c)?;
        self.child(ast, nd.argument, key, 0);
        Some(key)
    }

    fn visit_yield_expression(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a YieldExpression,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_yield_expression(self, ast, id, nd, c)?;
        self.child(ast, nd.argument, key, 0);
        if nd.delegating {
            self.tuple("is_delegating", &[key.into()]);
        }
        Some(key)
    }

    // Caveat: `visit_for_statement` extracts declarations with let-bound loop variables inline.
    fn visit_variable_declaration(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a VariableDeclaration,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_variable_declaration(self, ast, id, nd, c)?;
        if nd.has_declare_keyword {
            self.tuple("has_declare_keyword", &[key.into()]);
        }
        self.all(ast, nd.declarations.iter().copied(), key, VarBind, 0, 1);
        Some(key)
    }

    fn visit_let_statement(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a LetStatement,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_let_statement(self, ast, id, nd, c)?;
        self.extract_let(ast, id, key, &nd.head, nd.body)
    }

    fn visit_let_expression(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a LetExpression,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_let_expression(self, ast, id, nd, c)?;
        self.extract_let(ast, id, key, &nd.head, nd.body)
    }

    fn visit_variable_declarator(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a VariableDeclarator,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_variable_declarator(self, ast, id, nd, c)?;
        self.child_ctx(ast, nd.id, key, 0, IdContext::VarDecl);
        self.child(ast, nd.init, key, 1);
        self.child_ctx(ast, nd.type_annotation, key, 2, TypeBind);
        self.flag_tuples(key, nd.flags);
        Some(key)
    }

    fn visit_block_statement(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a BlockStatement,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_block_statement(self, ast, id, nd, c)?;
        let lexicals = self.collect(
            ast,
            nd.body.iter().map(|&s| Some(s)),
            self.is_strict,
            true,
            DeclKind::NONE,
        );
        if !lexicals.is_empty() {
            self.enter_scope(ast, id);
            self.add_names(&lexicals);
        }
        self.all(ast, nd.body.iter().copied(), key, VarBind, 0, 1);
        if !lexicals.is_empty() {
            self.out.scopes.leave_scope();
        }
        Some(key)
    }

    fn visit_function_declaration(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a FunctionDeclaration,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_function_declaration(self, ast, id, nd, c)?;
        if nd.has_declare_keyword {
            self.tuple("has_declare_keyword", &[key.into()]);
        }
        self.extract_function(ast, id, &nd.function, key);
        Some(key)
    }

    fn visit_a_function_expression(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a AFunctionExpression,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_a_function_expression(self, ast, id, nd, c)?;
        self.extract_function(ast, id, &nd.function, key);
        Some(key)
    }

    fn visit_switch_statement(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a SwitchStatement,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_switch_statement(self, ast, id, nd, c)?;
        let lexicals = self.collect(
            ast,
            nd.cases.iter().map(|&s| Some(s)),
            self.is_strict,
            true,
            DeclKind::NONE,
        );
        self.child(ast, nd.discriminant, key, -1);
        if !lexicals.is_empty() {
            self.enter_scope(ast, id);
            self.add_names(&lexicals);
        }
        self.cx.enter_switch_statement(id);
        self.all(ast, nd.cases.iter().copied(), key, VarBind, 0, 1);
        self.cx.leave_switch_statement();
        if !lexicals.is_empty() {
            self.out.scopes.leave_scope();
        }
        Some(key)
    }

    fn visit_switch_case(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a SwitchCase,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_switch_case(self, ast, id, nd, c)?;
        self.child(ast, nd.test, key, -1);
        self.all(ast, nd.consequent.iter().copied(), key, VarBind, 0, 1);
        Some(key)
    }

    fn visit_for_statement(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a ForStatement,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_for_statement(self, ast, id, nd, c)?;
        let lexicals = self.collect(ast, [nd.init], self.is_strict, true, DeclKind::NONE);
        let mut scope = None;
        if !lexicals.is_empty() {
            self.enter_scope(ast, id);
            scope = Some(self.out.scopes.current_scope());
            self.add_names(&lexicals);
        }

        self.child(ast, nd.test, key, 1);
        self.child(ast, nd.update, key, 2);

        // Lexical loop variables live in the new scope, but their initialisers are evaluated in the
        // outer scope, so the declaration is extracted inline.
        if let Some(scope) = scope {
            let init = nd
                .init
                .expect("lexical declarations come from the initialiser");
            let Some(decl) = ast.get::<VariableDeclaration>(init) else {
                let class = ast.node_type(init).java_class();
                let decl = "com.semmle.js.ast.VariableDeclaration";
                panic!(
                    "java.lang.ClassCastException: class {class} cannot be cast to class {decl} \
                     ({class} and {decl} are in unnamed module of loader 'app')"
                );
            };
            let decl_key = self.visit_statement(ast, init, Context::new(key, 0, VarBind));
            let decl_key = decl_key.expect("statement label");
            for (idx, &declarator) in decl.declarations.iter().enumerate() {
                let declarator_key = self
                    .visit_expression(ast, declarator, Context::new(decl_key, idx as i32, VarBind))
                    .expect("expression label");
                let d = ast.get::<VariableDeclarator>(declarator);
                // The let-bound variable lives in the new scope,
                self.child_ctx(
                    ast,
                    d.and_then(|d| d.id),
                    declarator_key,
                    0,
                    IdContext::VarDecl,
                );
                // but its initialiser does not.
                self.out.scopes.leave_scope();
                self.child(ast, d.and_then(|d| d.init), declarator_key, 1);
                self.out.scopes.reenter_scope(scope);
            }
        } else {
            self.child(ast, nd.init, key, 0);
        }

        self.cx.enter_loop_stmt(id);
        self.child(ast, nd.body, key, 3);
        self.cx.leave_loop_stmt();
        if !lexicals.is_empty() {
            self.out.scopes.leave_scope();
        }
        Some(key)
    }

    fn visit_enhanced_for_statement(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a EnhancedForStatement,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_enhanced_for_statement(self, ast, id, nd, c)?;
        let lexicals = self.collect(ast, [nd.left], self.is_strict, true, DeclKind::NONE);
        self.child(ast, nd.right, key, 1);
        if !lexicals.is_empty() {
            self.enter_scope(ast, id);
            self.add_names(&lexicals);
        }
        self.child(ast, nd.left, key, 0);
        self.child(ast, nd.default_value, key, -1);
        self.cx.enter_loop_stmt(id);
        self.child(ast, nd.body, key, 2);
        self.cx.leave_loop_stmt();
        if !lexicals.is_empty() {
            self.out.scopes.leave_scope();
        }
        if let NodeKind::ForOfStatement(f) = ast.kind(id)
            && f.is_await
        {
            self.tuple("is_for_await_of", &[key.into()]);
        }
        Some(key)
    }

    fn visit_array_expression(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a ArrayExpression,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_array_expression(self, ast, id, nd, c)?;
        self.all(ast, nd.elements.iter().copied(), key, VarBind, 0, 1);
        self.tuple("array_size", &[key.into(), nd.elements.len().into()]);
        Some(key)
    }

    fn visit_array_pattern(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a ArrayPattern,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_array_pattern(self, ast, id, nd, c)?;
        self.all(ast, nd.elements.iter().copied(), key, c.idcontext, 0, 1);
        self.child_ctx(ast, nd.rest_pattern, key, -1, c.idcontext);
        self.all(ast, nd.defaults.iter().copied(), key, VarBind, -2, -1);
        self.tuple("array_size", &[key.into(), nd.elements.len().into()]);
        Some(key)
    }

    fn visit_object_pattern(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a ObjectPattern,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_object_pattern(self, ast, id, nd, c)?;
        self.all(ast, nd.properties.iter().copied(), key, c.idcontext, 0, 1);
        self.child_ctx(ast, nd.rest_pattern, key, -1, c.idcontext);
        Some(key)
    }

    fn visit_object_expression(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a ObjectExpression,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_object_expression(self, ast, id, nd, c)?;
        self.all(ast, nd.properties.iter().copied(), key, VarBind, 0, 1);
        Some(key)
    }

    fn visit_property(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a Property,
        c: Context,
    ) -> Option<Label> {
        let propkey = self.label(id);
        let kind = match nd.kind {
            PropertyKind::Init => 0,
            PropertyKind::Get => 1,
            PropertyKind::Set => 2,
        };
        self.emit_property(ast, id, propkey, kind, c);
        self.all(ast, nd.decorators.iter().copied(), propkey, VarBind, -1, -1);
        let key_context = if nd.computed { VarBind } else { LabelCtx };
        self.child_ctx(ast, nd.key, propkey, 0, key_context);
        let value_label = self.child_ctx(ast, nd.value, propkey, 1, c.idcontext);
        self.child(ast, nd.default_value, propkey, 2);
        if nd.computed {
            self.tuple("is_computed", &[propkey.into()]);
        }
        if nd.method {
            self.tuple("is_method", &[propkey.into()]);
        }
        // The value of a property named `template` is extracted as HTML, for Angular components
        // with an inline template.
        if !nd.computed && name_of(ast, nd.key).is_some_and(|n| n == "template") {
            self.extract_string_value_as_html(ast, nd.value, value_label);
        }
        Some(propkey)
    }

    fn visit_if_statement(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a IfStatement,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_if_statement(self, ast, id, nd, c)?;
        self.child(ast, nd.test, key, 0);
        self.child(ast, nd.consequent, key, 1);
        self.child(ast, nd.alternate, key, 2);
        Some(key)
    }

    fn visit_conditional_expression(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a ConditionalExpression,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_conditional_expression(self, ast, id, nd, c)?;
        self.child(ast, nd.test, key, 0);
        self.child(ast, nd.consequent, key, 1);
        self.child(ast, nd.alternate, key, 2);
        Some(key)
    }

    fn visit_labeled_statement(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a LabeledStatement,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_labeled_statement(self, ast, id, nd, c)?;
        self.child_ctx(ast, nd.label, key, 0, LabelCtx);
        self.cx.enter_labeled_statement(ast, id);
        self.child(ast, nd.body, key, 1);
        self.cx.leave_labeled_statement(id);
        Some(key)
    }

    fn visit_with_statement(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a WithStatement,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_with_statement(self, ast, id, nd, c)?;
        self.child(ast, nd.object, key, 0);
        self.child(ast, nd.body, key, 1);
        Some(key)
    }

    fn visit_do_while_statement(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a DoWhileStatement,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_do_while_statement(self, ast, id, nd, c)?;
        self.child(ast, nd.test, key, 1);
        self.cx.enter_loop_stmt(id);
        self.child(ast, nd.body, key, 0);
        self.cx.leave_loop_stmt();
        Some(key)
    }

    fn visit_while_statement(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a WhileStatement,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_while_statement(self, ast, id, nd, c)?;
        self.child(ast, nd.test, key, 0);
        self.cx.enter_loop_stmt(id);
        self.child(ast, nd.body, key, 1);
        self.cx.leave_loop_stmt();
        Some(key)
    }

    fn visit_catch_clause(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a CatchClause,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_catch_clause(self, ast, id, nd, c)?;
        self.enter_scope(ast, id);
        if nd.param.is_some() {
            let names = self.collect(ast, [nd.param], self.is_strict, false, DeclKind::VAR);
            self.add_names(&names);
            self.child_ctx(ast, nd.param, key, 0, IdContext::VarDecl);
        }
        self.child(ast, nd.guard, key, 2);
        self.child(ast, nd.body, key, 1);
        self.out.scopes.leave_scope();
        Some(key)
    }

    fn visit_try_statement(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a TryStatement,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_try_statement(self, ast, id, nd, c)?;
        self.child(ast, nd.block, key, 0);
        self.all(ast, nd.all_handlers.iter().copied(), key, VarBind, 1, 1);
        self.child(ast, nd.finalizer, key, -1);
        Some(key)
    }

    fn visit_jump_statement(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a JumpStatement,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_jump_statement(self, ast, id, nd, c)?;
        self.child_ctx(ast, nd.label, key, 0, LabelCtx);
        let target = match self.cx.target(ast, id) {
            Some(target) => self.label(target),
            // Java asks for the label of `null`.
            None => self.out.tx.tw.local_id(NULL_OBJECT_KEY),
        };
        self.tuple("jump_targets", &[key.into(), target.into()]);
        Some(key)
    }

    fn visit_return_statement(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a ReturnStatement,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_return_statement(self, ast, id, nd, c)?;
        self.child(ast, nd.argument, key, 0);
        Some(key)
    }

    fn visit_throw_statement(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a ThrowStatement,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_throw_statement(self, ast, id, nd, c)?;
        self.child(ast, nd.argument, key, 0);
        Some(key)
    }

    fn visit_sequence_expression(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a SequenceExpression,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_sequence_expression(self, ast, id, nd, c)?;
        self.all(ast, nd.expressions.iter().copied(), key, VarBind, 0, 1);
        Some(key)
    }

    fn visit_parenthesized_expression(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a ParenthesizedExpression,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_parenthesized_expression(self, ast, id, nd, c)?;
        self.child(ast, nd.expression, key, 0);
        Some(key)
    }

    fn visit_tagged_template_expression(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a TaggedTemplateExpression,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_tagged_template_expression(self, ast, id, nd, c)?;
        self.child(ast, nd.tag, key, 0);
        self.child(ast, nd.quasi, key, 1);
        self.all(ast, nd.type_arguments.iter().copied(), key, TypeBind, 2, 1);
        Some(key)
    }

    fn visit_template_literal(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a TemplateLiteral,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_template_literal(self, ast, id, nd, c)?;
        self.all(ast, nd.children.iter().copied(), key, VarBind, 0, 1);
        Some(key)
    }

    fn visit_template_literal_type_expr(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a TemplateLiteralTypeExpr,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_template_literal_type_expr(self, ast, id, nd, c)?;
        self.all(ast, nd.children.iter().copied(), key, TypeBind, 0, 1);
        Some(key)
    }

    fn visit_template_element(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a TemplateElement,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_template_element(self, ast, id, nd, c)?;
        let cooked = nd.cooked.map(|s| ast.js_str(s));
        let cooked = cooked.as_ref().map(|s| s.to_string_lossy());
        let raw = ast.text(nd.raw);
        self.tuple(
            "literals",
            &[
                cooked.as_deref().unwrap_or("").into(),
                raw.into(),
                key.into(),
            ],
        );
        Some(key)
    }

    fn visit_class_declaration(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a ClassDeclaration,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_class_declaration(self, ast, id, nd, c)?;
        if nd.has_declare_keyword {
            self.tuple("has_declare_keyword", &[key.into()]);
        }
        if nd.has_abstract_keyword {
            self.tuple("is_abstract_class", &[key.into()]);
        }
        self.class(ast, &nd.class, key, id, false)
    }

    fn visit_class_expression(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a ClassExpression,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_class_expression(self, ast, id, nd, c)?;
        self.class(ast, &nd.class, key, id, true)
    }

    fn visit_type_parameter(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a TypeParameter,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_type_parameter(self, ast, id, nd, c)?;
        self.child_ctx(ast, nd.id, key, 0, IdContext::TypeDecl);
        self.child_ctx(ast, nd.bound, key, 1, TypeBind);
        self.child_ctx(ast, nd.default, key, 2, TypeBind);
        Some(key)
    }

    fn visit_namespace_declaration(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a NamespaceDeclaration,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_namespace_declaration(self, ast, id, nd, c)?;
        let context = if nd.is_instantiated {
            IdContext::VarAndNamespaceDecl
        } else {
            IdContext::NamespaceDecl
        };
        self.child_ctx(ast, nd.name, key, -1, context);
        if nd.has_declare_keyword {
            self.tuple("has_declare_keyword", &[key.into()]);
        }
        let [hoisted, lexical] = self.body_declarations(ast, &nd.body);
        self.enter_scope(ast, id);
        self.add_names(&hoisted);
        self.add_names(&lexical);
        self.declaration_body(ast, key, &nd.body);
        self.out.scopes.leave_scope();
        if nd.is_instantiated {
            self.tuple("is_instantiated", &[key.into()]);
        }
        Some(key)
    }

    fn visit_class_body(
        &mut self,
        ast: &'a Ast,
        _id: NodeId,
        nd: &'a ClassBody,
        c: Context,
    ) -> Option<Label> {
        let ctor = nd.constructor(ast);
        self.ctors.push(ctor);
        self.all(
            ast,
            nd.body.iter().copied(),
            c.parent,
            c.idcontext,
            c.child_index,
            1,
        );
        let parameter_fields = ctor
            .and_then(|ctor| ast.get::<MethodDefinition>(ctor))
            .map_or(&[][..], |m| &*m.parameter_fields);
        let index = c.child_index + nd.body.len() as i32;
        self.all(
            ast,
            parameter_fields.iter().copied(),
            c.parent,
            c.idcontext,
            index,
            1,
        );
        self.ctors.pop();
        Some(c.parent)
    }

    fn visit_member_definition(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a MemberDefinition,
        c: Context,
    ) -> Option<Label> {
        let methkey = self.label(id);
        let (kind, field) = match ast.kind(id) {
            NodeKind::MethodDefinition(m) => (method_kind(m.kind), None),
            NodeKind::FieldDefinition(f) => {
                (if f.is_parameter_field() { 9 } else { 8 }, Some(&**f))
            }
            _ => (10, None),
        };
        self.emit_property(ast, id, methkey, kind, c);
        self.all(ast, nd.decorators.iter().copied(), methkey, VarBind, -1, -1);

        // The name and initialiser of an instance field are evaluated as part of the constructor.
        let mut constructor_key = None;
        if field.is_some()
            && !nd.is_static()
            && let Some(&ctor) = self.ctors.last()
        {
            let value = ctor
                .and_then(|ctor| ast.get::<MemberDefinition>(ctor))
                .and_then(|m| m.value);
            if let Some(value) = value {
                let key = self.label(value);
                self.cx.enter_container(key);
                constructor_key = Some(key);
            }
        }
        let key_context = if nd.is_computed() { VarBind } else { LabelCtx };
        self.child_ctx(ast, nd.key, methkey, 0, key_context);
        self.child_ctx(ast, nd.value, methkey, 1, c.idcontext);
        if constructor_key.is_some() {
            self.cx.leave_container();
        }

        if let NodeKind::MethodDefinition(m) = ast.kind(id)
            && !m.is_call_signature()
            && !m.is_index_signature()
        {
            self.tuple("is_method", &[methkey.into()]);
        }
        // `is_static`, `is_abstract_member`, `is_computed`, ...
        self.flag_tuples(methkey, nd.flags);

        if let Some(field) = field {
            match constructor_key {
                Some(ck) if field.is_parameter_field() => self.tuple(
                    "parameter_fields",
                    &[
                        methkey.into(),
                        ck.into(),
                        Value::Int(field.field_parameter_index.into()),
                    ],
                ),
                _ => {
                    self.child_ctx(ast, field.type_annotation, methkey, 2, TypeBind);
                }
            }
        }
        if nd.has_declare_keyword() {
            self.tuple("has_declare_keyword", &[methkey.into()]);
        }
        Some(methkey)
    }

    fn visit_meta_property(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        _nd: &'a MetaProperty,
        c: Context,
    ) -> Option<Label> {
        self.visit_expression(ast, id, c)
    }

    fn visit_export_all_declaration(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a ExportAllDeclaration,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_export_all_declaration(self, ast, id, nd, c)?;
        self.child(ast, nd.source, key, 0);
        self.child(ast, nd.attributes, key, -10);
        Some(key)
    }

    fn visit_export_default_declaration(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a ExportDefaultDeclaration,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_export_default_declaration(self, ast, id, nd, c)?;
        self.child_ctx(ast, nd.declaration, key, 0, IdContext::Export);
        Some(key)
    }

    fn visit_export_named_declaration(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a ExportNamedDeclaration,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_export_named_declaration(self, ast, id, nd, c)?;
        self.child(ast, nd.declaration, key, -1);
        self.child(ast, nd.source, key, -2);
        self.child(ast, nd.attributes, key, -10);
        let context = if nd.source.is_some() {
            LabelCtx
        } else if nd.has_type_keyword {
            IdContext::TypeOnlyExport
        } else {
            IdContext::Export
        };
        self.all(ast, nd.specifiers.iter().copied(), key, context, 0, 1);
        if nd.has_type_keyword {
            self.tuple("has_type_keyword", &[key.into()]);
        }
        Some(key)
    }

    fn visit_export_specifier(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a ExportSpecifier,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_export_specifier(self, ast, id, nd, c)?;
        self.child_ctx(ast, nd.local, key, 0, c.idcontext);
        self.child_ctx(ast, nd.exported, key, 1, LabelCtx);
        Some(key)
    }

    fn visit_import_declaration(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a ImportDeclaration,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_import_declaration(self, ast, id, nd, c)?;
        self.child(ast, nd.source, key, -1);
        self.child(ast, nd.attributes, key, -10);
        let has_type_keyword = nd.phase_modifier == ImportPhaseModifier::Type;
        let context = if has_type_keyword {
            IdContext::TypeOnlyImport
        } else {
            IdContext::VarAndTypeAndNamespaceDecl
        };
        self.all(ast, nd.specifiers.iter().copied(), key, context, 0, 1);
        if has_type_keyword {
            self.tuple("has_type_keyword", &[key.into()]);
        }
        if nd.phase_modifier == ImportPhaseModifier::Defer {
            self.tuple("has_defer_keyword", &[key.into()]);
        }
        Some(key)
    }

    fn visit_import_specifier(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a ImportSpecifier,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_import_specifier(self, ast, id, nd, c)?;
        self.child_ctx(ast, nd.imported, key, 0, LabelCtx);
        let context = if nd.is_type_only {
            IdContext::TypeOnlyImport
        } else {
            c.idcontext
        };
        self.child_ctx(ast, nd.local, key, 1, context);
        if nd.is_type_only {
            self.tuple("has_type_keyword", &[key.into()]);
        }
        Some(key)
    }

    fn visit_jsx_element(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a JSXElement,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_jsx_element(self, ast, id, nd, c)?;
        let open = nd
            .opening_element
            .and_then(|o| ast.get::<JSXOpeningElement>(o));
        // Children are at indices -1 (the name, absent for fragments), 0, 1, ... (attributes; a
        // spread attribute is an attribute without a name whose value is a spread element) and
        // -2, -3, ... (the body).
        let name = open.and_then(|o| o.name);
        let name_context = if is_tag_name(ast, name) {
            LabelCtx
        } else {
            VarBind
        };
        self.child_ctx(ast, name, key, -1, name_context);
        if let Some(open) = open {
            self.all(ast, open.attributes.iter().copied(), key, VarBind, 0, 1);
        }
        self.all(ast, nd.children.iter().copied(), key, VarBind, -2, -1);
        Some(key)
    }

    fn visit_jsx_identifier(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a Identifier,
        c: Context,
    ) -> Option<Label> {
        self.visit_identifier(ast, id, nd, c)
    }

    fn visit_jsx_this_expr(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a ThisExpression,
        c: Context,
    ) -> Option<Label> {
        self.visit_this_expression(ast, id, nd, c)
    }

    fn visit_this_expression(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a ThisExpression,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_this_expression(self, ast, id, nd, c)?;
        if matches!(c.idcontext, IdContext::VarBind | IdContext::VarInTypeBind) {
            self.add_variable_binding("bind", key, "this");
        }
        Some(key)
    }

    fn visit_jsx_member_expression(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a JSXMemberExpression,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_jsx_member_expression(self, ast, id, nd, c)?;
        self.child(ast, nd.object, key, 0);
        self.child_ctx(ast, nd.property, key, 1, LabelCtx);
        Some(key)
    }

    fn visit_jsx_namespaced_name(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a JSXNamespacedName,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_jsx_namespaced_name(self, ast, id, nd, c)?;
        self.child_ctx(ast, nd.namespace, key, 0, LabelCtx);
        self.child_ctx(ast, nd.name, key, 1, LabelCtx);
        Some(key)
    }

    fn visit_jsx_attribute(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a JSXAttribute,
        c: Context,
    ) -> Option<Label> {
        let propkey = self.label(id);
        self.emit_property(ast, id, propkey, 3, c);
        self.child_ctx(ast, nd.name, propkey, 0, LabelCtx);
        self.child_ctx(ast, nd.value, propkey, 1, c.idcontext);
        Some(propkey)
    }

    fn visit_jsx_spread_attribute(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a JSXSpreadAttribute,
        c: Context,
    ) -> Option<Label> {
        // `{...props}` is an anonymous attribute whose value is the spread expression `...props`:
        // two entities for one node, the attribute with a label of its own kind.
        let propkey = self
            .out
            .tx
            .tw
            .local_id(self.keys.key(id).with_kind("JSXSpreadAttribute"));
        self.emit_property(ast, id, propkey, 3, c);
        // The spread expression's toString lacks the braces.
        let tostring = sanitise_to_string(source_of(ast, id));
        let Some(inner) = tostring.get(1..tostring.len().saturating_sub(1)) else {
            panic!(
                "java.lang.StringIndexOutOfBoundsException: Range [1, {}) out of bounds for length {}",
                tostring.len() as i64 - 1,
                tostring.len()
            );
        };
        let inner = trim(inner);
        let valkey = self.emit_expr(
            ast,
            id,
            kinds::SPREAD_ELEMENT,
            inner,
            Context::new(propkey, 1, VarBind),
        );
        self.child(ast, nd.argument, valkey, 0);
        Some(propkey)
    }

    fn visit_jsx_expression_container(
        &mut self,
        ast: &'a Ast,
        _id: NodeId,
        nd: &'a JSXExpressionContainer,
        c: Context,
    ) -> Option<Label> {
        self.child(ast, nd.expression, c.parent, c.child_index)
    }

    fn visit_jsx_empty_expression(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        _nd: &'a JSXEmptyExpression,
        c: Context,
    ) -> Option<Label> {
        Some(self.emit_expr_kind(ast, id, kinds::JSX_EMPTY_EXPRESSION, c))
    }

    fn visit_await_expression(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a AwaitExpression,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_await_expression(self, ast, id, nd, c)?;
        self.child(ast, nd.argument, key, 0);
        Some(key)
    }

    fn visit_decorator(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a Decorator,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_decorator(self, ast, id, nd, c)?;
        self.child(ast, nd.expression, key, 0);
        Some(key)
    }

    fn visit_bind_expression(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a BindExpression,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_bind_expression(self, ast, id, nd, c)?;
        self.child(ast, nd.object, key, 0);
        self.child(ast, nd.callee, key, 1);
        Some(key)
    }

    fn visit_import_whole_declaration(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a ImportWholeDeclaration,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_import_whole_declaration(self, ast, id, nd, c)?;
        self.child_ctx(ast, nd.lhs, key, 0, IdContext::VarAndTypeAndNamespaceDecl);
        self.child_ctx(ast, nd.rhs, key, 1, IdContext::Export);
        Some(key)
    }

    fn visit_export_whole_declaration(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a ExportWholeDeclaration,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_export_whole_declaration(self, ast, id, nd, c)?;
        self.child_ctx(ast, nd.rhs, key, 0, IdContext::Export);
        Some(key)
    }

    fn visit_external_module_reference(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a ExternalModuleReference,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_external_module_reference(self, ast, id, nd, c)?;
        self.child(ast, nd.expression, key, 0);
        Some(key)
    }

    fn visit_dynamic_import(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a DynamicImport,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_dynamic_import(self, ast, id, nd, c)?;
        self.child(ast, nd.source, key, 0);
        self.child(ast, nd.attributes, key, 1);
        Some(key)
    }

    fn visit_interface_declaration(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a InterfaceDeclaration,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_interface_declaration(self, ast, id, nd, c)?;
        let has_type_parameters = !nd.type_parameters.is_empty();
        if has_type_parameters {
            self.enter_scope(ast, id);
            self.add_type_parameter_names(ast, &nd.type_parameters);
        }
        self.all(
            ast,
            nd.type_parameters.iter().copied(),
            key,
            TypeBind,
            -2,
            -2,
        );
        self.all(
            ast,
            nd.super_interfaces.iter().copied(),
            key,
            TypeBind,
            -1,
            -2,
        );
        self.child_ctx(ast, nd.name, key, 0, IdContext::TypeDecl);
        self.all(ast, nd.body.iter().copied(), key, LabelCtx, 2, 1);
        if has_type_parameters {
            self.out.scopes.leave_scope();
        }
        Some(key)
    }

    fn visit_keyword_type_expr(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a KeywordTypeExpr,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_keyword_type_expr(self, ast, id, nd, c)?;
        let keyword = ast.text(nd.keyword);
        self.tuple("literals", &[keyword.into(), keyword.into(), key.into()]);
        Some(key)
    }

    fn visit_array_type_expr(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a ArrayTypeExpr,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_array_type_expr(self, ast, id, nd, c)?;
        self.child_ctx(ast, nd.element_type, key, 0, TypeBind);
        Some(key)
    }

    fn visit_union_type_expr(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a UnionTypeExpr,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_union_type_expr(self, ast, id, nd, c)?;
        self.all(ast, nd.element_types.iter().copied(), key, TypeBind, 0, 1);
        Some(key)
    }

    fn visit_indexed_access_type_expr(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a IndexedAccessTypeExpr,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_indexed_access_type_expr(self, ast, id, nd, c)?;
        self.child_ctx(ast, nd.object_type, key, 0, TypeBind);
        self.child_ctx(ast, nd.index_type, key, 1, TypeBind);
        Some(key)
    }

    fn visit_intersection_type_expr(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a IntersectionTypeExpr,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_intersection_type_expr(self, ast, id, nd, c)?;
        self.all(ast, nd.element_types.iter().copied(), key, TypeBind, 0, 1);
        Some(key)
    }

    fn visit_parenthesized_type_expr(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a ParenthesizedTypeExpr,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_parenthesized_type_expr(self, ast, id, nd, c)?;
        self.child_ctx(ast, nd.element_type, key, 0, TypeBind);
        Some(key)
    }

    fn visit_tuple_type_expr(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a TupleTypeExpr,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_tuple_type_expr(self, ast, id, nd, c)?;
        // Element names are at -1, -2, ...
        self.all(
            ast,
            nd.element_names.iter().copied(),
            key,
            IdContext::TypeLabel,
            -1,
            -1,
        );
        self.all(ast, nd.element_types.iter().copied(), key, TypeBind, 0, 1);
        Some(key)
    }

    fn visit_unary_type_expr(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a UnaryTypeExpr,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_unary_type_expr(self, ast, id, nd, c)?;
        self.child_ctx(ast, nd.element_type, key, 0, TypeBind);
        Some(key)
    }

    fn visit_generic_type_expr(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a GenericTypeExpr,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_generic_type_expr(self, ast, id, nd, c)?;
        self.child_ctx(ast, nd.type_name, key, -1, TypeBind);
        self.all(ast, nd.type_arguments.iter().copied(), key, TypeBind, 0, 1);
        Some(key)
    }

    fn visit_typeof_type_expr(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a TypeofTypeExpr,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_typeof_type_expr(self, ast, id, nd, c)?;
        self.child_ctx(ast, nd.expression, key, 0, IdContext::VarInTypeBind);
        Some(key)
    }

    fn visit_predicate_type_expr(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a PredicateTypeExpr,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_predicate_type_expr(self, ast, id, nd, c)?;
        self.child_ctx(ast, nd.expression, key, 0, IdContext::VarInTypeBind);
        self.child_ctx(ast, nd.type_, key, 1, TypeBind);
        if nd.has_asserts_keyword {
            self.tuple("has_asserts_keyword", &[key.into()]);
        }
        Some(key)
    }

    fn visit_interface_type_expr(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a InterfaceTypeExpr,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_interface_type_expr(self, ast, id, nd, c)?;
        self.all(ast, nd.body.iter().copied(), key, VarBind, 0, 1);
        Some(key)
    }

    fn visit_expression_with_type_arguments(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a ExpressionWithTypeArguments,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_expression_with_type_arguments(self, ast, id, nd, c)?;
        self.child(ast, nd.expression, key, -1);
        self.all(ast, nd.type_arguments.iter().copied(), key, TypeBind, 0, 1);
        Some(key)
    }

    fn visit_function_type_expr(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a FunctionTypeExpr,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_function_type_expr(self, ast, id, nd, c)?;
        self.child(ast, nd.function, key, 0);
        Some(key)
    }

    fn visit_type_assertion(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a TypeAssertion,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_type_assertion(self, ast, id, nd, c)?;
        self.child(ast, nd.expression, key, 0);
        self.child_ctx(ast, nd.type_annotation, key, 1, TypeBind);
        Some(key)
    }

    fn visit_satisfies_expr(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a SatisfiesExpr,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_satisfies_expr(self, ast, id, nd, c)?;
        self.child(ast, nd.expression, key, 0);
        self.child_ctx(ast, nd.type_annotation, key, 1, TypeBind);
        Some(key)
    }

    fn visit_mapped_type_expr(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a MappedTypeExpr,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_mapped_type_expr(self, ast, id, nd, c)?;
        self.enter_scope(ast, id);
        if let Some(tp) = nd.type_parameter {
            self.add_type_parameter_names(ast, &[tp]);
        }
        self.child_ctx(ast, nd.type_parameter, key, 0, IdContext::TypeDecl);
        self.child_ctx(ast, nd.element_type, key, 1, TypeBind);
        self.out.scopes.leave_scope();
        Some(key)
    }

    fn visit_type_alias_declaration(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a TypeAliasDeclaration,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_type_alias_declaration(self, ast, id, nd, c)?;
        self.child_ctx(ast, nd.name, key, 0, IdContext::TypeDecl);
        let has_type_parameters = !nd.type_parameters.is_empty();
        if has_type_parameters {
            self.enter_scope(ast, id);
            self.add_type_parameter_names(ast, &nd.type_parameters);
        }
        self.all(
            ast,
            nd.type_parameters.iter().copied(),
            key,
            IdContext::TypeDecl,
            2,
            1,
        );
        self.child_ctx(ast, nd.definition, key, 1, TypeBind);
        if has_type_parameters {
            self.out.scopes.leave_scope();
        }
        Some(key)
    }

    fn visit_enum_declaration(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a EnumDeclaration,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_enum_declaration(self, ast, id, nd, c)?;
        self.child_ctx(ast, nd.id, key, 0, IdContext::VarAndTypeAndNamespaceDecl);
        self.all(ast, nd.decorators.iter().copied(), key, VarBind, -1, -1);
        self.enter_scope(ast, id);
        for &member in &nd.members {
            let member_id = ast.get::<EnumMember>(member).and_then(|m| m.id);
            if let Some(name) = name_of(ast, member_id) {
                self.add_variable(&name);
                self.add_type_name(&name);
            }
        }
        self.all(
            ast,
            nd.members.iter().copied(),
            key,
            IdContext::VarAndTypeDecl,
            1,
            1,
        );
        self.out.scopes.leave_scope();
        if nd.is_const {
            self.tuple("is_const_enum", &[key.into()]);
        }
        if nd.has_declare_keyword {
            self.tuple("has_declare_keyword", &[key.into()]);
        }
        Some(key)
    }

    fn visit_enum_member(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a EnumMember,
        c: Context,
    ) -> Option<Label> {
        let key = self.label(id);
        self.emit_property(ast, id, key, 7, c);
        self.child_ctx(ast, nd.id, key, 0, IdContext::VarAndTypeDecl);
        self.child(ast, nd.initializer, key, 1);
        Some(key)
    }

    fn visit_external_module_declaration(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a ExternalModuleDeclaration,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_external_module_declaration(self, ast, id, nd, c)?;
        self.tuple("has_declare_keyword", &[key.into()]);
        self.child_ctx(ast, nd.name, key, -1, LabelCtx);
        let [hoisted, lexical] = self.body_declarations(ast, &nd.body);
        self.enter_scope(ast, id);
        self.add_names(&hoisted);
        self.add_names(&lexical);
        self.declaration_body(ast, key, &nd.body);
        self.out.scopes.leave_scope();
        Some(key)
    }

    fn visit_export_as_namespace_declaration(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a ExportAsNamespaceDeclaration,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_export_as_namespace_declaration(self, ast, id, nd, c)?;
        self.child_ctx(ast, nd.id, key, 0, LabelCtx);
        Some(key)
    }

    fn visit_decorator_list(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a DecoratorList,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_decorator_list(self, ast, id, nd, c)?;
        self.all(ast, nd.decorators.iter().copied(), key, VarBind, 0, 1);
        Some(key)
    }

    // Declarations in `declare global { ... }` may refer to types not declared globally, so the
    // block gets a scope with the global scope's label that is otherwise a normal scope.
    fn visit_global_augmentation_declaration(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a GlobalAugmentationDeclaration,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_global_augmentation_declaration(self, ast, id, nd, c)?;
        self.tuple("has_declare_keyword", &[key.into()]);
        let [hoisted, lexical] = self.body_declarations(ast, &nd.body);
        self.out.scopes.enter_global_augmentation_scope();
        self.add_names(&hoisted);
        self.add_names(&lexical);
        self.declaration_body(ast, key, &nd.body);
        self.out.scopes.leave_scope();
        Some(key)
    }

    fn visit_non_null_assertion(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a NonNullAssertion,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_non_null_assertion(self, ast, id, nd, c)?;
        self.child(ast, nd.expression, key, 0);
        Some(key)
    }

    fn visit_conditional_type_expr(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a ConditionalTypeExpr,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_conditional_type_expr(self, ast, id, nd, c)?;
        self.child_ctx(ast, nd.check_type, key, 0, TypeBind);
        let bound_types = match nd.extends_type {
            Some(extends) => self.out.scopes.collect_declared_infer_types(ast, extends),
            None => panic!("java.lang.NullPointerException: conditional type without extends type"),
        };
        if !bound_types.is_empty() {
            self.enter_scope(ast, id);
            self.out
                .scopes
                .add_type_names(self.out.tx.tw, bound_types.iter());
        }
        self.child_ctx(ast, nd.extends_type, key, 1, TypeBind);
        self.child_ctx(ast, nd.true_type, key, 2, TypeBind);
        if !bound_types.is_empty() {
            self.out.scopes.leave_scope();
        }
        self.child_ctx(ast, nd.false_type, key, 3, TypeBind);
        Some(key)
    }

    fn visit_infer_type_expr(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a InferTypeExpr,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_infer_type_expr(self, ast, id, nd, c)?;
        self.child_ctx(ast, nd.type_parameter, key, 0, IdContext::TypeDecl);
        Some(key)
    }

    fn visit_import_type_expr(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a ImportTypeExpr,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_import_type_expr(self, ast, id, nd, c)?;
        self.child_ctx(ast, nd.path, key, 0, TypeBind);
        Some(key)
    }

    fn visit_optional_type_expr(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a OptionalTypeExpr,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_optional_type_expr(self, ast, id, nd, c)?;
        self.child_ctx(ast, nd.element_type, key, 0, TypeBind);
        Some(key)
    }

    fn visit_rest_type_expr(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a RestTypeExpr,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_rest_type_expr(self, ast, id, nd, c)?;
        self.child_ctx(ast, nd.array_type, key, 0, TypeBind);
        Some(key)
    }

    fn visit_xml_attribute_selector(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a XMLAttributeSelector,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_xml_attribute_selector(self, ast, id, nd, c)?;
        self.child_ctx(ast, nd.attribute, key, 0, LabelCtx);
        Some(key)
    }

    fn visit_xml_filter_expression(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a XMLFilterExpression,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_xml_filter_expression(self, ast, id, nd, c)?;
        self.child(ast, nd.left, key, 0);
        self.child(ast, nd.right, key, 1);
        Some(key)
    }

    fn visit_xml_qualified_identifier(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a XMLQualifiedIdentifier,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_xml_qualified_identifier(self, ast, id, nd, c)?;
        self.child(ast, nd.left, key, 0);
        let right = if nd.computed { VarBind } else { LabelCtx };
        self.child_ctx(ast, nd.right, key, 1, right);
        Some(key)
    }

    fn visit_xml_dot_dot_expression(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a XMLDotDotExpression,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_xml_dot_dot_expression(self, ast, id, nd, c)?;
        self.child(ast, nd.left, key, 0);
        self.child_ctx(ast, nd.right, key, 1, LabelCtx);
        Some(key)
    }

    fn visit_assignment_pattern(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a ABinaryExpression,
        c: Context,
    ) -> Option<Label> {
        let start = ast.node_loc(id).start;
        self.additional_errors
            .push(ParseError::new("Unexpected assignment pattern.", start));
        visitor::super_assignment_pattern(self, ast, id, nd, c)
    }

    fn visit_angular_pipe_ref(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a AngularPipeRef,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_angular_pipe_ref(self, ast, id, nd, c)?;
        self.child_ctx(ast, nd.identifier, key, 0, LabelCtx);
        Some(key)
    }

    fn visit_generated_code_expr(
        &mut self,
        ast: &'a Ast,
        id: NodeId,
        nd: &'a GeneratedCodeExpr,
        c: Context,
    ) -> Option<Label> {
        let key = visitor::super_generated_code_expr(self, ast, id, nd, c)?;
        let loc = ast.node_loc(id);
        let end = loc.end.map_or(0, |e| e.offset);
        let template = make_template_location(self.out.tx, loc.start.offset, end);
        self.tuple(
            "expr_contains_template_tag_location",
            &[key.into(), template.into()],
        );
        Some(key)
    }
}
