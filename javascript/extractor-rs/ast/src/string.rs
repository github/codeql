//! Java string values.

use std::borrow::Cow;
use std::fmt;

/// A Java `String` value: UTF-16 code units that may include unpaired surrogates (for example the
/// value of the string literal `"\uD800"`).
///
/// Well-formed values are always represented as `Str`, so equality compares the UTF-16 contents.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum JavaString<'a> {
    Str(Cow<'a, str>),
    /// UTF-16 code units containing at least one unpaired surrogate.
    Utf16(Cow<'a, [u16]>),
}

impl JavaString<'_> {
    /// The string with the given UTF-16 code units.
    pub fn from_utf16(units: &[u16]) -> JavaString<'static> {
        match String::from_utf16(units) {
            Ok(s) => JavaString::Str(Cow::Owned(s)),
            Err(_) => JavaString::Utf16(Cow::Owned(units.to_vec())),
        }
    }

    /// The string with unpaired surrogates replaced by U+FFFD, as the TRAP writer's UTF-8 encoder
    /// does in Java.
    pub fn to_string_lossy(&self) -> Cow<'_, str> {
        match self {
            JavaString::Str(s) => Cow::Borrowed(s),
            JavaString::Utf16(units) => Cow::Owned(String::from_utf16_lossy(units)),
        }
    }

    /// The well-formed string, if it has no unpaired surrogates.
    pub fn as_str(&self) -> Option<&str> {
        match self {
            JavaString::Str(s) => Some(s),
            JavaString::Utf16(_) => None,
        }
    }

    /// The UTF-16 code units (Java `String#charAt` units).
    pub fn utf16_units(&self) -> Vec<u16> {
        match self {
            JavaString::Str(s) => s.encode_utf16().collect(),
            JavaString::Utf16(units) => units.to_vec(),
        }
    }

    /// The length in UTF-16 code units (Java `String#length`).
    pub fn utf16_len(&self) -> usize {
        match self {
            JavaString::Str(s) => s.encode_utf16().count(),
            JavaString::Utf16(units) => units.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        match self {
            JavaString::Str(s) => s.is_empty(),
            JavaString::Utf16(units) => units.is_empty(),
        }
    }

    /// Java `this + other`; adjacent surrogate halves join into a pair.
    pub fn concat(&self, other: &JavaString<'_>) -> JavaString<'static> {
        match (self, other) {
            (JavaString::Str(a), JavaString::Str(b)) => {
                JavaString::Str(Cow::Owned([&**a, &**b].concat()))
            }
            _ => JavaString::from_utf16(&[self.utf16_units(), other.utf16_units()].concat()),
        }
    }

    pub fn into_owned(self) -> JavaString<'static> {
        match self {
            JavaString::Str(s) => JavaString::Str(Cow::Owned(s.into_owned())),
            JavaString::Utf16(units) => JavaString::Utf16(Cow::Owned(units.into_owned())),
        }
    }
}

impl<'a> From<&'a str> for JavaString<'a> {
    fn from(s: &'a str) -> Self {
        JavaString::Str(Cow::Borrowed(s))
    }
}

impl From<String> for JavaString<'_> {
    fn from(s: String) -> Self {
        JavaString::Str(Cow::Owned(s))
    }
}

impl PartialEq<str> for JavaString<'_> {
    fn eq(&self, other: &str) -> bool {
        self.as_str() == Some(other)
    }
}

impl PartialEq<&str> for JavaString<'_> {
    fn eq(&self, other: &&str) -> bool {
        self.as_str() == Some(*other)
    }
}

/// Displays the lossy string.
impl fmt::Display for JavaString<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_string_lossy())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn concat_joins_surrogate_halves() {
        let high = JavaString::from_utf16(&[0xD83D]);
        let low = JavaString::from_utf16(&[0xDE00]);
        assert!(high.as_str().is_none());
        assert_eq!(high.concat(&low), "😀");
        assert_eq!(
            high.concat(&JavaString::from("x")).utf16_units(),
            [0xD83D, 0x78]
        );
        assert_eq!(JavaString::from("a").concat(&JavaString::from("b")), "ab");
        assert_ne!(high, low);
        assert_eq!(high.utf16_len(), 1);
        assert_eq!(high.to_string_lossy(), "\u{FFFD}");
    }
}
