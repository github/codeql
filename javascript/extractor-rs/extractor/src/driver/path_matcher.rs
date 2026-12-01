//! Ant-style path patterns. Port of `com.semmle.util.files.PathMatcher` in its default `Ant` mode,
//! as `com.semmle.js.extractor.Main` uses it for `--include` and `--exclude`.

use regex::Regex;

/// Matches paths against a set of ant-like patterns: `**` matches any characters, `*` any
/// characters except `/`, `?` one character except `/`, and a trailing `/` stands for `/**`.
#[derive(Debug, Clone)]
pub struct PathMatcher {
    regex: Option<Regex>,
    /// The patterns as Java prints them, and the regular expression they make, for `Display`.
    original: String,
    regex_text: String,
}

impl PathMatcher {
    /// Port of `new PathMatcher(Iterable<String>)`.
    pub fn new<'p>(patterns: impl IntoIterator<Item = &'p str>) -> Self {
        let mut b = String::new();
        let mut original = Vec::new();
        for pattern in patterns {
            if !b.is_empty() {
                b.push('|');
            }
            to_regex(&mut b, pattern);
            original.push(pattern);
        }
        PathMatcher::compile(format!("[{}]", original.join(", ")), b)
    }

    /// Port of `new PathMatcher(String)`.
    pub fn single(pattern: &str) -> Self {
        let mut b = String::new();
        to_regex(&mut b, pattern);
        PathMatcher::compile(pattern.to_owned(), b)
    }

    fn compile(original: String, regex_text: String) -> Self {
        PathMatcher {
            // Java's syntax errors (e.g. a pattern with an unbalanced `|` group) would throw when
            // the matcher is made; matching nothing is the closest safe behaviour.
            regex: Regex::new(&format!("^(?:{regex_text})$")).ok(),
            original,
            regex_text,
        }
    }

    /// Port of `PathMatcher#matches`: `\` counts as `/`, and a trailing `/` is ignored.
    pub fn matches(&self, path: &str) -> bool {
        let path = path.replace('\\', "/");
        let path = path.strip_suffix('/').unwrap_or(&path);
        self.regex.as_ref().is_some_and(|r| r.is_match(path))
    }
}

impl std::fmt::Display for PathMatcher {
    /// Port of `PathMatcher#toString`.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Matches {} [{}]", self.original, self.regex_text)
    }
}

/// Port of `PathMatcher#toRegex` in `Ant` mode.
fn to_regex(b: &mut String, pattern: &str) {
    if pattern.is_empty() {
        return;
    }
    let mut pattern = pattern.replace('\\', "/");
    while pattern.contains("//") {
        pattern = pattern.replace("//", "/");
    }
    if pattern.ends_with('/') {
        pattern.push_str("**");
    }
    let chars: Vec<char> = pattern.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '*' && chars.get(i + 1) == Some(&'*') && chars.get(i + 2) == Some(&'/') {
            b.push_str("(?:^|.*/)");
            i += 3;
        } else if c == '*' && chars.get(i + 1) == Some(&'*') {
            b.push_str(".*");
            i += 2;
        } else if c == '*' {
            b.push_str("[^/]*");
            i += 1;
        } else if c == '?' {
            b.push_str("[^/]");
            i += 1;
        } else {
            // Java `StringUtil#escapeStringLiteralForRegexp`, which leaves `|` (alternation)
            // and the other characters as they are.
            if "(){}[].^$+\\".contains(c) {
                b.push('\\');
            }
            b.push(c);
            i += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_ant_patterns() {
        let m = PathMatcher::new(["**/*.js", "/a/b/", "/c/?.ts", "**/.babelrc*.json"]);
        assert!(m.matches("/x/y/z.js"));
        assert!(m.matches("z.js"));
        assert!(!m.matches("/x/y/z.jsx"));
        assert!(m.matches("/a/b/c/d.txt") && m.matches("\\a\\b\\c"));
        // `a/b/` is `a/b/**`, and a trailing `/` of the path is ignored.
        assert!(!m.matches("/a/b/"));
        assert!(m.matches("/c/x.ts") && !m.matches("/c/xy.ts") && !m.matches("/c//x.ts"));
        assert!(m.matches("/p/.babelrc.json") && !m.matches("/p/babelrc.json"));
        // Regex metacharacters are literal.
        assert!(PathMatcher::new(["/a+b/(c)"]).matches("/a+b/(c)"));
        assert!(!PathMatcher::new(["/a+b"]).matches("/aab"));
        // Java does not escape `|`.
        assert!(PathMatcher::new(["/a|/b"]).matches("/b"));
        assert_eq!(
            PathMatcher::single("**/package.json").to_string(),
            r"Matches **/package.json [(?:^|.*/)package\.json]"
        );
        assert_eq!(
            PathMatcher::new(["/x/", "*.js"]).to_string(),
            r"Matches [/x/, *.js] [/x/.*|[^/]*\.js]"
        );
        assert!(!PathMatcher::new(Vec::<&str>::new()).matches("/a"));
        assert!(PathMatcher::new(Vec::<&str>::new()).matches(""));
    }
}
