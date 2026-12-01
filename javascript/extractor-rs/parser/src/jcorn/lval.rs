//! Patterns and assignment targets.
//!
//! Port of the `lval.js` part of `com.semmle.jcorn.Parser`.

use std::collections::HashSet;

use codeql_js_ast::{
    ABinaryExpression, ArrayExpression, Identifier, NodeClass, NodeId, NodeKind, NodeType,
    ParenthesizedExpression, Position, RestElement,
};

use super::token_type::TokenType;
use super::{PResult, Parser};

impl Parser {
    /// Converts an expression to an assignable pattern, if possible.
    ///
    /// Port of com.semmle.jcorn.Parser#toAssignable.
    pub(crate) fn base_to_assignable(
        &mut self,
        node: Option<NodeId>,
        is_binding: bool,
    ) -> PResult<Option<NodeId>> {
        let Some(node) = node else { return Ok(None) };
        if self.options.ecma_version < 6 {
            return Ok(Some(node));
        }
        let loc = self.ast.node(node).loc;
        match self.ast.kind(node).clone() {
            NodeKind::Identifier(_) | NodeKind::JSXIdentifier(_) => {
                if self.in_async && self.is_ident_named(Some(node), "await") {
                    self.raise_node(
                        node,
                        "Can not use 'await' as identifier inside an async function",
                    )?;
                }
                return Ok(Some(node));
            }
            NodeKind::ObjectPattern(_) | NodeKind::ArrayPattern(_) => return Ok(Some(node)),
            NodeKind::ObjectExpression(obj) => {
                let mut properties = Vec::with_capacity(obj.properties.len());
                for prop in obj.properties {
                    let Some(p) = self.ast.get::<codeql_js_ast::Property>(prop) else {
                        continue;
                    };
                    let (key, raw_value, kind, computed, method) =
                        (p.key, p.raw_value, p.kind, p.computed, p.method);
                    if kind.is_accessor() {
                        match key {
                            Some(key) => self
                                .raise_node(key, "Object pattern can't contain getter or setter")?,
                            None => panic!("java.lang.NullPointerException"),
                        }
                    }
                    let val = self.to_assignable(raw_value, is_binding)?;
                    let prop_loc = self.ast.node(prop).loc;
                    let new_prop = self.ast.make_property(key, val, kind, computed, method);
                    properties.push(
                        self.ast
                            .alloc(prop_loc, NodeKind::Property(Box::new(new_prop))),
                    );
                }
                let pattern = self.ast.make_object_pattern(properties);
                return Ok(Some(
                    self.ast
                        .alloc(loc, NodeKind::ObjectPattern(Box::new(pattern))),
                ));
            }
            NodeKind::ArrayExpression(arr) => {
                let elements = self.to_assignable_list(arr.elements, is_binding)?;
                // Java converts the expression's element list in place and shares it with the
                // pattern; the expression stays reachable when it is the left side of a default.
                if let Some(a) = self.ast.get_mut::<ArrayExpression>(node) {
                    a.elements.clone_from(&elements);
                }
                let pattern = self.ast.make_array_pattern(elements);
                return Ok(Some(
                    self.ast
                        .alloc(loc, NodeKind::ArrayPattern(Box::new(pattern))),
                ));
            }
            NodeKind::AssignmentExpression(assgn) => {
                if self.ast.text(assgn.operator) == "=" {
                    self.to_assignable(Some(assgn.left), is_binding)?;
                    let operator = self.static_text("=");
                    return Ok(Some(self.ast.alloc(
                        loc,
                        NodeKind::AssignmentPattern(ABinaryExpression {
                            operator,
                            left: assgn.left,
                            right: assgn.right,
                        }),
                    )));
                }
                let Some(end) = self.ast.node_loc(assgn.left).end else {
                    panic!("java.lang.NullPointerException");
                };
                self.raise_loc(
                    end,
                    "Only '=' operator can be used for specifying default value.",
                )?;
            }
            NodeKind::AssignmentPattern(_) => return Ok(Some(node)),
            NodeKind::ParenthesizedExpression(paren) => {
                let expression = self.to_assignable(paren.expression, is_binding)?;
                return Ok(Some(self.ast.alloc(
                    loc,
                    NodeKind::ParenthesizedExpression(ParenthesizedExpression { expression }),
                )));
            }
            NodeKind::MemberExpression(_) => {
                if self.ast.is_on_optional_chain(false, Some(node)) {
                    self.raise_node(node, "Invalid left-hand side in assignment")?;
                }
                if !is_binding {
                    return Ok(Some(node));
                }
            }
            _ => {}
        }
        self.raise_node(node, "Assigning to rvalue")
    }

    /// Converts a list of expressions to a binding list (in place, like Java).
    ///
    /// Port of com.semmle.jcorn.Parser#toAssignableList.
    #[allow(clippy::wrong_self_convention)] // Java name
    pub(crate) fn to_assignable_list(
        &mut self,
        mut expr_list: Vec<Option<NodeId>>,
        is_binding: bool,
    ) -> PResult<Vec<Option<NodeId>>> {
        let mut end = expr_list.len();
        if end > 0
            && let Some(last) = expr_list[end - 1]
        {
            match self.ast.kind(last).clone() {
                NodeKind::RestElement(_) => end -= 1,
                NodeKind::SpreadElement(spread) => {
                    let arg = self.to_assignable(spread.argument, is_binding)?;
                    let Some(arg) = arg else {
                        panic!("java.lang.NullPointerException");
                    };
                    let ty = self.ast.node_type(arg);
                    if !(ty.is(NodeClass::IPattern) || ty == NodeType::MemberExpression) {
                        let start = self.ast.node_loc(arg).start;
                        self.unexpected_loc(start)?;
                    }
                    let last_loc = self.ast.node(last).loc;
                    let rest = self.ast.alloc(
                        last_loc,
                        NodeKind::RestElement(RestElement {
                            argument: Some(arg),
                        }),
                    );
                    expr_list[end - 1] = Some(rest);
                    end -= 1;
                }
                _ => {}
            }
        }
        for e in &mut expr_list[..end] {
            *e = self.to_assignable(*e, is_binding)?;
        }
        Ok(expr_list)
    }

    /// Parses a rest element in a binding list.
    ///
    /// Port of com.semmle.jcorn.Parser#parseRest.
    pub(crate) fn parse_rest(&mut self) -> PResult<NodeId> {
        let start = self.start_loc;
        self.next()?;
        let argument = self.parse_binding_atom()?;
        Ok(self.finish(
            start,
            NodeKind::RestElement(RestElement {
                argument: Some(argument),
            }),
        ))
    }

    /// Parses an assignable atom.
    ///
    /// Port of com.semmle.jcorn.Parser#parseBindingAtom.
    pub(crate) fn base_parse_binding_atom(&mut self) -> PResult<NodeId> {
        if self.options.ecma_version < 6 {
            return self.parse_ident(false);
        }
        if self.ty == TokenType::BracketL {
            let start = self.start_loc;
            self.next()?;
            let elements = self.parse_binding_list(TokenType::BracketR, true, true)?;
            let loc = self.loc_at(start);
            let pattern = self.ast.make_array_pattern(elements);
            return Ok(self.finish_with_loc(loc, NodeKind::ArrayPattern(Box::new(pattern))));
        }
        if self.ty == TokenType::BraceL {
            return self.parse_obj(true);
        }
        self.parse_ident(false)
    }

    /// Port of com.semmle.jcorn.Parser#parseBindingList.
    pub(crate) fn parse_binding_list(
        &mut self,
        close: TokenType,
        allow_empty: bool,
        allow_trailing_comma: bool,
    ) -> PResult<Vec<Option<NodeId>>> {
        let mut result = Vec::new();
        let mut first = true;
        while !self.eat(close)? {
            if first {
                first = false;
            } else {
                self.expect(TokenType::Comma)?;
            }
            if allow_empty && self.ty == TokenType::Comma {
                result.push(None);
            } else if allow_trailing_comma && self.after_trailing_comma(close, false)? {
                break;
            } else if self.ty == TokenType::Ellipsis {
                let rest = self.parse_rest()?;
                result.push(Some(self.process_binding_list_item(rest)?));
                self.eat(TokenType::Comma)?;
                self.expect(close)?;
                break;
            } else {
                let item = self.parse_maybe_default(self.start_loc, None)?;
                result.push(Some(self.process_binding_list_item(item)?));
            }
        }
        Ok(result)
    }

    /// Port of com.semmle.jcorn.Parser#processBindingListItem.
    #[allow(clippy::unused_self, clippy::needless_pass_by_ref_mut)] // overridable hook
    pub(crate) fn base_process_binding_list_item(&mut self, e: NodeId) -> PResult<NodeId> {
        Ok(e)
    }

    /// Parses an assignment pattern around the given atom, if possible.
    ///
    /// Port of com.semmle.jcorn.Parser#parseMaybeDefault.
    pub(crate) fn parse_maybe_default(
        &mut self,
        start_loc: Position,
        left: Option<NodeId>,
    ) -> PResult<NodeId> {
        let left = match left {
            Some(left) => left,
            None => self.parse_binding_atom()?,
        };
        if self.options.ecma_version < 6 || !self.eat(TokenType::Eq)? {
            return Ok(left);
        }
        let right = self.parse_maybe_assign(false, false)?;
        let operator = self.static_text("=");
        Ok(self.finish(
            start_loc,
            NodeKind::AssignmentPattern(ABinaryExpression {
                operator,
                left,
                right,
            }),
        ))
    }

    /// Verifies that a node is an lvalue.
    ///
    /// Port of com.semmle.jcorn.Parser#checkLVal.
    pub(crate) fn base_check_lval(
        &mut self,
        expr: Option<NodeId>,
        is_binding: bool,
        mut check_clashes: Option<&mut HashSet<Vec<u16>>>,
    ) -> PResult<()> {
        let Some(expr) = expr else {
            panic!("java.lang.NullPointerException");
        };
        match self.ast.kind(expr).clone() {
            NodeKind::Identifier(Identifier { name })
            | NodeKind::JSXIdentifier(Identifier { name }) => {
                let name = self.ast.js_str(name).utf16_units();
                if self.strict && self.reserved_words_strict_bind.contains_units(&name) {
                    let prefix = if is_binding {
                        "Binding "
                    } else {
                        "Assigning to "
                    };
                    let msg = format!("{prefix}{} in strict mode", String::from_utf16_lossy(&name));
                    self.raise_recoverable_node(expr, msg)?;
                }
                if let Some(clashes) = check_clashes
                    && !clashes.insert(name)
                {
                    self.raise_recoverable_node(expr, "Argument name clash")?;
                }
            }
            NodeKind::MemberExpression(_) => {
                if is_binding {
                    self.raise_recoverable_node(expr, "Binding member expression")?;
                }
            }
            NodeKind::ObjectPattern(op) => {
                for prop in op.properties {
                    let raw_value = self
                        .ast
                        .get::<codeql_js_ast::Property>(prop)
                        .and_then(|p| p.raw_value);
                    self.check_lval(raw_value, is_binding, check_clashes.as_deref_mut())?;
                }
            }
            NodeKind::ArrayPattern(ap) => {
                for elem in ap.raw_elements.into_iter().flatten() {
                    self.check_lval(Some(elem), is_binding, check_clashes.as_deref_mut())?;
                }
            }
            NodeKind::AssignmentPattern(ap) => {
                self.check_lval(Some(ap.left), is_binding, check_clashes)?;
            }
            NodeKind::RestElement(r) => self.check_lval(r.argument, is_binding, check_clashes)?,
            NodeKind::ParenthesizedExpression(p) => {
                self.check_lval(p.expression, is_binding, check_clashes)?;
            }
            _ => {
                let start = self.ast.node_loc(expr).start;
                let msg = if is_binding {
                    "Binding rvalue"
                } else {
                    "Assigning to rvalue"
                };
                self.raise_loc(start, msg)?;
            }
        }
        Ok(())
    }
}
