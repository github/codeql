// Derived from SnakeYAML 2.6, org/yaml/snakeyaml/scanner/Constant.java and reader/StreamReader.java (isPrintable),
// Copyright (c) 2008, SnakeYAML, licensed under the Apache License, Version 2.0; see NOTICE.

//! Character classes (port of `org.yaml.snakeyaml.scanner.Constant`) and the few `java.lang`
//! character and number routines whose exact semantics the scanner depends on.

use codeql_js_java::number::parse_int;

use super::error::YamlError;

/// Port of `org.yaml.snakeyaml.scanner.Constant`: a set of characters.
#[derive(Clone, Copy)]
pub(super) struct Constant(&'static str);

const ALPHA_S: &str = "abcdefghijklmnopqrstuvwxyz0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ-_";

pub(super) const LINEBR: Constant = Constant("\n\u{85}\u{2028}\u{2029}");
pub(super) const NULL_OR_LINEBR: Constant = Constant("\0\r\n\u{85}\u{2028}\u{2029}");
pub(super) const NULL_BL_LINEBR: Constant = Constant(" \0\r\n\u{85}\u{2028}\u{2029}");
pub(super) const NULL_BL_T_LINEBR: Constant = Constant("\t \0\r\n\u{85}\u{2028}\u{2029}");
pub(super) const ALPHA: Constant = Constant(ALPHA_S);
pub(super) const URI_CHARS: Constant = Constant(
    "abcdefghijklmnopqrstuvwxyz0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ-_-;/?:@&=+$,_.!~*'()[]%",
);

impl Constant {
    pub(super) fn has(self, c: char) -> bool {
        self.0.contains(c)
    }

    pub(super) fn has_no(self, c: char) -> bool {
        !self.has(c)
    }

    pub(super) fn has_or(self, c: char, additional: &str) -> bool {
        self.has(c) || additional.contains(c)
    }

    pub(super) fn has_no_or(self, c: char, additional: &str) -> bool {
        !self.has_or(c, additional)
    }
}

/// Port of `org.yaml.snakeyaml.reader.StreamReader#isPrintable(int)`.
pub(super) fn is_printable(c: char) -> bool {
    matches!(c, '\u{20}'..='\u{7E}' | '\t' | '\n' | '\r' | '\u{85}' | '\u{A0}'..='\u{D7FF}' | '\u{E000}'..='\u{FFFD}' | '\u{10000}'..='\u{10FFFF}')
}

/// `Integer.parseInt(s, radix)`, failing with Java's `NumberFormatException`.
pub(super) fn java_parse_int(s: &str, radix: u32) -> Result<i32, YamlError> {
    parse_int(&s.encode_utf16().collect::<Vec<_>>(), radix).ok_or_else(|| {
        let message = if radix == 10 {
            format!("For input string: \"{s}\"")
        } else {
            format!("For input string: \"{s}\" under radix {radix}")
        };
        YamlError::other("java.lang.NumberFormatException", message)
    })
}
