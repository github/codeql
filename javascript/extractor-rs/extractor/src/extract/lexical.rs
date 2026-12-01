//! Tokens, comments and line counts of a parsed JavaScript or TypeScript text.
//!
//! Port of `com.semmle.js.extractor.LexicalExtractor` and `com.semmle.js.extractor.ParseResultInfo`.

use codeql_js_ast::{
    Ast, Comment, CommentKind, ParseError, Position, SourceLocation, Token, TokenKind,
};
use codeql_js_trap::Label;

use crate::extract::metrics::ExtractionPhase;
use crate::extract::textual::{self, TextualExtractor};

/// Lines of code, lines of comments and parse errors from extracting a text, or the reason the
/// file was skipped.
///
/// Port of `com.semmle.js.extractor.ParseResultInfo`.
#[derive(Clone, Debug, Default)]
pub struct ParseResultInfo {
    pub lines_of_code: i32,
    pub lines_of_comments: i32,
    pub parse_errors: Vec<ParseError>,
    pub skip_reason: Option<String>,
}

impl ParseResultInfo {
    pub fn new(lines_of_code: i32, lines_of_comments: i32, parse_errors: Vec<ParseError>) -> Self {
        ParseResultInfo {
            lines_of_code,
            lines_of_comments,
            parse_errors,
            skip_reason: None,
        }
    }

    /// The result for a file whose extraction was skipped.
    pub fn skipped(reason: impl Into<String>) -> Self {
        ParseResultInfo {
            skip_reason: Some(reason.into()),
            ..ParseResultInfo::default()
        }
    }

    /// Adds the line counts (not the parse errors) of `that`. Port of `ParseResultInfo#add`.
    pub fn add(&mut self, that: &ParseResultInfo) {
        self.lines_of_code += that.lines_of_code;
        self.lines_of_comments += that.lines_of_comments;
    }
}

/// Extracts the tokens and comments of one parse result and counts lines of code and comments.
///
/// Comments get their labels on first use, in [`LexicalExtractor::extract_comments`] or
/// [`LexicalExtractor::comment_label`] (Java's `TrapWriter#localID(comment)`).
pub struct LexicalExtractor<'t, 'a> {
    tx: &'t mut TextualExtractor<'a>,
    ast: &'t Ast,
    tokens: &'t [Token],
    comments: &'t [Comment],
    comment_labels: Vec<Option<Label>>,
}

impl<'t, 'a> LexicalExtractor<'t, 'a> {
    /// `ast` is the arena the tokens and comments refer to.
    pub fn new(
        tx: &'t mut TextualExtractor<'a>,
        ast: &'t Ast,
        tokens: &'t [Token],
        comments: &'t [Comment],
    ) -> Self {
        LexicalExtractor {
            tx,
            ast,
            tokens,
            comments,
            comment_labels: vec![None; comments.len()],
        }
    }

    pub fn textual(&mut self) -> &mut TextualExtractor<'a> {
        self.tx
    }

    pub fn ast(&self) -> &'t Ast {
        self.ast
    }

    /// The comments; empty after [`LexicalExtractor::purge`].
    pub fn comments(&self) -> &'t [Comment] {
        self.comments
    }

    /// The label of the comment at `index` in the comments passed to
    /// [`LexicalExtractor::new`].
    pub fn comment_label(&mut self, index: usize) -> Label {
        *self.comment_labels[index].get_or_insert_with(|| self.tx.tw.fresh_label())
    }

    /// The `toString` of a syntax element of this parse. Port of `LexicalExtractor#mkToString`.
    pub fn mk_to_string(&self, loc: &SourceLocation) -> String {
        textual::mk_to_string(self.ast, loc)
    }

    /// Extracts the lines of `src` and the `numlines` of `toplevel`.
    ///
    /// Port of `LexicalExtractor#extractLines`.
    pub fn extract_lines(&mut self, src: &str, toplevel: Label) -> ParseResultInfo {
        self.tx
            .metrics
            .start_phase(ExtractionPhase::LexicalExtractorExtractLines);
        let end = self.tx.extract_lines(src, toplevel);
        let info = self.emit_numlines(toplevel, Position::new(1, 0, 0), end);
        self.tx
            .metrics
            .stop_phase(ExtractionPhase::LexicalExtractorExtractLines);
        info
    }

    /// Emits the `numlines` tuple of the entity `key` spanning `start` to `end`: its lines, and
    /// the lines covered by (non-EOF) tokens and by comments that start in that range.
    ///
    /// Port of `LexicalExtractor#emitNumlines`.
    pub fn emit_numlines(&mut self, key: Label, start: Position, end: Position) -> ParseResultInfo {
        let num_lines = end.line - start.line + 1;
        let tokens = &self.tokens[self.tokens.partition_point(|t| t.loc.start < start)..];
        let num_code = count_lines(
            tokens
                .iter()
                .take_while(|t| t.loc.start < end && t.kind != TokenKind::Eof)
                .map(|t| &t.loc),
        );
        let comments = &self.comments[self.comments.partition_point(|c| c.loc.start < start)..];
        let num_comment = count_lines(
            comments
                .iter()
                .take_while(|c| c.loc.start < end)
                .map(|c| &c.loc),
        );
        self.tx.tw.add_tuple(
            "numlines",
            &[
                key.into(),
                num_lines.into(),
                num_code.into(),
                num_comment.into(),
            ],
        );
        ParseResultInfo::new(num_code, num_comment, Vec::new())
    }

    /// Emits the `tokeninfo` tuples and locations of the tokens and the `next_token` tuples of the
    /// comments. Of two consecutive tokens with the same location, only the first is extracted.
    ///
    /// Port of `LexicalExtractor#extractTokens`.
    pub fn extract_tokens(&mut self, toplevel: Label) {
        self.tx
            .metrics
            .start_phase(ExtractionPhase::LexicalExtractorExtractTokens);
        let (tokens, comments) = (self.tokens, self.comments);
        let mut next_comment = 0;
        let mut idx = 0;
        // Java nulls out the duplicate following a token, so the duplicate is not compared with
        // its own successor.
        let mut skip = false;
        for (i, token) in tokens.iter().enumerate() {
            if std::mem::take(&mut skip) {
                continue;
            }
            let key = self.tx.tw.fresh_label();
            let kind = match token.kind {
                TokenKind::Eof => 0,
                TokenKind::Null => 1,
                TokenKind::False | TokenKind::True => 2,
                TokenKind::Num => 3,
                TokenKind::String => 4,
                TokenKind::Regexp => 5,
                TokenKind::Name => 6,
                TokenKind::Keyword => 7,
                TokenKind::Punctuator => 8,
            };
            let value = token.loc.source.map_or("", |s| self.ast.text(s));
            self.tx.tw.add_tuple(
                "tokeninfo",
                &[
                    key.into(),
                    kind.into(),
                    toplevel.into(),
                    idx.into(),
                    value.into(),
                ],
            );
            idx += 1;
            self.tx.emit_node_location(key, &token.loc);

            while next_comment < comments.len()
                && end_of(&comments[next_comment].loc) <= token.loc.start
            {
                let comment = self.comment_label(next_comment);
                next_comment += 1;
                self.tx
                    .tw
                    .add_tuple("next_token", &[comment.into(), key.into()]);
            }

            skip = tokens.get(i + 1).is_some_and(|next| token.loc == next.loc);
        }
        self.tx
            .metrics
            .stop_phase(ExtractionPhase::LexicalExtractorExtractTokens);
    }

    /// Emits the `comments` tuples and locations. Port of `LexicalExtractor#extractComments`.
    pub fn extract_comments(&mut self, toplevel: Label) {
        for (i, comment) in self.comments.iter().enumerate() {
            let key = self.comment_label(i);
            let mut text = self.ast.text(comment.text);
            let kind = match comment.kind {
                CommentKind::Line => 0,
                CommentKind::HtmlStart => 3,
                CommentKind::HtmlEnd => 4,
                CommentKind::Block if comment.is_doc_comment(self.ast) => {
                    // Drop the `*` that makes it a documentation comment.
                    text = &text[1..];
                    2
                }
                CommentKind::Block => 1,
            };
            let to_string = self.mk_to_string(&comment.loc);
            self.tx.tw.add_tuple(
                "comments",
                &[
                    key.into(),
                    kind.into(),
                    toplevel.into(),
                    text.into(),
                    (&to_string).into(),
                ],
            );
            self.tx.emit_node_location(key, &comment.loc);
        }
    }

    /// Forgets the tokens and comments, so later line counts see none. Port of
    /// `LexicalExtractor#purge`.
    pub fn purge(&mut self) {
        self.tokens = &[];
        self.comments = &[];
    }
}

/// The end of a token or comment location; Java fails on a missing end.
fn end_of(loc: &SourceLocation) -> Position {
    match loc.end {
        Some(end) => end,
        None => panic!("java.lang.NullPointerException"),
    }
}

/// The number of distinct lines covered by the given locations, which are in increasing order of
/// start position.
fn count_lines<'l>(locs: impl Iterator<Item = &'l SourceLocation>) -> i32 {
    let (mut count, mut max_line) = (0, 0);
    for loc in locs {
        // The element's lines after the last line counted so far are new.
        let (first, last) = (loc.start.line.max(max_line + 1), end_of(loc).line);
        if last >= first {
            count += last - first + 1;
            max_line = last;
        }
    }
    count
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::extract::metrics::ExtractionMetrics;
    use codeql_js_ast::Text;
    use codeql_js_trap::{LocationManager, TrapWriter};
    use std::path::PathBuf;
    use std::sync::Arc;

    /// The location of the given byte range of a one-line ASCII source.
    fn loc(start: usize, end: usize) -> SourceLocation {
        let pos = |col: usize| Position::new(1, col as i32, col as i32);
        SourceLocation::new(Text::in_source(start, end), pos(start), pos(end))
    }

    fn lines(sl: i32, sc: i32, el: i32, ec: i32) -> SourceLocation {
        SourceLocation::new(
            Text::in_source(0, 0),
            Position::new(sl, sc, 0),
            Position::new(el, ec, 0),
        )
    }

    fn run(
        source: &str,
        tokens: &[Token],
        comments: impl Fn(&Ast) -> Vec<Comment>,
        f: impl FnOnce(&mut LexicalExtractor<'_, '_>, Label),
    ) -> String {
        let ast = Ast::new(Arc::from(source));
        let comments = comments(&ast);
        let mut tw = TrapWriter::in_memory(Arc::default());
        let file_label = tw.fresh_label();
        let file = PathBuf::from("/a.js");
        let mut lm = LocationManager::new(file.clone(), file_label);
        let mut metrics = ExtractionMetrics::new();
        let toplevel = tw.fresh_label();
        let mut tx = TextualExtractor::new(&mut tw, &mut lm, source, true, &mut metrics, &file);
        let mut lex = LexicalExtractor::new(&mut tx, &ast, tokens, &comments);
        f(&mut lex, toplevel);
        assert_eq!(metrics.errors(), [] as [String; 0]);
        String::from_utf8(tw.finish().unwrap()).unwrap()
    }

    #[test]
    fn extracts_comments_tokens_and_next_token() {
        let src = "/** d */ x /*c*/ ; // e";
        let tok = |s, e, kind| Token {
            loc: loc(s, e),
            kind,
        };
        // The `;` token is duplicated, as the parser sometimes does.
        let tokens = [
            tok(9, 10, TokenKind::Name),
            tok(17, 18, TokenKind::Punctuator),
            tok(17, 18, TokenKind::Punctuator),
            tok(23, 23, TokenKind::Eof),
        ];
        let comments = |ast: &Ast| {
            vec![
                Comment::new(ast, loc(0, 8), Text::in_source(2, 6)),
                Comment::new(ast, loc(11, 16), Text::in_source(13, 14)),
                Comment::new(ast, loc(19, 23), Text::in_source(21, 23)),
            ]
        };
        let trap = run(src, &tokens, comments, |lex, toplevel| {
            lex.extract_comments(toplevel);
            lex.extract_tokens(toplevel);
        });
        let tuples: Vec<&str> = trap
            .lines()
            .filter(|l| !l.starts_with('#') && !l.starts_with("locations_default"))
            .collect();
        assert_eq!(
            tuples,
            [
                "comments(#10002,2,#10001,\" d \",\"/** d */\")",
                "hasLocation(#10002,#10003)",
                "comments(#10004,1,#10001,\"c\",\"/*c*/\")",
                "hasLocation(#10004,#10005)",
                "comments(#10006,0,#10001,\" e\",\"// e\")",
                "hasLocation(#10006,#10007)",
                "tokeninfo(#10008,6,#10001,0,\"x\")",
                "hasLocation(#10008,#10009)",
                "next_token(#10002,#10008)",
                "tokeninfo(#10010,8,#10001,1,\";\")",
                "hasLocation(#10010,#10011)",
                "next_token(#10004,#10010)",
                "tokeninfo(#10012,0,#10001,2,\"\")",
                "hasLocation(#10012,#10013)",
                "next_token(#10006,#10012)",
            ]
        );
        assert!(trap.contains("#10003=@\"loc,{#10000},1,1,1,8\"\n"));
        // The empty EOF location is standardised.
        assert!(trap.contains("#10013=@\"loc,{#10000},1,24,1,23\"\n"));
    }

    #[test]
    fn counts_lines_of_code_and_comments() {
        let tok = |loc, kind| Token { loc, kind };
        let tokens = [
            tok(lines(1, 0, 1, 3), TokenKind::Name),
            // A template literal on lines 2-4.
            tok(lines(2, 0, 4, 1), TokenKind::String),
            tok(lines(4, 2, 4, 3), TokenKind::Punctuator),
            tok(lines(7, 0, 7, 0), TokenKind::Eof),
        ];
        let comments = |ast: &Ast| {
            vec![
                Comment::new(ast, lines(3, 0, 5, 2), Text::in_source(0, 0)),
                Comment::new(ast, lines(5, 3, 6, 0), Text::in_source(0, 0)),
            ]
        };
        let mut infos = Vec::new();
        let trap = run("", &tokens, comments, |lex, toplevel| {
            let (start, end) = (Position::new(1, 0, 0), Position::new(7, 0, 0));
            infos.push(lex.emit_numlines(toplevel, start, end));
            // Only elements starting in [2:1, 4:2) count.
            let (inner_start, inner_end) = (Position::new(2, 1, 0), Position::new(4, 2, 0));
            infos.push(lex.emit_numlines(toplevel, inner_start, inner_end));
            lex.purge();
            infos.push(lex.emit_numlines(toplevel, start, end));
        });
        let counts: Vec<_> = infos
            .iter()
            .map(|i| (i.lines_of_code, i.lines_of_comments))
            .collect();
        assert_eq!(counts, [(4, 4), (0, 3), (0, 0)]);
        assert!(
            trap.contains(
                "numlines(#10001,7,4,4)\nnumlines(#10001,3,0,3)\nnumlines(#10001,7,0,0)\n"
            )
        );
    }

    #[test]
    fn extract_lines_emits_toplevel_numlines() {
        let src = "a\n\n";
        let tokens = [Token {
            loc: loc(0, 1),
            kind: TokenKind::Name,
        }];
        let trap = run(
            src,
            &tokens,
            |_| Vec::new(),
            |lex, toplevel| {
                let info = lex.extract_lines(src, toplevel);
                assert_eq!((info.lines_of_code, info.lines_of_comments), (1, 0));
            },
        );
        assert!(trap.ends_with("numlines(#10001,2,1,0)\n"));
    }
}
