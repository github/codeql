use crate::{Mark, Parser};

#[derive(Clone, Copy, PartialEq, Eq)]
enum DeclMode {
    File,
    Member,
    Local,
    Script,
}

const MODIFIERS: &[&str] = &[
    "abstract",
    "actual",
    "annotation",
    "companion",
    "const",
    "crossinline",
    "data",
    "enum",
    "expect",
    "external",
    "final",
    "in",
    "infix",
    "inline",
    "inner",
    "internal",
    "lateinit",
    "noinline",
    "open",
    "operator",
    "out",
    "override",
    "private",
    "protected",
    "public",
    "reified",
    "sealed",
    "suspend",
    "tailrec",
    "value",
    "vararg",
];
const TARGETS: &[&str] = &[
    "all", "delegate", "field", "file", "get", "param", "property", "receiver", "set", "setparam",
];

impl Parser<'_> {
    pub(super) fn file(&mut self, script: bool) {
        let file = self.start();
        let annotations = self.start();
        while self.at("@") && self.nth_at(1, "file") && self.nth_at(2, ":") && self.annotation() {}
        if self.pos != annotations.pos {
            self.done(annotations, "FILE_ANNOTATION_LIST");
        }
        let package = self.start();
        if self.eat("package") {
            self.qualified_name();
            self.eat(";");
            self.done(package, "PACKAGE_DIRECTIVE");
        } else {
            self.empty_preamble(package, "PACKAGE_DIRECTIVE");
        }
        let imports = self.start();
        while self.at("import") {
            let m = self.start();
            self.keyword("import");
            self.qualified_name();
            if self.eat(".") {
                self.expect("*");
            }
            if self.at("as") {
                let alias = self.start();
                self.bump();
                self.name();
                self.done(alias, "IMPORT_ALIAS");
            }
            self.eat(";");
            self.finish_decl(m, "IMPORT_DIRECTIVE", false);
        }
        if imports.pos == self.pos {
            self.empty_preamble(imports, "IMPORT_LIST");
        } else {
            self.done(imports, "IMPORT_LIST");
        }
        let body = self.start();
        while !self.eof() {
            let before = self.pos;
            let mode = if script {
                DeclMode::Script
            } else {
                DeclMode::File
            };
            if !self.eat(";") && !self.declaration(mode) && script {
                let init = self.start();
                if self.statement_expr() {
                    self.done(init, "SCRIPT_INITIALIZER");
                }
            }
            if self.pos == before {
                self.reject();
            }
        }
        if script {
            self.done(body, "BLOCK");
            let i = self.forest[body.forest];
            self.arena[i].raw = self.arena[self.forest[body.forest - 1]].raw.end..self.tokens.len();
            self.done(body, "SCRIPT");
        } else if self.tokens.last().is_some_and(|t| {
            matches!(t.kind, "BLOCK_COMMENT" | "KDoc") && !self.text[t.range()].ends_with("*/")
        }) {
            let end = self.tokens.len();
            self.push("ERROR_ELEMENT", end..end, vec![], false);
        }
        self.done(file, "kotlin.FILE");
        self.arena.last_mut().unwrap().raw = 0..self.tokens.len();
    }

    fn empty_preamble(&mut self, m: Mark, kind: &'static str) {
        let previous = self.forest.last().map_or(0, |&i| self.arena[i].raw.end);
        self.done(m, kind);
        let shebang = previous == 0
            && kind == "PACKAGE_DIRECTIVE"
            && self
                .tokens
                .first()
                .is_some_and(|t| t.kind == "SHEBANG_COMMENT");
        let end = if shebang {
            1 + usize::from(self.tokens.get(1).is_some_and(|t| t.kind == "WHITE_SPACE"))
        } else {
            previous
        };
        self.arena.last_mut().unwrap().raw = end..end;
    }

    fn qualified_name(&mut self) {
        let path = self.start();
        let mut first = true;
        loop {
            let part = self.start();
            if !self.identifier() {
                self.error();
                break;
            }
            self.done(part, "REFERENCE_EXPRESSION");
            if !first {
                self.done(path, "DOT_QUALIFIED_EXPRESSION");
            }
            first = false;
            if !self.at(".") || self.nth_at(1, "*") {
                break;
            }
            self.bump();
        }
    }

    pub(super) fn statement(&mut self) -> bool {
        let object_literal = self.at("object") && matches!(self.nth(1), "{" | ":");
        (!object_literal && self.decl(true)) || self.statement_expr()
    }

    pub(super) fn decl(&mut self, local: bool) -> bool {
        self.declaration(if local {
            DeclMode::Local
        } else {
            DeclMode::File
        })
    }

    fn declaration(&mut self, mode: DeclMode) -> bool {
        if !self.enter() {
            return false;
        }
        let m = self.start();
        let is_enum = self.modifiers()
            && self
                .arena
                .last()
                .unwrap()
                .children
                .iter()
                .any(|&i| self.arena[i].kind == "enum");
        let member = mode == DeclMode::Member;
        let local = matches!(mode, DeclMode::Local | DeclMode::Script);
        let kind = match self.text() {
            "class" | "interface" | "object" => self.class(is_enum),
            "fun" => {
                self.function();
                "FUNCTION"
            }
            "val" | "var" => self.property(mode),
            "[" | "(" if matches!(self.nth(1), "val" | "var") => self.property(mode),
            "typealias" => {
                self.bump();
                self.name();
                self.type_params();
                self.constraints();
                self.expect("=");
                self.required_type();
                self.eat(";");
                "TYPEALIAS"
            }
            "constructor" if member => {
                self.secondary_constructor();
                "SECONDARY_CONSTRUCTOR"
            }
            "init" if member => {
                self.keyword("init");
                if self.at("{") {
                    self.block();
                } else {
                    self.error();
                }
                "CLASS_INITIALIZER"
            }
            "{" if member && self.pos > m.pos && self.nth_text_at(m.pos) == "companion" => {
                self.class_body(false);
                "COMPANION_BLOCK"
            }
            "{" if !local => {
                self.error();
                self.block();
                "FUNCTION"
            }
            _ => {
                self.rewind(m);
                self.leave();
                return false;
            }
        };
        let bind_plain = !local || !matches!(kind, "PROPERTY" | "DESTRUCTURING_DECLARATION");
        self.finish_decl(m, kind, bind_plain);
        self.leave();
        true
    }

    fn nth_text_at(&self, pos: usize) -> &str {
        let t = &self.tokens[self.raw(pos)];
        &self.text[t.start..t.end]
    }

    pub(super) fn finish_decl(&mut self, m: Mark, kind: &'static str, bind_plain: bool) {
        self.done(m, kind);
        let i = self.forest[m.forest];
        let mut r = self.arena[i].raw.clone();
        if kind != "IMPORT_DIRECTIVE" {
            let lo = m
                .forest
                .checked_sub(1)
                .map_or(0, |j| self.arena[self.forest[j]].raw.end);
            if let Some(doc) = (lo..r.start).rev().find(|&j| self.tokens[j].kind == "KDoc") {
                r.start = doc;
            } else if bind_plain {
                for j in (lo..r.start).rev() {
                    let t = &self.tokens[j];
                    if !t.is_trivia() || t.kind == "SHEBANG_COMMENT" {
                        break;
                    }
                    if t.kind == "WHITE_SPACE" {
                        if self.text[t.range()].bytes().filter(|&b| b == b'\n').count() > 1 {
                            break;
                        }
                    } else if j == lo
                        || (self.tokens[j - 1].kind == "WHITE_SPACE"
                            && self.text[self.tokens[j - 1].range()].contains('\n'))
                    {
                        r.start = j;
                    }
                }
            }
        }
        for j in r.end..self.raw(self.pos) {
            let t = &self.tokens[j];
            if t.kind == "WHITE_SPACE" && self.text[t.start..t.end].contains('\n') {
                break;
            }
            if t.kind == "EOL_COMMENT" || t.kind == "BLOCK_COMMENT" {
                r.end = j + 1;
            }
        }
        self.arena[i].raw = r;
    }

    pub(super) fn modifiers(&mut self) -> bool {
        let m = self.start();
        loop {
            if self.annotation() {
                continue;
            }
            if self.at("context") && self.nth_at(1, "(") {
                self.context_params();
                continue;
            }
            if self.at("fun") && self.nth_at(1, "interface") {
                self.bump();
                continue;
            }
            if matches!(self.nth(1), ":" | "," | ")" | ">" | "=" | "in") {
                break;
            }
            let Some(&keyword) = MODIFIERS.iter().find(|&&k| self.at(k)) else {
                break;
            };
            self.keyword(keyword);
        }
        if m.pos == self.pos {
            return false;
        }
        self.done(m, "MODIFIER_LIST");
        true
    }

    pub(super) fn annotations(&mut self) -> bool {
        let before = self.pos;
        while self.annotation() {}
        self.pos != before
    }

    pub(super) fn annotation(&mut self) -> bool {
        if !self.at("@") || !self.enter() {
            return false;
        }
        let m = self.start();
        self.bump();
        if self.nth_at(1, ":") {
            let target = self.start();
            if let Some(&k) = TARGETS.iter().find(|&&k| self.at(k)) {
                self.keyword(k);
            } else {
                self.bump();
            }
            self.done(target, "ANNOTATION_TARGET");
            self.bump();
        }
        if self.eat("[") {
            while self.kind() == "IDENTIFIER" {
                let entry = self.start();
                self.annotation_callee();
                self.done(entry, "ANNOTATION_ENTRY");
            }
            self.expect("]");
            self.done(m, "ANNOTATION");
        } else {
            self.annotation_callee();
            self.done(m, "ANNOTATION_ENTRY");
        }
        self.leave();
        true
    }

    fn annotation_callee(&mut self) {
        let r = self.start();
        self.user_type();
        self.done(r, "TYPE_REFERENCE");
        self.done(r, "CONSTRUCTOR_CALLEE");
        if self.at("(") {
            self.value_arguments();
        }
    }

    fn class(&mut self, is_enum: bool) -> &'static str {
        let object = self.at("object");
        self.bump();
        if object {
            self.identifier();
        } else {
            self.name();
        }
        self.type_params();
        let ctor = self.start();
        self.modifiers();
        if self.keyword("constructor") || self.at("(") {
            if self.at("(") {
                self.value_params();
            } else {
                self.error();
            }
            self.done(ctor, "PRIMARY_CONSTRUCTOR");
        } else {
            self.rewind(ctor);
        }
        if self.eat(":") {
            self.supertypes();
        }
        self.constraints();
        if self.at("{") {
            self.class_body(is_enum);
        }
        if object {
            "OBJECT_DECLARATION"
        } else {
            "CLASS"
        }
    }

    fn supertypes(&mut self) {
        let list = self.start();
        loop {
            let entry = self.start();
            self.required_type();
            let kind = if self.at("(") {
                self.done(entry, "CONSTRUCTOR_CALLEE");
                self.value_arguments();
                "SUPER_TYPE_CALL_ENTRY"
            } else if self.keyword("by") {
                // In a delegation clause a top-level brace starts the class body,
                // never a trailing lambda argument to the delegated expression.
                let old_level = self.delegation_level.replace(self.nesting);
                if !self.expr() {
                    self.error();
                }
                self.delegation_level = old_level;
                "DELEGATED_SUPER_TYPE_ENTRY"
            } else {
                "SUPER_TYPE_ENTRY"
            };
            self.done(entry, kind);
            if !self.eat(",") {
                break;
            }
        }
        self.done(list, "SUPER_TYPE_LIST");
    }

    fn class_body(&mut self, mut entries: bool) {
        let m = self.start();
        self.expect("{");
        let nl = self.set_newlines(true);
        while !self.eof() && !self.at("}") {
            if self.eat(";") {
                entries = false;
                continue;
            }
            if entries && self.enum_entry() {
                entries = self.nth_text_at(self.pos - 1) == ",";
                continue;
            }
            entries = false;
            if !self.declaration(DeclMode::Member) {
                self.reject();
            }
        }
        self.expect("}");
        self.set_newlines(nl);
        self.done(m, "CLASS_BODY");
    }

    fn enum_entry(&mut self) -> bool {
        if !self.enter() {
            return false;
        }
        let m = self.start();
        self.modifiers();
        if !self.identifier() {
            self.rewind(m);
            self.leave();
            return false;
        }
        if self.at("(") {
            let callee = self.start();
            for k in [
                "ENUM_ENTRY_SUPERCLASS_REFERENCE_EXPRESSION",
                "USER_TYPE",
                "TYPE_REFERENCE",
                "CONSTRUCTOR_CALLEE",
            ] {
                self.done(callee, k);
            }
            self.value_arguments();
            self.done(callee, "SUPER_TYPE_CALL_ENTRY");
            self.done(callee, "INITIALIZER_LIST");
        }
        if self.at("{") {
            self.class_body(false);
        }
        self.eat(",");
        self.eat(";");
        self.finish_decl(m, "ENUM_ENTRY", true);
        self.leave();
        true
    }

    fn secondary_constructor(&mut self) {
        self.keyword("constructor");
        if self.at("(") {
            self.value_params();
        } else {
            self.error();
        }
        let explicit = self.eat(":");
        let call = self.start();
        if explicit && matches!(self.text(), "this" | "super") {
            self.bump();
        }
        self.done(call, "CONSTRUCTOR_DELEGATION_REFERENCE");
        if explicit && self.at("(") {
            self.value_arguments();
        }
        self.done(call, "CONSTRUCTOR_DELEGATION_CALL");
        if self.at("{") {
            self.block();
        }
    }

    fn receiver_and_name(&mut self, required: bool) {
        // The last top-level dot separates the receiver type from the name.
        // Truncate lookahead at the dot to reuse the complete type grammar.
        let mut last_dot = None;
        let mut brackets = 0;
        let start = self.start();
        let annotated = self.annotations();
        for n in 0..self.limit - self.pos {
            match self.nth(n) {
                "." if brackets == 0 => last_dot = Some(self.pos + n),
                "<" => brackets += 1,
                ">" if brackets > 0 => brackets -= 1,
                "(" if brackets > 0 || (n == 0 && self.following_paren() == ".") => brackets += 1,
                ")" if brackets > 0 => brackets -= 1,
                "?" | "@" | "," | "*" | "->" if brackets > 0 => {}
                "?" => {}
                _ if self.tokens[self.raw(self.pos + n)].kind == "IDENTIFIER" => {
                    if n > 0 && brackets == 0 && self.nth(n - 1) != "." {
                        break;
                    }
                }
                _ => break,
            }
        }
        if let Some(dot) = last_dot {
            let limit = self.limit;
            self.rewind(start);
            self.limit = dot;
            self.type_ref();
            self.limit = limit;
            if self.pos == dot {
                self.bump();
            } else {
                self.rewind(start);
            }
        } else if annotated {
            self.done(start, "ERROR_ELEMENT");
        }
        if required {
            self.name();
        } else {
            self.identifier();
        }
    }

    fn function(&mut self) {
        self.bump();
        self.type_params();
        self.receiver_and_name(false);
        self.type_params();
        if self.at("(") {
            self.value_params();
        } else {
            self.error();
        }

        if self.eat(":") {
            self.required_type();
        }
        let has_contract = self.contract();
        self.constraints();
        if !has_contract {
            self.contract();
        }
        self.function_body();
    }

    pub(super) fn anonymous_function(&mut self) {
        let m = self.start();
        self.function();
        self.done(m, "FUNCTION");
    }

    fn contract(&mut self) -> bool {
        if !self.keyword("contract") {
            return false;
        }
        let list = self.start();
        self.expect("[");
        let nl = self.set_newlines(true);
        while !self.eof() && !self.at("]") {
            let effect = self.start();
            if !self.expr() {
                self.error();
            }
            self.done(effect, "CONTRACT_EFFECT");
            if !self.eat(",") {
                break;
            }
        }
        self.expect("]");
        self.set_newlines(nl);
        self.done(list, "CONTRACT_EFFECT_LIST");
        true
    }

    fn function_body(&mut self) {
        if self.at("{") {
            self.block();
        } else if self.eat("=") {
            if !self.expr() {
                self.error();
            }
            self.eat(";");
        } else {
            self.eat(";");
        }
    }

    pub(super) fn destructuring(&mut self) {
        let end = if self.eat("[") {
            "]"
        } else {
            self.expect("(");
            ")"
        };
        while !self.eof() && !self.at(end) {
            let entry = self.start();
            self.modifiers();
            if matches!(self.text(), "val" | "var") {
                self.bump();
            }
            self.name();
            if self.eat(":") {
                self.required_type();
            }
            if end == ")" && self.eat("=") {
                let r = self.start();
                self.name();
                self.done(r, "REFERENCE_EXPRESSION");
            }
            self.done(entry, "DESTRUCTURING_DECLARATION_ENTRY");
            if !self.eat(",") {
                break;
            }
        }
        self.expect(end);
    }

    fn property(&mut self, mode: DeclMode) -> &'static str {
        if matches!(self.text(), "val" | "var") {
            self.bump();
        }
        self.type_params();
        let multi = (self.at("(") && self.following_paren() != ".") || self.at("[");
        if multi {
            let entries = self.start();
            self.destructuring();
            if matches!(mode, DeclMode::File | DeclMode::Member) {
                self.done(entries, "ERROR_ELEMENT");
            }
        } else {
            self.receiver_and_name(true);
        }
        if self.eat(":") {
            self.required_type();
        }
        self.constraints();
        if self.eat("=") {
            if !self.expr() {
                self.error();
            }
        } else if self.at("by") {
            let d = self.start();
            self.keyword("by");
            if !self.expr() {
                self.error();
            }
            self.done(d, "PROPERTY_DELEGATE");
        }
        if mode != DeclMode::Local && !multi {
            self.eat(";");
            loop {
                let a = self.start();
                self.modifiers();
                let field = self.keyword("field");
                if !field && !self.keyword("get") && !self.keyword("set") {
                    self.rewind(a);
                    break;
                }
                if self.at("(") {
                    self.value_params();
                }
                if self.eat(":") {
                    self.required_type();
                }
                if !field {
                    self.contract();
                }
                self.function_body();
                self.finish_decl(
                    a,
                    if field {
                        "BACKING_FIELD"
                    } else {
                        "PROPERTY_ACCESSOR"
                    },
                    true,
                );
            }
            self.eat(";");
            if self.nth_text_at(self.pos - 1) != ";" {
                let e = self.start();
                while !self.eof()
                    && !self.newline()
                    && !matches!(
                        self.text(),
                        "}" | "{"
                            | ";"
                            | "fun"
                            | "val"
                            | "var"
                            | "object"
                            | "class"
                            | "interface"
                            | "typealias"
                    )
                {
                    self.bump();
                }
                if self.pos != e.pos {
                    self.done(e, "ERROR_ELEMENT");
                }
            }
        }
        if multi {
            "DESTRUCTURING_DECLARATION"
        } else {
            "PROPERTY"
        }
    }
}
