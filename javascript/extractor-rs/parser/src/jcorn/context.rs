//! Token contexts, used to tell regular expressions from divisions.
//!
//! Port of the `tokencontext.js` part of `com.semmle.jcorn.Parser` and the `updateContext` methods
//! of `com.semmle.jcorn.TokenType`.

use super::token_type::TokenType;
use super::{Parser, input};

/// Port of `com.semmle.jcorn.Parser.TokContext`; the JSX contexts are those of
/// `com.semmle.jcorn.jsx.JSXParser`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TokContext {
    BStat,
    BExpr,
    BTmpl,
    PStat,
    PExpr,
    QTmpl,
    FExpr,
    // Pushed by the JSX layer once it is ported.
    #[allow(dead_code)]
    /// `JSXParser.j_oTag`
    JOTag,
    #[allow(dead_code)]
    /// `JSXParser.j_cTag`
    JCTag,
    #[allow(dead_code)]
    /// `JSXParser.j_expr`
    JExpr,
}

impl TokContext {
    /// Java `TokContext.isExpr`.
    pub(crate) fn is_expr(self) -> bool {
        matches!(
            self,
            TokContext::BExpr
                | TokContext::BTmpl
                | TokContext::PExpr
                | TokContext::QTmpl
                | TokContext::FExpr
                | TokContext::JExpr
        )
    }

    /// Java `TokContext.preserveSpace`.
    pub(crate) fn preserve_space(self) -> bool {
        matches!(self, TokContext::QTmpl | TokContext::JExpr)
    }
}

impl Parser {
    /// Java `context.peek()`; the stack is never empty in Java either (`EmptyStackException`).
    pub(crate) fn cur_context(&self) -> Option<TokContext> {
        self.context.last().copied()
    }

    /// Port of com.semmle.jcorn.Parser#braceIsBlock.
    pub(crate) fn brace_is_block(&self, prev_type: TokenType) -> bool {
        use TokenType as T;
        if prev_type == T::Colon {
            let parent = self.cur_context();
            if let Some(parent @ (TokContext::BStat | TokContext::BExpr)) = parent {
                return !parent.is_expr();
            }
        }
        if prev_type == T::Return {
            return input::contains_line_break(self.input.slice(self.last_tok_end, self.start));
        }
        if matches!(prev_type, T::Else | T::Semi | T::Eof | T::ParenR) {
            return true;
        }
        if prev_type == T::BraceL {
            return self.cur_context() == Some(TokContext::BStat);
        }
        !self.expr_allowed
    }

    /// Port of com.semmle.jcorn.Parser#updateContext.
    pub(crate) fn base_update_context(&mut self, prev_type: TokenType) {
        let ty = self.ty;
        if ty.keyword().is_some() && prev_type == TokenType::Dot {
            self.expr_allowed = false;
        } else {
            self.token_type_update_context(ty, prev_type);
        }
    }

    /// Port of com.semmle.jcorn.TokenType#updateContext and its overrides.
    pub(crate) fn token_type_update_context(&mut self, ty: TokenType, prev_type: TokenType) {
        use TokenType as T;
        match ty {
            T::BraceL => {
                let ctx = if self.brace_is_block(prev_type) {
                    TokContext::BStat
                } else {
                    TokContext::BExpr
                };
                self.context.push(ctx);
                self.expr_allowed = true;
            }
            T::BraceR | T::ParenR => self.update_paren_brace_r_context(),
            T::ParenL => {
                let statement_parens = matches!(prev_type, T::If | T::For | T::With | T::While);
                self.context.push(if statement_parens {
                    TokContext::PStat
                } else {
                    TokContext::PExpr
                });
                self.expr_allowed = true;
            }
            T::BackQuote => {
                if self.cur_context() == Some(TokContext::QTmpl) {
                    self.context.pop();
                } else {
                    self.context.push(TokContext::QTmpl);
                }
                self.expr_allowed = false;
            }
            T::DollarBraceL => {
                self.context.push(TokContext::BTmpl);
                self.expr_allowed = true;
            }
            T::IncDec => {
                // exprAllowed stays unchanged
            }
            T::Function => {
                if prev_type.before_expr()
                    && prev_type != T::Semi
                    && prev_type != T::Else
                    && !((prev_type == T::Colon || prev_type == T::BraceL)
                        && self.cur_context() == Some(TokContext::BStat))
                {
                    self.context.push(TokContext::FExpr);
                }
                self.expr_allowed = false;
            }
            T::JsxTagStart | T::JsxTagEnd => self.jsx_token_update_context(ty, prev_type),
            _ => self.expr_allowed = ty.before_expr(),
        }
    }

    /// Port of com.semmle.jcorn.TokenType#updateParenBraceRContext.
    fn update_paren_brace_r_context(&mut self) {
        if self.context.len() == 1 {
            self.expr_allowed = true;
            return;
        }
        let out = self.context.pop();
        if out == Some(TokContext::BStat) && self.cur_context() == Some(TokContext::FExpr) {
            self.context.pop();
            self.expr_allowed = false;
        } else if out == Some(TokContext::BTmpl) {
            self.expr_allowed = true;
        } else {
            self.expr_allowed = !out.is_some_and(TokContext::is_expr);
        }
    }
}
