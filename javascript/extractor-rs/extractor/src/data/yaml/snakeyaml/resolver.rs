// Derived from SnakeYAML 2.6, org/yaml/snakeyaml/resolver/Resolver.java,
// Copyright (c) 2008, SnakeYAML, licensed under the Apache License, Version 2.0; see NOTICE.

//! Port of `org.yaml.snakeyaml.resolver.Resolver` (the default implicit resolvers).

use std::sync::LazyLock;

use regex::Regex;

/// Port of `org.yaml.snakeyaml.nodes.NodeId` (without `anchor`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeKind {
    Scalar,
    Sequence,
    Mapping,
}

const BOOL: &str = "tag:yaml.org,2002:bool";
const INT: &str = "tag:yaml.org,2002:int";
const FLOAT: &str = "tag:yaml.org,2002:float";
const MERGE: &str = "tag:yaml.org,2002:merge";
const NULL: &str = "tag:yaml.org,2002:null";
const TIMESTAMP: &str = "tag:yaml.org,2002:timestamp";
const YAML: &str = "tag:yaml.org,2002:yaml";
const STR: &str = "tag:yaml.org,2002:str";
const SEQ: &str = "tag:yaml.org,2002:seq";
const MAP: &str = "tag:yaml.org,2002:map";

const BOOL_VALUES: [&str; 18] = [
    "yes", "Yes", "YES", "no", "No", "NO", "true", "True", "TRUE", "false", "False", "FALSE", "on",
    "On", "ON", "off", "Off", "OFF",
];

fn regex(pattern: &str) -> Regex {
    Regex::new(pattern).unwrap_or_else(|e| panic!("invalid resolver pattern {pattern}: {e}"))
}

static FLOAT_RE: LazyLock<Regex> = LazyLock::new(|| {
    regex(concat!(
        r"^(",
        r"[-+]?(?:[0-9][0-9_]*)\.[0-9_]*(?:[eE][-+]?[0-9]+)?",
        r"|[-+]?(?:[0-9][0-9_]*)(?:[eE][-+]?[0-9]+)",
        r"|[-+]?\.[0-9_]+(?:[eE][-+]?[0-9]+)?",
        r"|[-+]?[0-9][0-9_]*(?::[0-5]?[0-9])+\.[0-9_]*",
        r"|[-+]?\.(?:inf|Inf|INF)",
        r"|\.(?:nan|NaN|NAN)",
        r")$"
    ))
});
static INT_RE: LazyLock<Regex> = LazyLock::new(|| {
    regex(concat!(
        r"^(?:",
        r"[-+]?0b_*[0-1][0-1_]*",
        r"|[-+]?0_*[0-7][0-7_]*",
        r"|[-+]?(?:0|[1-9][0-9_]*)",
        r"|[-+]?0x_*[0-9a-fA-F][0-9a-fA-F_]*",
        r"|[-+]?[1-9][0-9_]*(?::[0-5]?[0-9])+",
        r")$"
    ))
});
static TIMESTAMP_RE: LazyLock<Regex> = LazyLock::new(|| {
    regex(concat!(
        r"^(?:[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]",
        r"|[0-9][0-9][0-9][0-9]-[0-9][0-9]?-[0-9][0-9]?(?:[Tt]|[ \t]+)[0-9][0-9]?:[0-9][0-9]:[0-9][0-9]",
        r"(?:\.[0-9]*)?(?:[ \t]*(?:Z|[-+][0-9][0-9]?(?::[0-9][0-9])?))?)$"
    ))
});

/// Port of `Resolver#resolve(NodeId, String, boolean)`; returns the tag's value.
pub fn resolve(kind: NodeKind, value: &str, implicit: bool) -> &'static str {
    // Java compares the UTF-16 length; the patterns only match ASCII, whose byte length is the
    // same.
    let is = |re: &Regex, limit: usize| value.len() <= limit && re.is_match(value);
    if kind == NodeKind::Scalar && implicit {
        // `Resolver#yamlImplicitResolvers` for the first character of a value, in registration
        // order (`yamlImplicitResolvers.get('\0')` for the empty value finds nothing), then the
        // resolvers registered without a first character (Java's `null` key, which also gets the
        // `'\0'` of `"~nN\0"`): `NULL` and then the empty value. One arm covers both `NULL`
        // resolvers, as none of the resolvers between them matches a `NULL` value.
        match value.chars().next() {
            _ if BOOL_VALUES.contains(&value) => return BOOL,
            Some('-' | '+' | '0'..='9') if is(&INT_RE, 1024) => return INT,
            Some('-' | '+' | '0'..='9' | '.') if is(&FLOAT_RE, 1024) => return FLOAT,
            _ if value == "<<" => return MERGE,
            Some('0'..='9') if is(&TIMESTAMP_RE, 50) => return TIMESTAMP,
            _ if matches!(value, "!" | "&" | "*") => return YAML,
            _ if matches!(value, "" | " " | "~" | "null" | "Null" | "NULL") => return NULL,
            _ => {}
        }
    }
    match kind {
        NodeKind::Scalar => STR,
        NodeKind::Sequence => SEQ,
        NodeKind::Mapping => MAP,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_like_snakeyaml() {
        let scalar = |v| resolve(NodeKind::Scalar, v, true);
        assert_eq!(scalar("yes"), BOOL);
        assert_eq!(scalar("no"), BOOL);
        assert_eq!(scalar("null"), NULL);
        assert_eq!(scalar(""), NULL);
        assert_eq!(scalar(" "), NULL);
        assert_eq!(scalar("~"), NULL);
        assert_eq!(scalar("0o17"), STR);
        assert_eq!(scalar("017"), INT);
        assert_eq!(scalar("1_000"), INT);
        assert_eq!(scalar("1:30"), INT);
        assert_eq!(scalar("1e3"), FLOAT);
        assert_eq!(scalar(".inf"), FLOAT);
        assert_eq!(scalar("2001-12-14"), TIMESTAMP);
        assert_eq!(scalar("2001-12-14t21:59:43.10-05:00"), TIMESTAMP);
        assert_eq!(scalar("<<"), MERGE);
        assert_eq!(scalar("12\n"), STR);
        assert_eq!(scalar("yes, please"), STR);
        assert_eq!(resolve(NodeKind::Scalar, "true", false), STR);
        assert_eq!(resolve(NodeKind::Sequence, "", true), SEQ);
        assert_eq!(resolve(NodeKind::Mapping, "", false), MAP);
    }
}
