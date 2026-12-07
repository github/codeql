//! Identifier character classes, keywords and reserved words.
//!
//! Port of `com.semmle.jcorn.Identifiers` (Acorn's `identifier.js`).

use codeql_js_java::chars::in_table;

use super::identifier_tables::{
    ASTRAL_IDENTIFIER_CODES, ASTRAL_IDENTIFIER_START_CODES, NON_ASCII_IDENTIFIER_CONT,
    NON_ASCII_IDENTIFIER_START,
};
use super::token_type::TokenType;

/// `word` as a string if it consists of 2 to 10 lowercase ASCII letters, as every keyword and
/// reserved word does.
fn short_word<'a>(word: &[u16], buf: &'a mut [u8; 10]) -> Option<&'a str> {
    if !(2..=10).contains(&word.len()) {
        return None;
    }
    for (b, &u) in buf.iter_mut().zip(word) {
        *b = u8::try_from(u).ok().filter(u8::is_ascii_lowercase)?;
    }
    std::str::from_utf8(&buf[..word.len()]).ok()
}

fn is_one_of(word: &[u16], words: &str) -> bool {
    short_word(word, &mut [0; 10]).is_some_and(|w| words.split(' ').any(|x| x == w))
}

/// The token type of a keyword.
///
/// Port of com.semmle.jcorn.Identifiers#keywords for ECMAScript 2015 and later, which are the
/// words of `TokenType.keywords` other than `#`.
pub(crate) fn keyword(word: &[u16]) -> Option<TokenType> {
    short_word(word, &mut [0; 10]).and_then(TokenType::keyword_type)
}

// Port of com.semmle.jcorn.Identifiers#reservedWords for Dialect.ECMA_7, the only dialect the
// configured ECMAScript versions use, with the `await` that com.semmle.jcorn.Parser#Parser adds
// in modules.
pub(crate) fn is_reserved(word: &[u16], in_module: bool) -> bool {
    is_one_of(word, "enum") || (in_module && is_one_of(word, "await"))
}

// The reserved words plus com.semmle.jcorn.Identifiers#reservedWords for Dialect.STRICT.
pub(crate) fn is_reserved_strict(word: &[u16], in_module: bool) -> bool {
    is_reserved(word, in_module)
        || is_one_of(
            word,
            "implements interface let package private protected public static yield",
        )
}

// The strict reserved words plus com.semmle.jcorn.Identifiers#reservedWords for
// Dialect.STRICT_BIND.
pub(crate) fn is_reserved_strict_bind(word: &[u16], in_module: bool) -> bool {
    is_reserved_strict(word, in_module) || is_one_of(word, "eval arguments")
}

// Port of com.semmle.jcorn.Identifiers#isInAstralSet.
fn is_in_astral_set(code: i32, set: &[u32]) -> bool {
    let mut pos: i64 = 0x10000;
    let code = i64::from(code);
    for pair in set.as_chunks::<2>().0 {
        pos += i64::from(pair[0]);
        if pos > code {
            return false;
        }
        pos += i64::from(pair[1]);
        if pos >= code {
            return true;
        }
    }
    false
}

/// Whether the code point (or `-1` for the end of the input) starts an identifier.
///
/// Port of com.semmle.jcorn.Identifiers#isIdentifierStart.
pub(crate) fn is_identifier_start(code: i32, astral: bool) -> bool {
    if code < 65 {
        return code == 36;
    }
    if code < 91 {
        return true;
    }
    if code < 97 {
        return code == 95;
    }
    if code < 123 {
        return true;
    }
    if let Ok(c) = u16::try_from(code) {
        return c >= 0xaa && in_table(NON_ASCII_IDENTIFIER_START, c);
    }
    if !astral {
        return false;
    }
    is_in_astral_set(code, ASTRAL_IDENTIFIER_START_CODES)
}

/// Port of com.semmle.jcorn.Identifiers#isIdentifierChar.
pub(crate) fn is_identifier_char(code: i32, astral: bool) -> bool {
    if code < 48 {
        return code == 36;
    }
    if code < 58 {
        return true;
    }
    if code < 65 {
        return false;
    }
    if code < 91 {
        return true;
    }
    if code < 97 {
        return code == 95;
    }
    if code < 123 {
        return true;
    }
    if let Ok(c) = u16::try_from(code) {
        return c >= 0xaa
            && (in_table(NON_ASCII_IDENTIFIER_START, c) || in_table(NON_ASCII_IDENTIFIER_CONT, c));
    }
    if !astral {
        return false;
    }
    is_in_astral_set(code, ASTRAL_IDENTIFIER_START_CODES)
        || is_in_astral_set(code, ASTRAL_IDENTIFIER_CODES)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn word_lists() {
        let units = |w: &str| w.encode_utf16().collect::<Vec<_>>();
        // The keywords of com.semmle.jcorn.Identifiers for ECMAScript 2015 and later.
        let keywords = "break case catch continue debugger default do else finally for function \
                        if return switch throw try var while with null true false instanceof \
                        typeof void delete new in this const class extends export import super";
        for w in keywords.split_whitespace() {
            assert_eq!(keyword(&units(w)).and_then(TokenType::keyword), Some(w));
        }
        for w in [
            "#", "let", "yield", "await", "enum", "static", "typeofx", "Class", "ifé",
        ] {
            assert_eq!(keyword(&units(w)), None, "{w}");
        }
        assert!(!is_reserved(&units("await"), false));
        assert!(is_reserved_strict_bind(&units("await"), true));
        assert!(is_reserved_strict_bind(&units("static"), false));
        assert!(!is_reserved_strict(&units("eval"), false));
    }

    #[test]
    fn identifier_chars() {
        assert!(is_identifier_start('$' as i32, false));
        assert!(!is_identifier_start('1' as i32, false));
        assert!(is_identifier_char('1' as i32, false));
        assert!(!is_identifier_start(-1, true));
        assert!(is_identifier_start(0xe9, true));
        assert!(!is_identifier_start(0x300, true));
        assert!(is_identifier_char(0x300, true));
        assert!(is_identifier_start(0x10000, true));
        assert!(!is_identifier_start(0x10000, false));
        assert!(!is_identifier_start(0xd800, true));
        assert!(is_identifier_char(0x200c, true));
    }
}
