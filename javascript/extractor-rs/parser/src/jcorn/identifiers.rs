//! Identifier character classes, keywords and reserved words.
//!
//! Port of `com.semmle.jcorn.Identifiers` (Acorn's `identifier.js`).

use super::identifier_tables::{
    ASTRAL_IDENTIFIER_CODES, ASTRAL_IDENTIFIER_START_CODES, NON_ASCII_IDENTIFIER,
    NON_ASCII_IDENTIFIER_START,
};

/// Every word that occurs in a keyword or reserved-word list, so that the lists can be bit sets.
const WORDS: &[&str] = &[
    "class",
    "enum",
    "export",
    "extends",
    "implements",
    "import",
    "interface",
    "package",
    "private",
    "protected",
    "public",
    "static",
    "super",
    "const",
    "let",
    "yield",
    "eval",
    "arguments",
    "await",
    "break",
    "case",
    "catch",
    "continue",
    "debugger",
    "default",
    "do",
    "else",
    "finally",
    "for",
    "function",
    "if",
    "return",
    "switch",
    "throw",
    "try",
    "var",
    "while",
    "with",
    "null",
    "true",
    "false",
    "instanceof",
    "typeof",
    "void",
    "delete",
    "new",
    "in",
    "this",
];

/// A set of words from [`WORDS`].
///
/// Port of the `Set<String>` keyword and reserved-word sets of `com.semmle.jcorn.Parser`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct WordSet(u128);

impl WordSet {
    fn of(words: &str) -> WordSet {
        let mut set = WordSet::default();
        for w in words.split(' ') {
            set.add(w);
        }
        set
    }

    pub(crate) fn add(&mut self, word: &str) {
        if let Some(i) = WORDS.iter().position(|w| *w == word) {
            self.0 |= 1 << i;
        }
    }

    pub(crate) fn union(self, other: WordSet) -> WordSet {
        WordSet(self.0 | other.0)
    }

    pub(crate) fn contains(self, word: &str) -> bool {
        word_index(word).is_some_and(|i| self.0 & (1 << i) != 0)
    }

    /// Like [`Self::contains`] for a word given as UTF-16 code units.
    pub(crate) fn contains_units(self, word: &[u16]) -> bool {
        let mut buf = [0u8; 10];
        if !(2..=10).contains(&word.len()) {
            return false;
        }
        for (b, &u) in buf.iter_mut().zip(word) {
            if u >= 0x80 {
                return false;
            }
            *b = u as u8;
        }
        std::str::from_utf8(&buf[..word.len()]).is_ok_and(|w| self.contains(w))
    }
}

fn word_index(word: &str) -> Option<usize> {
    // Cheap rejection of most identifiers before the search.
    if !(2..=10).contains(&word.len()) || !word.bytes().all(|b| b.is_ascii_lowercase()) {
        return None;
    }
    WORDS.iter().position(|w| *w == word)
}

// Port of com.semmle.jcorn.Identifiers#reservedWords for Dialect.ECMA_7, the only dialect the
// configured ECMAScript versions use.
pub(crate) fn reserved_words() -> WordSet {
    WordSet::of("enum")
}

// Port of com.semmle.jcorn.Identifiers#reservedWords for Dialect.STRICT.
pub(crate) fn reserved_words_strict() -> WordSet {
    WordSet::of("implements interface let package private protected public static yield")
}

// Port of com.semmle.jcorn.Identifiers#reservedWords for Dialect.STRICT_BIND.
pub(crate) fn reserved_words_strict_bind() -> WordSet {
    WordSet::of("eval arguments")
}

// Port of com.semmle.jcorn.Identifiers#keywords for ECMAScript 2015 and later.
pub(crate) fn keywords() -> WordSet {
    WordSet::of(
        "break case catch continue debugger default do else finally for function if return \
         switch throw try var while with null true false instanceof typeof void delete new in \
         this const class extends export import super",
    )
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

fn in_ranges(code: i32, ranges: &[(u16, u16)]) -> bool {
    let Ok(c) = u16::try_from(code) else {
        return false;
    };
    ranges
        .binary_search_by(|&(lo, hi)| {
            if hi < c {
                std::cmp::Ordering::Less
            } else if lo > c {
                std::cmp::Ordering::Greater
            } else {
                std::cmp::Ordering::Equal
            }
        })
        .is_ok()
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
    if code <= 0xffff {
        return code >= 0xaa && in_ranges(code, NON_ASCII_IDENTIFIER_START);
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
    if code <= 0xffff {
        return code >= 0xaa && in_ranges(code, NON_ASCII_IDENTIFIER);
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
    fn word_sets() {
        let kw = keywords();
        assert!(kw.contains("class"));
        assert!(!kw.contains("let"));
        assert!(kw.contains_units(&"typeof".encode_utf16().collect::<Vec<_>>()));
        assert!(!kw.contains_units(&"typeofx".encode_utf16().collect::<Vec<_>>()));
        assert!(!reserved_words().contains("class"));
        assert!(WORDS.len() <= 128);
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
