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

fn regex(pattern: &str) -> Regex {
    Regex::new(pattern).unwrap_or_else(|e| panic!("invalid resolver pattern {pattern}: {e}"))
}

static BOOL_RE: LazyLock<Regex> = LazyLock::new(|| {
    regex("^(?:yes|Yes|YES|no|No|NO|true|True|TRUE|false|False|FALSE|on|On|ON|off|Off|OFF)$")
});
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
static MERGE_RE: LazyLock<Regex> = LazyLock::new(|| regex("^(?:<<)$"));
static NULL_RE: LazyLock<Regex> = LazyLock::new(|| regex("^(?:~|null|Null|NULL| )$"));
static EMPTY_RE: LazyLock<Regex> = LazyLock::new(|| regex("^$"));
static TIMESTAMP_RE: LazyLock<Regex> = LazyLock::new(|| {
    regex(concat!(
        r"^(?:[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]",
        r"|[0-9][0-9][0-9][0-9]-[0-9][0-9]?-[0-9][0-9]?(?:[Tt]|[ \t]+)[0-9][0-9]?:[0-9][0-9]:[0-9][0-9]",
        r"(?:\.[0-9]*)?(?:[ \t]*(?:Z|[-+][0-9][0-9]?(?::[0-9][0-9])?))?)$"
    ))
});
static YAML_RE: LazyLock<Regex> = LazyLock::new(|| regex(r"^(?:!|&|\*)$"));

/// An implicit resolver: tag, pattern and maximal value length in UTF-16 units.
type ResolverTuple = (&'static str, &'static LazyLock<Regex>, usize);

/// `Resolver#yamlImplicitResolvers` for the first character of a value, in registration order.
fn resolvers_for(first: char) -> &'static [ResolverTuple] {
    const BOOL_R: ResolverTuple = (BOOL, &BOOL_RE, 10);
    const INT_R: ResolverTuple = (INT, &INT_RE, 1024);
    const FLOAT_R: ResolverTuple = (FLOAT, &FLOAT_RE, 1024);
    const MERGE_R: ResolverTuple = (MERGE, &MERGE_RE, 10);
    const NULL_R: ResolverTuple = (NULL, &NULL_RE, 10);
    const TIMESTAMP_R: ResolverTuple = (TIMESTAMP, &TIMESTAMP_RE, 50);
    const YAML_R: ResolverTuple = (YAML, &YAML_RE, 10);
    match first {
        'y' | 'Y' | 't' | 'T' | 'f' | 'F' | 'o' | 'O' => &[BOOL_R],
        'n' | 'N' => &[BOOL_R, NULL_R],
        '-' | '+' => &[INT_R, FLOAT_R],
        '0'..='9' => &[INT_R, FLOAT_R, TIMESTAMP_R],
        '.' => &[FLOAT_R],
        '<' => &[MERGE_R],
        '~' => &[NULL_R],
        '!' | '&' | '*' => &[YAML_R],
        _ => &[],
    }
}

/// The resolvers registered without a first character (Java's `null` key, which also gets the
/// `'\0'` of `"~nN\0"`).
const NULL_KEY_RESOLVERS: [ResolverTuple; 2] = [(NULL, &NULL_RE, 10), (NULL, &EMPTY_RE, 10)];

/// Port of `Resolver#resolve(NodeId, String, boolean)`; returns the tag's value.
pub fn resolve(kind: NodeKind, value: &str, implicit: bool) -> &'static str {
    if kind == NodeKind::Scalar && implicit {
        // `yamlImplicitResolvers.get('\0')` for the empty value finds nothing.
        let first = value.chars().next().map_or(&[][..], resolvers_for);
        // Java compares the UTF-16 length; the patterns only match ASCII, whose byte length is
        // the same.
        for (tag, regexp, limit) in first.iter().chain(&NULL_KEY_RESOLVERS) {
            if value.len() <= *limit && regexp.is_match(value) {
                return tag;
            }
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
