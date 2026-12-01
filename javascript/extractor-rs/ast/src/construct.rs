//! Constructors with logic: ports of the Java node constructors that derive fields from their
//! arguments or copy shared children. Other nodes are created with struct literals and
//! [`Ast::alloc`].

use crate::literal::{LiteralKind, LiteralValue};
use crate::nodes::{
    ABinaryExpression, AFunction, ArrayPattern, EnhancedForStatement, ExportSpecifier,
    ImportSpecifier, Literal, NodeClass, NodeKind, ObjectPattern, Property, PropertyKind,
    TemplateLiteral, TemplateLiteralTypeExpr, TryStatement,
};
use crate::{Ast, LocId, NodeId};

impl Ast {
    /// Port of com.semmle.js.ast.Literal#Literal: normalises integral doubles to longs and records
    /// the current source text of `loc` as `raw`.
    pub fn make_literal(
        &self,
        loc: LocId,
        token_type: LiteralKind,
        value: LiteralValue,
    ) -> Literal {
        Literal {
            token_type,
            value: value.normalize(),
            raw: self.loc(loc).source,
        }
    }

    /// Port of com.semmle.js.ast.Expression#stripParens.
    pub fn strip_parens(&self, mut id: NodeId) -> NodeId {
        while let NodeKind::ParenthesizedExpression(p) = self.kind(id) {
            match p.expression {
                Some(inner) => id = inner,
                None => break,
            }
        }
        id
    }

    /// Creates the data of a function from its raw parameters (patterns, `AssignmentPattern`s for
    /// parameters with defaults, and a `RestElement`), splitting them like the Java constructor.
    /// All other fields are empty; set them on the result.
    ///
    /// Port of com.semmle.js.ast.AFunction#AFunction.
    pub fn make_function(&self, raw_params: Vec<NodeId>) -> AFunction {
        let mut params = Vec::with_capacity(raw_params.len());
        let mut defaults = Vec::with_capacity(raw_params.len());
        let mut rest = None;
        for &param in &raw_params {
            match self.kind(param) {
                NodeKind::RestElement(r) => rest = r.argument.map(|a| self.cast_to_pattern(a)),
                NodeKind::AssignmentPattern(ap) => {
                    params.push(self.cast_to_pattern(ap.left));
                    defaults.push(Some(ap.right));
                }
                _ => {
                    // Java: workaround for async arrow functions with parenthesised parameters.
                    params.push(self.cast_to_pattern(self.strip_parens(param)));
                    defaults.push(None);
                }
            }
        }
        let mut all_params = params.clone();
        all_params.extend(rest);
        AFunction {
            id: None,
            params,
            all_params,
            raw_params,
            defaults,
            rest,
            body: None,
            generator: false,
            is_async: false,
            type_parameters: Vec::new(),
            return_type: None,
            parameter_types: Vec::new(),
            this_parameter_type: None,
            parameter_decorators: Vec::new(),
            optional_parameter_indices: Vec::new(),
        }
    }

    /// Java's cast `(IPattern) node`. A failing cast fails the extraction of the file in Java, so this
    /// panics with the `toString()` of Java's `ClassCastException` (see `CONTRACTS.md`); the parser
    /// produces such parameters for example for `async ((a) = 1) => 0`.
    fn cast_to_pattern(&self, id: NodeId) -> NodeId {
        let ty = self.node_type(id);
        if !ty.is(NodeClass::IPattern) {
            let class = ty.java_class();
            let pattern = "com.semmle.js.ast.IPattern";
            panic!(
                "java.lang.ClassCastException: class {class} cannot be cast to class {pattern} \
                 ({class} and {pattern} are in unnamed module of loader 'app')"
            );
        }
        id
    }

    /// Port of com.semmle.js.ast.ArrayPattern#ArrayPattern.
    pub fn make_array_pattern(&self, raw_elements: Vec<Option<NodeId>>) -> ArrayPattern {
        let mut elements = Vec::with_capacity(raw_elements.len());
        let mut defaults = Vec::with_capacity(raw_elements.len());
        let mut rest_pattern = None;
        for &element in &raw_elements {
            match element.map(|e| self.kind(e)) {
                Some(NodeKind::RestElement(r)) => rest_pattern = r.argument,
                Some(NodeKind::AssignmentPattern(ap)) => {
                    defaults.push(Some(ap.right));
                    elements.push(Some(ap.left));
                }
                _ => {
                    defaults.push(None);
                    elements.push(element);
                }
            }
        }
        ArrayPattern {
            elements,
            raw_elements,
            defaults,
            rest_pattern,
        }
    }

    /// Port of com.semmle.js.ast.ObjectPattern#ObjectPattern.
    pub fn make_object_pattern(&self, raw_properties: Vec<NodeId>) -> ObjectPattern {
        let mut properties = Vec::with_capacity(raw_properties.len());
        let mut rest_pattern = None;
        for &prop in &raw_properties {
            let value = self.get::<Property>(prop).and_then(|p| p.value);
            match value.map(|v| self.kind(v)) {
                Some(NodeKind::RestElement(r)) => rest_pattern = r.argument,
                _ => properties.push(prop),
            }
        }
        ObjectPattern {
            raw_properties,
            properties,
            rest_pattern,
        }
    }

    /// Port of com.semmle.js.ast.EnhancedForStatement#EnhancedForStatement: a `left` that is an
    /// `AssignmentPattern` is split into the pattern and its default value.
    pub fn make_enhanced_for(
        &self,
        left: Option<NodeId>,
        right: Option<NodeId>,
        body: Option<NodeId>,
    ) -> EnhancedForStatement {
        let (left, default_value) = match left.map(|l| self.kind(l)) {
            Some(NodeKind::AssignmentPattern(ap)) => (Some(ap.left), Some(ap.right)),
            _ => (left, None),
        };
        EnhancedForStatement {
            body,
            left,
            default_value,
            right,
        }
    }

    /// Port of com.semmle.js.ast.Property#Property: splits a default value off `raw_value`, and
    /// gives the value a fresh copy of `key` if both are the same node (shorthand properties).
    pub fn make_property(
        &mut self,
        key: Option<NodeId>,
        raw_value: Option<NodeId>,
        kind: PropertyKind,
        computed: bool,
        method: bool,
    ) -> Property {
        let mut raw_value = raw_value;
        let value;
        let mut default_value = None;
        if let Some(rv) = raw_value
            && let NodeKind::AssignmentPattern(ap) = self.kind(rv)
        {
            let ap = ap.clone();
            let mut left = ap.left;
            if Some(ap.left) == key {
                left = self.copy_node(ap.left);
                let loc = self.node(rv).loc;
                let copy = ABinaryExpression { left, ..ap };
                raw_value = Some(self.alloc(loc, NodeKind::AssignmentPattern(copy)));
            }
            value = Some(left);
            default_value = Some(ap.right);
        } else if raw_value.is_some() && raw_value == key {
            value = raw_value.map(|v| self.copy_node(v));
        } else {
            value = raw_value;
        }
        Property {
            key,
            value,
            raw_value,
            default_value,
            kind,
            computed,
            method,
            decorators: Vec::new(),
        }
    }

    /// Port of com.semmle.js.ast.ImportSpecifier#ImportSpecifier: `local` is copied if it is the
    /// same node as `imported`.
    pub fn make_import_specifier(
        &mut self,
        imported: Option<NodeId>,
        local: Option<NodeId>,
        is_type_only: bool,
    ) -> ImportSpecifier {
        let local = match local {
            Some(l) if local == imported => Some(self.copy_node(l)),
            _ => local,
        };
        ImportSpecifier {
            imported,
            local,
            is_type_only,
        }
    }

    /// Port of com.semmle.js.ast.ExportSpecifier#ExportSpecifier: `exported` is copied if it is the
    /// same node as `local`.
    pub fn make_export_specifier(
        &mut self,
        local: Option<NodeId>,
        exported: Option<NodeId>,
    ) -> ExportSpecifier {
        let exported = match exported {
            Some(e) if exported == local => Some(self.copy_node(e)),
            _ => exported,
        };
        ExportSpecifier { local, exported }
    }

    /// Port of com.semmle.js.ast.TemplateLiteral#TemplateLiteral.
    pub fn make_template_literal(
        &self,
        expressions: Vec<NodeId>,
        quasis: Vec<NodeId>,
    ) -> TemplateLiteral {
        let children = self.merge_template_children(&expressions, &quasis);
        TemplateLiteral {
            expressions,
            quasis,
            children,
        }
    }

    /// Port of com.semmle.ts.ast.TemplateLiteralTypeExpr#TemplateLiteralTypeExpr.
    pub fn make_template_literal_type(
        &self,
        expressions: Vec<NodeId>,
        quasis: Vec<NodeId>,
    ) -> TemplateLiteralTypeExpr {
        let children = self.merge_template_children(&expressions, &quasis);
        TemplateLiteralTypeExpr {
            expressions,
            quasis,
            children,
        }
    }

    /// Merges expressions and quasis in source order, dropping quasis with empty raw text.
    ///
    /// Port of com.semmle.js.ast.TemplateLiteral#mergeChildren.
    fn merge_template_children(&self, expressions: &[NodeId], quasis: &[NodeId]) -> Vec<NodeId> {
        let raw_is_empty = |q: NodeId| match self.kind(q) {
            NodeKind::TemplateElement(te) => self.text(te.raw).is_empty(),
            _ => false,
        };
        let mut children = Vec::with_capacity(expressions.len() + quasis.len());
        let mut j = 0;
        for &expr in expressions {
            let expr_start = self.node_loc(expr).start;
            while let Some(&quasi) = quasis.get(j) {
                if self.node_loc(quasi).start > expr_start {
                    break;
                }
                if !raw_is_empty(quasi) {
                    children.push(quasi);
                }
                j += 1;
            }
            children.push(expr);
        }
        children.extend(
            quasis[j.min(quasis.len())..]
                .iter()
                .filter(|&&q| !raw_is_empty(q)),
        );
        children
    }

    /// Port of com.semmle.js.ast.TryStatement#TryStatement.
    pub fn make_try_statement(
        &self,
        block: Option<NodeId>,
        handler: Option<NodeId>,
        guarded_handlers: Vec<NodeId>,
        finalizer: Option<NodeId>,
    ) -> TryStatement {
        let mut all_handlers = guarded_handlers.clone();
        all_handlers.extend(handler);
        TryStatement {
            block,
            handler,
            guarded_handlers,
            all_handlers,
            finalizer,
        }
    }

    /// Copies a node with a fresh location object holding the same values.
    ///
    /// Port of com.semmle.js.ast.NodeCopier#copy for the leaf nodes it is applied to (the shorthand
    /// property keys and specifier names above are identifiers); children of other nodes would be
    /// shared rather than copied.
    fn copy_node(&mut self, id: NodeId) -> NodeId {
        let node = self.node(id).clone();
        let loc = *self.loc(node.loc);
        self.alloc_at(loc, node.kind)
    }
}
