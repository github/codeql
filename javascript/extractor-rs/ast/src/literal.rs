//! Literal values and the token types literals carry.

use crate::JsStr;

/// The jcorn token type of a [`crate::Literal`].
///
/// Literals only ever carry these token types (jcorn `TokenType` and `JSXParser.jsxText`); the parser
/// crate owns the full jcorn token type set.
///
/// Port of the literal subset of `com.semmle.jcorn.TokenType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LiteralKind {
    Num,
    Bigint,
    Regexp,
    String,
    Null,
    True,
    False,
    JsxText,
}

impl LiteralKind {
    /// The jcorn `TokenType.label`.
    pub fn label(self) -> &'static str {
        match self {
            LiteralKind::Num => "num",
            LiteralKind::Bigint => "bigint",
            LiteralKind::Regexp => "regexp",
            LiteralKind::String => "string",
            LiteralKind::Null => "null",
            LiteralKind::True => "true",
            LiteralKind::False => "false",
            LiteralKind::JsxText => "jsxText",
        }
    }
}

/// The value of a [`crate::Literal`], with the Java runtime type it has in the Java extractor.
#[derive(Clone, Copy, Debug)]
pub enum LiteralValue {
    Null,
    Boolean(bool),
    Long(i64),
    Double(f64),
    String(JsStr),
}

impl LiteralValue {
    /// Applies the `Literal` constructor's normalisation: integral doubles in the `long` range become
    /// longs.
    ///
    /// Port of com.semmle.js.ast.Literal#Literal.
    #[must_use]
    pub fn normalize(self) -> Self {
        match self {
            // `d % 1 == 0` is false for NaN and infinities; the range check uses the doubles nearest to
            // Long.MIN_VALUE/MAX_VALUE, and Java's double-to-long cast saturates like Rust's `as`.
            #[allow(clippy::float_cmp, clippy::cast_precision_loss)]
            LiteralValue::Double(d)
                if d >= i64::MIN as f64 && d <= i64::MAX as f64 && d % 1.0 == 0.0 =>
            {
                LiteralValue::Long(d as i64)
            }
            v => v,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_converts_integral_doubles() {
        let long = |d: f64| match LiteralValue::Double(d).normalize() {
            LiteralValue::Long(l) => Some(l),
            _ => None,
        };
        assert_eq!(long(3.0), Some(3));
        assert_eq!(long(-0.0), Some(0));
        assert_eq!(long(0.5), None);
        // 2^63 is the double nearest to Long.MAX_VALUE, so Java accepts it and saturates.
        assert_eq!(long(9.223_372_036_854_776e18), Some(i64::MAX));
        assert_eq!(long(1e19), None);
        assert_eq!(long(f64::INFINITY), None);
        assert_eq!(long(f64::NAN), None);
    }
}
