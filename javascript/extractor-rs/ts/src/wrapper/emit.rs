//! Serializes a tsrs tree as the JSON that the TypeScript 5.9 Node.js parser wrapper produced, so
//! that the Java `TypeScriptASTConverter` can consume it unchanged.
//!
//! TS 7 changed some node shapes; they are translated back here (see `node`, `heritage_types` and
//! `flags`). Node kinds are tsrs `Kind` values, named by [`metadata_response`].

use std::fmt::Write;

use tsrs_ast::{Kind, ModifierList, Node, NodeFlags, NodeList, SourceFile};
use tsrs_core::{LanguageVariant, P, ScriptTarget, TextPos};
use tsrs_scanner::Scanner;

use super::children::emit_children;

/// The response to `get-metadata`: the names of `kind` values and of the `flags` bits.
// Port of javascript/extractor/lib/typescript/src/main.ts#handleGetMetadataCommand
pub fn metadata_response() -> String {
    let mut out = String::from(r#"{"type":"metadata","syntaxKinds":{"#);
    for id in 0..Kind::Count as i16 {
        if id > 0 {
            out.push(',');
        }
        let _ = write!(out, r#""{}":{id}"#, kind_name(Kind::from_i16(id)));
    }
    out.push_str(r#"},"nodeFlags":{"#);
    for (i, (name, value)) in NODE_FLAGS.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        let _ = write!(out, r#""{name}":{value}"#);
    }
    out.push_str("}}");
    out
}

/// TS 5.9 names; tsrs's are the same except `EndOfFile`.
fn kind_name(kind: Kind) -> String {
    match kind {
        Kind::EndOfFile => "EndOfFileToken".to_string(),
        _ => format!("{kind:?}"),
    }
}

/// The TS 5.9 `NodeFlags` that [`Emitter::flags`] emits.
const NODE_FLAGS: [(&str, u32); 8] = [
    ("Let", LET),
    ("Const", CONST),
    ("Using", USING),
    ("AwaitUsing", CONST | USING),
    ("NestedNamespace", NESTED_NAMESPACE),
    ("Namespace", NAMESPACE),
    ("OptionalChain", OPTIONAL_CHAIN),
    ("GlobalAugmentation", GLOBAL_AUGMENTATION),
];
const LET: u32 = 1;
const CONST: u32 = 2;
const USING: u32 = 4;
const NESTED_NAMESPACE: u32 = 8;
const NAMESPACE: u32 = 32;
const OPTIONAL_CHAIN: u32 = 64;
const GLOBAL_AUGMENTATION: u32 = 2048;

/// The response to `parse`: `{"type":"ast","ast":...}` for `file`.
// Port of javascript/extractor/lib/typescript/src/main.ts#extractFile and
// javascript/extractor/lib/typescript/src/ast_extractor.ts#augmentAst
pub fn ast_response(file: &SourceFile) -> String {
    let text = file.text();
    let node = file.as_node();
    let mut e = Emitter::new(text);
    e.open('{');
    e.kv_str("type", "ast");
    e.key("ast");
    e.open('{');
    e.kv_num("kind", kind_id(Kind::SourceFile));
    e.kv_num("flags", Emitter::flags(node, false));
    e.key("statements");
    e.list(file.statements().nodes());
    let diagnostics = file.diagnostics();
    e.key("parseDiagnostics");
    e.open('[');
    for d in diagnostics {
        e.sep();
        e.open('{');
        e.kv_str("messageText", &d.localize());
        e.kv_num("$pos", e.utf16(d.pos().unwrap_or(0)));
        e.close('}');
    }
    e.close(']');
    e.key("$lineStarts");
    e.open('[');
    for start in line_starts(text) {
        e.sep();
        e.num(e.utf16(start));
    }
    e.close(']');
    // ast_extractor.ts only rescans tokens of files without parse errors.
    let rescans = if diagnostics.is_empty() {
        std::mem::take(&mut e.rescans)
    } else {
        Vec::new()
    };
    e.tokens(&rescans);
    e.pos_end(node);
    e.close('}');
    e.close('}');
    e.out
}

/// `ts.computeLineStarts`, as UTF-8 offsets.
fn line_starts(text: &str) -> Vec<u32> {
    let bytes = text.as_bytes();
    let mut starts = vec![0];
    let mut chars = text.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        let next = match c {
            '\r' if bytes.get(i + 1) == Some(&b'\n') => {
                chars.next();
                i + 2
            }
            '\r' | '\n' | '\u{2028}' | '\u{2029}' => i + c.len_utf8(),
            _ => continue,
        };
        starts.push(offset(next));
    }
    starts
}

fn offset(i: usize) -> u32 {
    u32::try_from(i).unwrap_or(u32::MAX)
}

fn kind_id(kind: Kind) -> u32 {
    u32::try_from(kind as i16).unwrap_or_default()
}

fn source_offset(pos: TextPos) -> u32 {
    pos.source_offset().unwrap_or(0)
}

/// A token at which `ast_extractor.ts` rescans, because the plain scanner cannot know its meaning.
#[derive(Clone, Copy)]
enum Rescan {
    Slash,
    Template,
    GreaterThan,
}

pub(super) struct Emitter {
    out: String,
    /// Whether no value has been written yet in the current object or array.
    first: bool,
    /// The source text; valid while the tree is.
    text: &'static str,
    /// UTF-16 offset of every UTF-8 offset (and the end); `None` for ASCII text, where they agree.
    utf16: Option<Vec<u32>>,
    /// UTF-16 start positions of the tokens to rescan, in visit order.
    rescans: Vec<(u32, Rescan)>,
    /// The next node is the `body` of a `ModuleDeclaration`.
    nested_namespace: bool,
    /// Drop the modifiers of the current node (see `node`).
    skip_modifiers: bool,
}

/// A child property of a node: a node, a list, or a modifier list, each possibly absent.
pub(super) trait Child {
    fn emit(self, e: &mut Emitter, name: &str);
}

impl Child for P<Node> {
    fn emit(self, e: &mut Emitter, name: &str) {
        // TS 7 merged `questionToken` and `exclamationToken` into `postfixToken`.
        let name = match (name, self.kind()) {
            ("postfixToken", Kind::QuestionToken) => "questionToken",
            ("postfixToken", _) => "exclamationToken",
            _ => name,
        };
        e.skip_modifiers = false;
        e.nested_namespace = name == "body" && self.kind() == Kind::ModuleDeclaration;
        e.key(name);
        e.node(self);
    }
}

impl Child for Option<P<Node>> {
    fn emit(self, e: &mut Emitter, name: &str) {
        if let Some(n) = self {
            n.emit(e, name);
        }
    }
}

impl Child for P<NodeList> {
    fn emit(self, e: &mut Emitter, name: &str) {
        e.key(name);
        e.list(self.nodes());
    }
}

impl Child for Option<P<NodeList>> {
    fn emit(self, e: &mut Emitter, name: &str) {
        if let Some(n) = self {
            n.emit(e, name);
        }
    }
}

impl Child for Option<P<ModifierList>> {
    fn emit(self, e: &mut Emitter, name: &str) {
        if std::mem::take(&mut e.skip_modifiers) {
            return;
        }
        if let Some(m) = self
            && !m.nodes().is_empty()
        {
            e.key(name);
            e.list(m.nodes());
        }
    }
}

impl Emitter {
    fn new(text: &'static str) -> Self {
        let utf16 = (!text.is_ascii()).then(|| {
            let mut map = Vec::with_capacity(text.len() + 1);
            let mut unit = 0u32;
            for c in text.chars() {
                map.extend(std::iter::repeat_n(unit, c.len_utf8()));
                unit += u32::from(c.len_utf16() == 2) + 1;
            }
            map.push(unit);
            map
        });
        Emitter {
            out: String::with_capacity(text.len() * 12),
            first: true,
            text,
            utf16,
            rescans: Vec::new(),
            nested_namespace: false,
            skip_modifiers: false,
        }
    }

    fn utf16(&self, pos: u32) -> u32 {
        match &self.utf16 {
            None => pos,
            Some(map) => map
                .get(pos as usize)
                .or_else(|| map.last())
                .copied()
                .unwrap_or(pos),
        }
    }

    /// The UTF-16 position of the first token at or after `pos`.
    // Port of javascript/extractor/lib/typescript/src/ast_extractor.ts#augmentPos (with
    // `shouldSkipWhitespace`), which skips `(?:\s|\/\/.*|\/\*[^]*?\*\/)*`.
    fn token_start(&self, pos: u32) -> u32 {
        let text = self.text;
        let mut i = (pos as usize).min(text.len());
        loop {
            let rest = &text[i..];
            match rest.chars().next() {
                Some(c) if is_js_whitespace(c) => i += c.len_utf8(),
                Some('/') if rest.starts_with("//") => {
                    i += rest.find(is_line_terminator).unwrap_or(rest.len());
                }
                Some('/') if rest.starts_with("/*") => match rest[2..].find("*/") {
                    Some(j) => i += j + 4,
                    None => break,
                },
                _ => break,
            }
        }
        self.utf16(offset(i))
    }

    pub(super) fn child<C: Child>(&mut self, name: &str, c: C) {
        c.emit(self, name);
    }

    /// Visits a child that the wrapper did not serialize, only for its rescan events.
    pub(super) fn hidden<C: Child>(&mut self, c: C) {
        let (len, first) = (self.out.len(), self.first);
        c.emit(self, "");
        self.out.truncate(len);
        self.first = first;
    }

    /// TS 7 parses class `implements` and interface `extends` elements as `TypeReference`s; TS 5.9
    /// (and the converter) expect `ExpressionWithTypeArguments`.
    pub(super) fn heritage_types(&mut self, types: P<NodeList>) {
        self.key("types");
        self.open('[');
        for &t in types.nodes() {
            self.sep();
            if t.kind() == Kind::TypeReference {
                let r = t.as_type_reference_node();
                self.open('{');
                self.kv_num("kind", kind_id(Kind::ExpressionWithTypeArguments));
                self.kv_num("flags", Self::flags(t, false));
                self.key("expression");
                self.entity_name_as_expression(r.type_name());
                self.child("typeArguments", r.type_arguments());
                self.pos_end(t);
                self.close('}');
            } else {
                self.node(t);
            }
        }
        self.close(']');
    }

    /// Emits a `QualifiedName` as the `PropertyAccessExpression` of TS 5.9.
    fn entity_name_as_expression(&mut self, n: P<Node>) {
        if n.kind() != Kind::QualifiedName {
            self.node(n);
            return;
        }
        let q = n.as_qualified_name();
        self.open('{');
        self.kv_num("kind", kind_id(Kind::PropertyAccessExpression));
        self.kv_num("flags", Self::flags(n, false));
        self.key("expression");
        self.entity_name_as_expression(q.left());
        self.key("name");
        self.node(q.right());
        self.pos_end(n);
        self.close('}');
    }

    /// `$pos` (after leading trivia) and `$end`.
    fn pos_end(&mut self, node: P<Node>) {
        self.kv_num("$pos", self.token_start(source_offset(node.pos())));
        self.kv_num("$end", self.utf16(source_offset(node.end())));
    }

    /// The TS 5.9 `NodeFlags` of `node` that have a TS 7 counterpart (see [`NODE_FLAGS`]).
    fn flags(node: P<Node>, nested_namespace: bool) -> u32 {
        let f = node.flags();
        let mut r = f.bits() & (LET | CONST | USING);
        if node.kind() == Kind::ModuleDeclaration {
            // TS 7 has neither `Namespace` nor `GlobalAugmentation` but keeps the keyword, and marks
            // nested namespaces only sometimes.
            if nested_namespace || f.contains(NodeFlags::NestedNamespace) {
                r |= NESTED_NAMESPACE;
            }
            match node.as_module_declaration().keyword() {
                Kind::NamespaceKeyword => r |= NAMESPACE,
                Kind::GlobalKeyword => r |= GLOBAL_AUGMENTATION,
                _ => {}
            }
        } else if f.contains(NodeFlags::OptionalChain) {
            r |= OPTIONAL_CHAIN;
        }
        r
    }

    fn node(&mut self, node: P<Node>) {
        let kind = node.kind();
        if kind == Kind::BindingElement {
            let b = node.as_binding_element();
            if b.name().is_none()
                && b.dot_dot_dot_token().is_none()
                && b.property_name().is_none()
                && b.initializer().is_none()
            {
                // TS 7 models array pattern holes as empty `BindingElement`s, TS 5.9 as
                // `OmittedExpression`s.
                self.open('{');
                self.kv_num("kind", kind_id(Kind::OmittedExpression));
                self.kv_num("flags", Self::flags(node, false));
                self.pos_end(node);
                self.close('}');
                return;
            }
        }
        // In `namespace A.B`, TS 5.9 marks `B` as nested and gives it no modifiers; TS 7 copies
        // `export` and `declare` to it.
        let nested = std::mem::take(&mut self.nested_namespace) && kind == Kind::ModuleDeclaration;
        self.open('{');
        self.kv_num("kind", kind_id(kind));
        self.kv_num("flags", Self::flags(node, nested));
        self.skip_modifiers = nested;
        emit_children(self, node);
        self.skip_modifiers = false;
        self.properties(node);
        self.record_rescan(node);
        self.pos_end(node);
        self.close('}');
    }

    /// The non-child properties of the wrapper's whitelist.
    fn properties(&mut self, node: P<Node>) {
        match node.kind() {
            Kind::Identifier | Kind::PrivateIdentifier => {
                // TS 5.9 escapes a leading `__` as `___` in `escapedText`.
                let text = node.text();
                if text.starts_with("__") {
                    self.kv_str("escapedText", &format!("_{text}"));
                } else {
                    self.kv_str("escapedText", text);
                }
            }
            Kind::StringLiteral
            | Kind::NumericLiteral
            | Kind::BigIntLiteral
            | Kind::RegularExpressionLiteral
            | Kind::NoSubstitutionTemplateLiteral
            | Kind::TemplateHead
            | Kind::TemplateMiddle
            | Kind::TemplateTail => self.kv_str("text", node.text()),
            Kind::JsxText => self.kv_str("text", node.as_jsx_text().text()),
            Kind::HeritageClause => {
                self.kv_num("token", kind_id(node.as_heritage_clause().token()));
            }
            Kind::PrefixUnaryExpression => {
                self.kv_num(
                    "operator",
                    kind_id(node.as_prefix_unary_expression().operator()),
                );
            }
            Kind::PostfixUnaryExpression => {
                self.kv_num(
                    "operator",
                    kind_id(node.as_postfix_unary_expression().operator()),
                );
            }
            Kind::TypeOperator => {
                self.kv_num("operator", kind_id(node.as_type_operator_node().operator()));
            }
            Kind::MetaProperty => {
                self.kv_num(
                    "keywordToken",
                    kind_id(node.as_meta_property().keyword_token()),
                );
            }
            Kind::ImportAttributes => {
                self.kv_num("token", kind_id(node.as_import_attributes().token()));
            }
            // TS 5.9 omits `isExportEquals: false`.
            Kind::ExportAssignment if node.as_export_assignment().is_export_equals() => {
                self.kv_bool("isExportEquals", true);
            }
            Kind::ExportSpecifier => {
                self.kv_bool("isTypeOnly", node.as_export_specifier().is_type_only());
            }
            Kind::ImportSpecifier => {
                self.kv_bool("isTypeOnly", node.as_import_specifier().is_type_only());
            }
            Kind::ImportEqualsDeclaration => {
                self.kv_bool(
                    "isTypeOnly",
                    node.as_import_equals_declaration().is_type_only(),
                );
            }
            Kind::ExportDeclaration => {
                self.kv_bool("isTypeOnly", node.as_export_declaration().is_type_only());
            }
            Kind::ImportType => self.kv_bool("isTypeOf", node.as_import_type_node().is_type_of()),
            Kind::ImportClause => {
                // TS 7 has only `phaseModifier`, which is `type`, `defer`, ... or `Unknown`.
                let phase = node.as_import_clause().phase_modifier();
                self.kv_bool("isTypeOnly", phase == Kind::TypeKeyword);
                if phase != Kind::Unknown {
                    self.kv_num("phaseModifier", kind_id(phase));
                }
            }
            Kind::VariableDeclarationList => {
                let f = node.flags();
                let kind = if f.contains(NodeFlags::Let) {
                    "let"
                } else if f.contains(NodeFlags::Const) {
                    "const"
                } else {
                    "var"
                };
                self.kv_str("$declarationKind", kind);
            }
            _ => {}
        }
    }

    // Port of the `forEachNode` callback in
    // javascript/extractor/lib/typescript/src/ast_extractor.ts#augmentAst
    fn record_rescan(&mut self, node: P<Node>) {
        let (token, rescan) = match node.kind() {
            Kind::RegularExpressionLiteral => (node, Rescan::Slash),
            Kind::TemplateMiddle | Kind::TemplateTail => (node, Rescan::Template),
            Kind::BinaryExpression => {
                let op = node.as_binary_expression().operator_token();
                if !matches!(
                    op.kind(),
                    Kind::GreaterThanEqualsToken
                        | Kind::GreaterThanGreaterThanEqualsToken
                        | Kind::GreaterThanGreaterThanGreaterThanEqualsToken
                        | Kind::GreaterThanGreaterThanGreaterThanToken
                        | Kind::GreaterThanGreaterThanToken
                ) {
                    return;
                }
                (op, Rescan::GreaterThan)
            }
            _ => return,
        };
        let pos = self.token_start(source_offset(token.pos()));
        self.rescans.push((pos, rescan));
    }

    /// `$tokens`: all tokens and trivia, rescanned at `rescans` like `ast_extractor.ts` does.
    // Port of the token loop in javascript/extractor/lib/typescript/src/ast_extractor.ts#augmentAst
    fn tokens(&mut self, rescans: &[(u32, Rescan)]) {
        self.key("$tokens");
        self.open('[');
        let mut scanner = Scanner::new();
        scanner.set_text(self.text);
        scanner.set_skip_trivia(false);
        scanner.set_language_variant(LanguageVariant::JSX);
        scanner.set_script_target(ScriptTarget::ES2015);
        let mut rescans = rescans.iter().peekable();
        loop {
            let kind = scanner.scan();
            let start = self.utf16(scanner.token_start());
            // Only the next event is checked: ast_extractor.ts processes them in visit order.
            if let Some(&(_, rescan)) = rescans.next_if(|(pos, _)| *pos == start) {
                // The token keeps its original kind but gets the rescanned text.
                match rescan {
                    Rescan::Slash => scanner.re_scan_slash_token(false),
                    Rescan::Template => scanner.re_scan_template_token(false),
                    Rescan::GreaterThan => scanner.re_scan_greater_than_token(),
                };
            }
            // `source` and `immediate` are keywords in TS 7 only.
            let reported = match kind {
                Kind::SourceKeyword | Kind::ImmediateKeyword => Kind::Identifier,
                _ => kind,
            };
            self.sep();
            self.open('{');
            self.kv_num("kind", kind_id(reported));
            self.kv_num("tokenPos", start);
            self.kv_str("text", scanner.token_text());
            self.close('}');
            if kind == Kind::EndOfFile {
                break;
            }
        }
        self.close(']');
    }

    fn sep(&mut self) {
        if !self.first {
            self.out.push(',');
        }
        self.first = false;
    }

    fn key(&mut self, k: &str) {
        self.sep();
        self.out.push('"');
        self.out.push_str(k);
        self.out.push_str("\":");
    }

    fn open(&mut self, c: char) {
        self.out.push(c);
        self.first = true;
    }

    fn close(&mut self, c: char) {
        self.out.push(c);
        self.first = false;
    }

    fn num(&mut self, v: u32) {
        let _ = write!(self.out, "{v}");
    }

    /// A string, escaped like `JSON.stringify`.
    ///
    /// tsrs keeps lone surrogates of string values (from escapes like `"\uD800"`) as their 3-byte
    /// WTF-8 sequences `ED A0..BF 80..BF`; like `JSON.stringify`, emit them as `\udxxx` escapes.
    fn str(&mut self, s: &str) {
        self.out.push('"');
        let mut rest = s.as_bytes();
        while !rest.is_empty() {
            let surrogate = rest
                .windows(3)
                .position(|w| w[0] == 0xed && w[1] >= 0xa0)
                .map(|i| {
                    (
                        i,
                        0xd000
                            | (u32::from(rest[i + 1] & 0x3f) << 6)
                            | u32::from(rest[i + 2] & 0x3f),
                    )
                });
            let text = &rest[..surrogate.map_or(rest.len(), |(i, _)| i)];
            self.escape(&String::from_utf8_lossy(text));
            rest = &rest[text.len()..];
            if let Some((_, unit)) = surrogate {
                let _ = write!(self.out, "\\u{unit:04x}");
                rest = &rest[3..];
            }
        }
        self.out.push('"');
    }

    fn escape(&mut self, s: &str) {
        for c in s.chars() {
            match c {
                '"' => self.out.push_str("\\\""),
                '\\' => self.out.push_str("\\\\"),
                '\u{8}' => self.out.push_str("\\b"),
                '\u{c}' => self.out.push_str("\\f"),
                '\n' => self.out.push_str("\\n"),
                '\r' => self.out.push_str("\\r"),
                '\t' => self.out.push_str("\\t"),
                c if c < ' ' => {
                    let _ = write!(self.out, "\\u{:04x}", u32::from(c));
                }
                c => self.out.push(c),
            }
        }
    }

    fn kv_str(&mut self, k: &str, v: &str) {
        self.key(k);
        self.str(v);
    }

    fn kv_num(&mut self, k: &str, v: u32) {
        self.key(k);
        self.num(v);
    }

    fn kv_bool(&mut self, k: &str, v: bool) {
        self.key(k);
        self.out.push_str(if v { "true" } else { "false" });
    }

    fn list(&mut self, nodes: &[P<Node>]) {
        self.open('[');
        for &n in nodes {
            self.sep();
            self.node(n);
        }
        self.close(']');
    }
}

/// `\s` in a JavaScript regular expression.
fn is_js_whitespace(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\x0B' | '\x0C' | '\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200a}'
                | '\u{2028}'
                | '\u{2029}'
                | '\u{202f}'
                | '\u{205f}'
                | '\u{3000}'
                | '\u{feff}'
    )
}

fn is_line_terminator(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}')
}

impl Child for &[P<Node>] {
    fn emit(self, e: &mut Emitter, name: &str) {
        e.key(name);
        e.list(self);
    }
}
