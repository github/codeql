//! Project-layout files, used as path transformers via `CODEQL_PATH_TRANSFORMER`.
//!
//! Port of `com.semmle.util.projectstructure.ProjectLayout` (only what path transformation and
//! the extractor's file filters need: parsing, `artificialPath` and `includeFile`).

use std::collections::HashMap;
use std::fmt;

/// A parsed project-layout file.
///
/// A project-layout optionally starts with `@name`, followed by include/exclude patterns kept as
/// untransformed paths, followed by sections `#virtual-path` each with include patterns (`path`)
/// and exclude patterns (`-path`).
#[derive(Debug, Clone)]
pub struct ProjectLayout {
    project: Option<String>,
    /// Sections in file order; the first one (virtual path "") holds patterns before any `#`.
    sections: Vec<Section>,
}

/// An error in a project-layout file (Java: `UserError`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LayoutError(pub String);

impl fmt::Display for LayoutError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for LayoutError {}

impl ProjectLayout {
    /// Parses the text of a project-layout file; `source` names the file in error messages.
    ///
    /// Port of `ProjectLayout(File)`.
    pub fn parse(text: &str, source: Option<&str>) -> Result<Self, LayoutError> {
        Self::from_lines(lines(text), source)
    }

    /// Parses the lines of a project-layout; `source` names the file in error messages.
    ///
    /// Port of `ProjectLayout(String[] lines, String source)`.
    pub fn from_lines<'a>(
        lines: impl IntoIterator<Item = &'a str>,
        source: Option<&str>,
    ) -> Result<Self, LayoutError> {
        let mut layout = ProjectLayout {
            project: None,
            sections: vec![Section::new(String::new())],
        };
        let mut virtual_path = String::new();
        for (num, line) in lines.into_iter().enumerate() {
            let num = num + 1;
            let line = java_trim(line);
            let Some(first) = line.chars().next() else {
                continue;
            };
            match first {
                '@' => {
                    if layout.project.is_some() {
                        return Err(error("Only one project name is allowed", source, num));
                    }
                    layout.project = Some(tail(line).to_owned());
                }
                '#' => {
                    tail(line).clone_into(&mut virtual_path);
                    if layout
                        .sections
                        .iter()
                        .any(|s| s.virtual_path == virtual_path)
                    {
                        return Err(error(
                            &format!("Duplicate virtual path prefix {virtual_path}"),
                            source,
                            num,
                        ));
                    }
                    layout.sections.push(Section::new(virtual_path.clone()));
                }
                '-' => {
                    let rewrite = Rewrite::exclude(tail(line), source, num)?;
                    layout.current_section().add(rewrite);
                }
                _ => {
                    let rewrite = Rewrite::include(line, &virtual_path, source, num)?;
                    layout.current_section().add(rewrite);
                }
            }
        }
        Ok(layout)
    }

    fn current_section(&mut self) -> &mut Section {
        self.sections
            .last_mut()
            .expect("a project layout always has an initial section")
    }

    /// The project name given by an `@name` line, if any.
    pub fn project_name(&self) -> Option<&str> {
        self.project.as_deref()
    }

    /// Maps a path (with a leading `/`) to its artificial path, or `None` if it is excluded.
    ///
    /// Port of `ProjectLayout#artificialPath`.
    pub fn artificial_path(&self, path: &str) -> Option<String> {
        if !path.is_empty() && !path.starts_with('/') {
            return None;
        }
        let prefixes = prefixes(path);
        self.sections
            .iter()
            .find_map(|section| section.best_match(&prefixes)?.rewrite(path))
    }

    /// Whether a path (with a leading `/`) is mapped to some location, i.e. not excluded.
    ///
    /// Port of `ProjectLayout#includeFile`.
    pub fn include_file(&self, path: &str) -> bool {
        self.artificial_path(path).is_some()
    }
}

/// Port of `ProjectLayout.Section`.
#[derive(Debug, Clone)]
struct Section {
    virtual_path: String,
    simple_rewrites: HashMap<String, Rewrite>,
    complex_rewrites: Vec<Rewrite>,
}

impl Section {
    fn new(virtual_path: String) -> Self {
        Section {
            virtual_path,
            simple_rewrites: HashMap::new(),
            complex_rewrites: Vec::new(),
        }
    }

    fn add(&mut self, mut rewrite: Rewrite) {
        // Java: the number of rewrites so far, which does not grow when a simple rewrite replaces
        // one for the same prefix.
        rewrite.index = self.simple_rewrites.len() + self.complex_rewrites.len();
        match rewrite.simple.clone() {
            Some(prefix) => {
                self.simple_rewrites.insert(prefix, rewrite);
            }
            None => self.complex_rewrites.push(rewrite),
        }
    }

    fn best_match(&self, prefixes: &[&str]) -> Option<&Rewrite> {
        let mut best: Option<&Rewrite> = None;
        for prefix in prefixes {
            if let Some(m) = self.simple_rewrites.get(*prefix)
                && best.is_none_or(|b| b.index < m.index)
            {
                best = Some(m);
            }
        }
        // Last matching complex rewrite wins.
        if let Some(rewrite) = self
            .complex_rewrites
            .iter()
            .rev()
            .find(|r| r.pattern.matches(prefixes[0]).is_some())
            && best.is_none_or(|b| b.index < rewrite.index)
        {
            best = Some(rewrite);
        }
        best
    }
}

/// Port of `ProjectLayout.Section#prefixes`: the path itself, each of its ancestors and `/`.
fn prefixes(path: &str) -> Vec<&str> {
    let mut result = vec![path];
    let mut i = path.len();
    while i > 1 {
        // Java: `path.lastIndexOf('/', i - 1)`, which yields -1 (and then index 0 after the
        // substring call fails... it cannot, since paths start with '/') when there is no slash.
        match path[..i].rfind('/') {
            Some(j) => {
                i = j;
                result.push(&path[..i]);
            }
            None => break,
        }
    }
    result.push("/");
    result
}

/// One include or exclude line. Port of `ProjectLayout.Rewrite`.
#[derive(Debug, Clone)]
struct Rewrite {
    index: usize,
    pattern: Pattern,
    /// `None` for excludes.
    virtual_path: Option<String>,
    simple: Option<String>,
}

impl Rewrite {
    fn exclude(exclude: &str, source: Option<&str>, line: usize) -> Result<Self, LayoutError> {
        let mut exclude = with_leading_slash(exclude);
        if exclude.contains("//") {
            return Err(error("Illegal '//' in exclude path", source, line));
        }
        if illegal_stars(&exclude) {
            return Err(error("Illegal use of '**' in exclude path", source, line));
        }
        if exclude.ends_with('/') {
            exclude.pop();
        }
        Ok(Rewrite {
            index: 0,
            pattern: Pattern::compile(&exclude),
            virtual_path: None,
            simple: simple_prefix(&exclude),
        })
    }

    fn include(
        include: &str,
        virtual_path: &str,
        source: Option<&str>,
        line: usize,
    ) -> Result<Self, LayoutError> {
        let include = with_leading_slash(include);
        if include.find("//") != include.rfind("//") {
            return Err(error("More than one '//' in include path", source, line));
        }
        if illegal_stars(&include) {
            return Err(error("Illegal use of '**' in include path", source, line));
        }
        let mut virtual_path = with_leading_slash(virtual_path);
        if virtual_path.ends_with('/') {
            virtual_path.pop();
        }
        Ok(Rewrite {
            index: 0,
            pattern: Pattern::compile(&include),
            virtual_path: Some(virtual_path),
            simple: simple_prefix(&include),
        })
    }

    fn rewrite(&self, path: &str) -> Option<String> {
        let virtual_path = self.virtual_path.as_ref()?;
        let captured = self.pattern.matches(path)?;
        Some(format!("{virtual_path}{}", &path[captured..]))
    }
}

fn with_leading_slash(s: &str) -> String {
    if s.starts_with('/') {
        s.to_owned()
    } else {
        format!("/{s}")
    }
}

fn simple_prefix(pattern: &str) -> Option<String> {
    let mut simple = pattern.replace("//", "/");
    if simple.len() > 1 && simple.ends_with('/') {
        simple.pop();
    }
    (!simple.contains('*')).then_some(simple)
}

/// Port of `Rewrite.verifyStars`: `.*(?:\*\*[^/].*|\*\*$|[^/]\*\*.*)`.
fn illegal_stars(pattern: &str) -> bool {
    let bytes = pattern.as_bytes();
    // `.` does not match line terminators, so (as in Java) each alternative must lie within the
    // pattern without crossing one; patterns come from single lines, so there are none.
    bytes.windows(2).enumerate().any(|(i, w)| {
        w == b"**"
            && (bytes.get(i + 2).is_none_or(|c| *c != b'/') || (i > 0 && bytes[i - 1] != b'/'))
    })
}

/// A compiled include/exclude pattern. Port of `Rewrite#compilePrefix`, which translates the
/// pattern to a regular expression with one capture group; we interpret the same constructs
/// directly.
#[derive(Debug, Clone)]
struct Pattern {
    tokens: Vec<Token>,
    /// The characters after the last wildcard. A match ends with them, followed by the end of
    /// the path or a `/`, which lets most paths be rejected without backtracking.
    tail: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Token {
    Char(char),
    /// `*`, regex `[^/]*`.
    Star,
    /// `/**`, regex `(?:|/.*)`.
    SlashStars,
    /// Start of the capture group (after `//`, or at the start).
    Capture,
}

impl Pattern {
    fn compile(pattern: &str) -> Self {
        let mut pattern = pattern.to_owned();
        if let Some(i) = pattern.find("//") {
            // Java: `replace("//", "(/")`; there is at most one `//`.
            pattern.replace_range(i..=i, "\u{0}");
        } else {
            pattern.insert(0, '\u{0}');
        }
        if pattern.ends_with('/') {
            pattern.pop();
        }
        let mut tokens = Vec::new();
        let mut chars = pattern.chars().peekable();
        while let Some(c) = chars.next() {
            match c {
                '\u{0}' => tokens.push(Token::Capture),
                '/' if chars.peek() == Some(&'*') => {
                    let mut lookahead = chars.clone();
                    lookahead.next();
                    if lookahead.peek() == Some(&'*') {
                        chars = lookahead;
                        chars.next();
                        tokens.push(Token::SlashStars);
                    } else {
                        tokens.push(Token::Char('/'));
                    }
                }
                '*' => tokens.push(Token::Star),
                c => tokens.push(Token::Char(c)),
            }
        }
        let tail = tokens
            .iter()
            .rev()
            .map_while(|t| match t {
                Token::Char(c) => Some(Some(*c)),
                Token::Capture => Some(None),
                Token::Star | Token::SlashStars => None,
            })
            .flatten()
            .collect::<Vec<char>>()
            .into_iter()
            .rev()
            .collect();
        Pattern { tokens, tail }
    }

    /// Matches the whole of `path` (`Matcher#matches`) and returns the byte offset where the
    /// capture group starts. Alternatives and quantifiers are tried in the same order as Java's
    /// backtracking regex engine, so the capture position agrees with it.
    fn matches(&self, path: &str) -> Option<usize> {
        let tail = self.tail.as_str();
        if !path.ends_with(tail)
            && !path
                .match_indices(tail)
                .any(|(i, _)| path[i + tail.len()..].starts_with('/'))
        {
            return None;
        }
        match_from(&self.tokens, path, 0, None)
    }
}

fn match_from(tokens: &[Token], path: &str, pos: usize, capture: Option<usize>) -> Option<usize> {
    let rest = &path[pos..];
    let Some((token, tokens)) = tokens.split_first() else {
        // Terminator `(?:/.*|$)`: `.` excludes line terminators.
        return if rest.is_empty() || (rest.starts_with('/') && !has_line_terminator(&rest[1..])) {
            capture
        } else {
            None
        };
    };
    match token {
        Token::Char(c) => rest
            .starts_with(*c)
            .then(|| match_from(tokens, path, pos + c.len_utf8(), capture))
            .flatten(),
        Token::Capture => match_from(tokens, path, pos, Some(pos)),
        Token::Star => {
            // Greedy `[^/]*`: longest first.
            let len = rest.find('/').unwrap_or(rest.len());
            let mut ends: Vec<usize> = rest[..len].char_indices().map(|(i, _)| i).collect();
            ends.push(len);
            ends.into_iter()
                .rev()
                .find_map(|end| match_from(tokens, path, pos + end, capture))
        }
        Token::SlashStars => {
            // `(?:|/.*)`: the empty alternative first, then `/` followed by a greedy `.*`.
            match_from(tokens, path, pos, capture).or_else(|| {
                if !rest.starts_with('/') {
                    return None;
                }
                let after = &rest[1..];
                let len = after.find(is_line_terminator).unwrap_or(after.len());
                let mut ends: Vec<usize> = after[..len].char_indices().map(|(i, _)| i).collect();
                ends.push(len);
                ends.into_iter()
                    .rev()
                    .find_map(|end| match_from(tokens, path, pos + 1 + end, capture))
            })
        }
    }
}

/// Characters not matched by `.` in a Java regex without `DOTALL`.
fn is_line_terminator(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\u{85}' | '\u{2028}' | '\u{2029}')
}

fn has_line_terminator(s: &str) -> bool {
    s.contains(is_line_terminator)
}

/// Port of `StringUtil.lines(s)`: splits at CRLF, CR and LF.
fn lines(text: &str) -> impl Iterator<Item = &str> {
    let mut rest = Some(text);
    std::iter::from_fn(move || {
        let s = rest?;
        if let Some(i) = s.find(['\r', '\n']) {
            let skip = if s[i..].starts_with("\r\n") { 2 } else { 1 };
            rest = Some(&s[i + skip..]);
            Some(&s[..i])
        } else {
            rest = None;
            Some(s)
        }
    })
}

/// Java's `String#trim`: strips characters up to and including U+0020.
pub(crate) fn java_trim(s: &str) -> &str {
    s.trim_matches(|c| c <= ' ')
}

fn tail(line: &str) -> &str {
    java_trim(&line[1..])
}

/// Port of `ProjectLayout#error`.
fn error(message: &str, source: Option<&str>, line: usize) -> LayoutError {
    LayoutError(match source {
        None => message.to_owned(),
        Some(source) if line > 0 => format!("{message} (line {line} of {source})"),
        Some(source) => format!("{message} ({source})"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout(text: &str) -> ProjectLayout {
        ProjectLayout::parse(text, None).unwrap()
    }

    // Cases adapted from the Java `ProjectLayoutTests`.
    #[test]
    fn simple_rewrites() {
        let l = layout("#/virtual\n/src\n-/src/test\n#/other\n/src/test\n");
        assert_eq!(
            l.artificial_path("/src/a.js").as_deref(),
            Some("/virtual/src/a.js")
        );
        assert_eq!(
            l.artificial_path("/src/test/a.js").as_deref(),
            Some("/other/src/test/a.js")
        );
        assert_eq!(l.artificial_path("/srcx/a.js"), None);
        assert_eq!(l.artificial_path("/elsewhere"), None);
        assert_eq!(l.artificial_path("relative"), None);
        // A repeated simple pattern does not raise the index of the next rewrite, so the
        // exclude (index 1) ties with the include (index 1) and, being found first, wins.
        let l = layout("#/v\n-/a/b\n-/a/b\n/a\n");
        assert_eq!(l.artificial_path("/a/b/c.js"), None);
        assert_eq!(l.artificial_path("/a/c.js").as_deref(), Some("/v/a/c.js"));
    }

    #[test]
    fn double_slash_capture() {
        let l = layout("#/base\n/home/user//\n");
        assert_eq!(
            l.artificial_path("/home/user/a/b.js").as_deref(),
            Some("/base/a/b.js")
        );
        assert_eq!(l.artificial_path("/home/user").as_deref(), Some("/base"));
        // The simple overlay rewrite written by the CLI (`simplePathPrefixRewrite`).
        let l = layout("#/old/root\n/new/root//\n");
        assert_eq!(
            l.artificial_path("/new/root/x.js").as_deref(),
            Some("/old/root/x.js")
        );
    }

    #[test]
    fn wildcards() {
        // The layout used by the extractor's TRAP tests.
        let l = layout("**/*ql*/javascript/extractor/tests/*/input//\n");
        assert_eq!(
            l.artificial_path("/home/u/src/ql/javascript/extractor/tests/es2015/input/a/b.js")
                .as_deref(),
            Some("/a/b.js")
        );
        assert_eq!(
            l.artificial_path("/x/codeql/javascript/extractor/tests/t/input")
                .as_deref(),
            Some("")
        );
        assert_eq!(
            l.artificial_path("/x/javascript/extractor/tests/t/input/a"),
            None
        );
        let l = layout("#/v\n/a/*/c\n");
        assert_eq!(l.artificial_path("/a/b/c/d").as_deref(), Some("/v/a/b/c/d"));
        assert_eq!(l.artificial_path("/a/b/x/c"), None);
        // `*` is greedy, so the capture after it starts as late as possible.
        let l = layout("#/v\n/*//*\n");
        assert_eq!(l.artificial_path("/a/b").as_deref(), Some("/v/b"));
    }

    #[test]
    fn tail_check_does_not_change_matches() {
        let patterns = [
            "/",
            "/**/*.js",
            "/a/*/c",
            "/*//*",
            "/**/node_modules",
            "/a//b",
            "/**/a*b/**/c",
            "/x/**/*tsconfig*.json",
            "/*",
            "/é/*.ts",
            "/**/.eslintrc*",
            "/a//b/c",
        ];
        let alphabet = ["/", "a", "b", "c", ".js", "é", "\n", "x", "node_modules"];
        let mut paths = vec![String::new()];
        for _ in 0..4 {
            let longer: Vec<String> = paths
                .iter()
                .flat_map(|p| alphabet.iter().map(move |a| format!("{p}{a}")))
                .collect();
            paths.extend(longer);
        }
        for pattern in patterns {
            let pattern = Pattern::compile(pattern);
            for path in &paths {
                let path = format!("/{path}");
                assert_eq!(
                    pattern.matches(&path),
                    match_from(&pattern.tokens, &path, 0, None),
                    "{pattern:?} on {path:?}"
                );
            }
        }
    }

    #[test]
    fn errors() {
        assert_eq!(
            ProjectLayout::parse("@a\n@b\n", Some("pl")).unwrap_err().0,
            "Only one project name is allowed (line 2 of pl)"
        );
        assert!(ProjectLayout::parse("/a//b//c\n", None).is_err());
        assert!(ProjectLayout::parse("-/a//b\n", None).is_err());
        assert!(ProjectLayout::parse("/a/**\n", None).is_err());
        assert!(ProjectLayout::parse("/a/b**/c\n", None).is_err());
        assert!(ProjectLayout::parse("#x\n#x\n", None).is_err());
        assert!(ProjectLayout::parse("/a/**/b\n", None).is_ok());
    }
}
