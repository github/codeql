use crate::{Mark, Parser, lexer};

impl Parser<'_> {
    pub(crate) fn expr(&mut self) -> bool {
        self.binary(1).is_some()
    }

    pub(super) fn statement_expr(&mut self) -> bool {
        if self.at("@") {
            let m = self.start();
            if self.annotations() && self.newline() {
                self.required_expr();
                self.done(m, "ANNOTATED_EXPRESSION");
                return true;
            }
            self.rewind(m);
        }
        self.expr()
    }

    fn required_expr(&mut self) {
        if !self.expr() {
            self.error();
        }
    }

    fn expression_first(&self) -> bool {
        matches!(
            self.kind(),
            "IDENTIFIER"
                | "INTERPOLATION_PREFIX"
                | "OPEN_QUOTE"
                | "INTEGER_LITERAL"
                | "CHARACTER_LITERAL"
                | "FLOAT_CONSTANT"
        ) || matches!(
            self.text(),
            "-" | "+"
                | "--"
                | "++"
                | "!"
                | "::"
                | "("
                | "["
                | "{"
                | "true"
                | "false"
                | "null"
                | "fun"
                | "this"
                | "super"
                | "if"
                | "when"
                | "try"
                | "object"
                | "throw"
                | "return"
                | "continue"
                | "break"
                | "for"
                | "while"
                | "do"
                | "@"
        )
    }

    fn empty_before_token(&mut self, kind: &'static str) {
        let raw = self.raw(self.pos);
        self.push(kind, raw..raw, vec![], false);
    }

    fn wrapped_token(&mut self, kind: &'static str) {
        let m = self.start();
        self.bump();
        self.done(m, kind);
    }

    fn joined(&self, first: &str, second: &str) -> bool {
        self.at(first) && self.adjacent_next() && self.nth_at(1, second)
    }

    fn continued_line(&self) -> bool {
        !self.newline()
            || matches!(self.text(), "." | ":" | "as" | "as?" | "&&" | "||")
            || self.joined("?", ":")
            || self.joined("?", ".")
            || self.joined("|", ".")
    }

    fn precedence(&self) -> u8 {
        match self.text() {
            "=" | "+=" | "-=" | "*=" | "/=" | "%=" => 1,
            "||" => 2,
            "&&" => 3,
            "==" | "!=" | "===" | "!==" => 4,
            "<" | ">" | "<=" | ">=" => 5,
            "in" | "!in" | "is" | "!is" => 6,
            "?" if self.joined("?", ":") => 7,
            _ if self.kind() == "IDENTIFIER" => 8,
            ".." | "..<" => 9,
            "+" | "-" => 10,
            "*" | "/" | "%" => 11,
            "as" | "as?" => 12,
            _ => 0,
        }
    }

    // Type tests bind a type, not an expression. Propagate their precedence
    // ceiling so a tighter operator cannot subsequently attach to that type.
    fn binary(&mut self, min: u8) -> Option<u8> {
        let m = self.start();
        if !self.prefix() {
            return None;
        }
        let mut ceiling = u8::MAX;
        while self.continued_line() {
            let prec = self.precedence();
            if prec < min || prec > ceiling {
                break;
            }
            let kind = match self.text() {
                "as" | "as?" => "BINARY_WITH_TYPE",
                "is" | "!is" => "IS_EXPRESSION",
                _ => "BINARY_EXPRESSION",
            };
            if prec == 7 {
                let op = self.start();
                self.bump_joined("ELVIS");
                self.done(op, "OPERATION_REFERENCE");
            } else {
                self.wrapped_token("OPERATION_REFERENCE");
            }
            if kind != "BINARY_EXPRESSION" {
                if !self.restricted_type_ref() {
                    self.error();
                }
                ceiling = prec;
            } else if let Some(rhs_ceiling) = self.binary(prec + 1) {
                ceiling = rhs_ceiling;
            } else if self.eof()
                || self.newline()
                || matches!(self.text(), ";" | "->" | "," | "}" | ")" | "]")
            {
                self.error();
            } else {
                self.reject();
            }
            self.done(m, kind);
        }
        Some(ceiling)
    }

    fn label_def_start(&self) -> bool {
        self.kind() == "IDENTIFIER" && self.adjacent_next() && self.nth_at(1, "@")
    }

    fn label(&mut self) {
        let m = self.start();
        self.bump();
        self.bump();
        self.done(m, "LABEL");
        self.done(m, "LABEL_QUALIFIER");
    }

    fn label_reference(&mut self) {
        if self.at("@") && !self.newline() {
            if self.pos > 0 && self.raw(self.pos - 1) + 1 != self.raw(self.pos) {
                self.error();
            }
            let m = self.start();
            let adjacent = self.adjacent_next();
            self.bump();
            if adjacent && self.identifier() {
                self.done(m, "LABEL");
                self.done(m, "LABEL_QUALIFIER");
            } else {
                self.done(m, "ERROR_ELEMENT");
            }
        }
    }

    fn prefix(&mut self) -> bool {
        if !self.enter() {
            return false;
        }
        let m = self.start();
        let kind = if self.label_def_start() {
            self.label();
            Some("LABELED_EXPRESSION")
        } else if matches!(self.text(), "+" | "-" | "!" | "++" | "--") {
            self.wrapped_token("OPERATION_REFERENCE");
            Some("PREFIX_EXPRESSION")
        } else if self.at("@") && self.annotations() {
            if matches!(
                self.text(),
                "fun" | "val" | "var" | "class" | "interface" | "object" | "typealias"
            ) {
                self.rewind(m);
                let parsed = self.decl(true);
                self.leave();
                return parsed;
            }
            Some("ANNOTATED_EXPRESSION")
        } else {
            None
        };
        let parsed = if let Some(kind) = kind {
            if !self.prefix() {
                self.error();
            }
            self.done(m, kind);
            true
        } else {
            self.postfix()
        };
        self.leave();
        parsed
    }

    fn postfix(&mut self) -> bool {
        let m = self.start();
        if self.at("::") {
            self.double_colon(m);
        } else if !self.atom() {
            return false;
        }
        while self.continued_line() {
            let kind = if self.at("[") {
                self.square_list("INDICES");
                "ARRAY_ACCESS_EXPRESSION"
            } else if self.call_suffix() {
                "CALL_EXPRESSION"
            } else if self.at(".") || self.joined("?", ".") || self.joined("|", ".") {
                let kind = if self.eat(".") {
                    "DOT_QUALIFIED_EXPRESSION"
                } else if self.at("?") {
                    self.bump_joined("SAFE_ACCESS");
                    "SAFE_ACCESS_EXPRESSION"
                } else {
                    self.bump_joined("ERROR_SAFE_ACCESS");
                    "ERROR_SAFE_ACCESS_EXPRESSION"
                };
                let selector = self.start();
                if !self.atom() {
                    self.error();
                } else if !self.newline() && self.call_suffix() {
                    self.done(selector, "CALL_EXPRESSION");
                }
                kind
            } else if matches!(self.text(), "++" | "--") || self.joined("!", "!") {
                let op = self.start();
                if self.at("!") {
                    self.bump_joined("EXCLEXCL");
                } else {
                    self.bump();
                }
                self.done(op, "OPERATION_REFERENCE");
                "POSTFIX_EXPRESSION"
            } else {
                let q = self.start();
                while self.eat("?") {}
                if self.at("::") {
                    self.double_colon(m);
                    continue;
                }
                self.rewind(q);
                break;
            };
            self.done(m, kind);
        }
        true
    }

    fn double_colon(&mut self, m: Mark) {
        self.bump();
        if self.eat("class") {
            self.done(m, "CLASS_LITERAL_EXPRESSION");
        } else {
            let reference = self.start();
            if !self.identifier() {
                self.error();
            }
            self.done(reference, "REFERENCE_EXPRESSION");
            if self.at("<") {
                let args = self.start();
                if self.type_args() {
                    self.arena.last_mut().unwrap().kind = "ERROR_ELEMENT";
                } else {
                    self.rewind(args);
                }
            }
            if !self.newline() && self.at("(") {
                let args = self.start();
                self.call_suffix();
                self.done(args, "ERROR_ELEMENT");
            }
            self.done(m, "CALLABLE_REFERENCE_EXPRESSION");
        }
    }

    fn call_suffix(&mut self) -> bool {
        let mut parsed = false;
        if self.at("<") {
            let mark = self.start();
            if !self.type_args() {
                self.rewind(mark);
                return false;
            }
            parsed = true;
        }
        if self.at("(") && (!parsed || !self.newline()) {
            self.value_arguments();
            parsed = true;
        }
        while (self.at("{") || self.at("@") || self.label_def_start())
            && self.allow_trailing_lambda()
        {
            let m = self.start();
            if !self.annotated_lambda(false) {
                break;
            }
            self.done(m, "LAMBDA_ARGUMENT");
            parsed = true;
        }
        parsed
    }

    pub(crate) fn value_arguments(&mut self) {
        let list = self.start();
        let old = self.set_newlines(false);
        self.expect("(");
        while !self.at(")") && !self.eof() {
            let arg = self.start();
            if self.kind() == "IDENTIFIER" && self.nth_at(1, "=") {
                self.wrapped_token("REFERENCE_EXPRESSION");
                self.done(arg, "VALUE_ARGUMENT_NAME");
                self.bump();
            }
            self.eat("*");
            self.required_expr();
            self.done(arg, "VALUE_ARGUMENT");
            if self.at(":")
                && self.pos + 1 < self.limit
                && self.tokens[self.raw(self.pos + 1)].kind == "IDENTIFIER"
            {
                let ty = self.start();
                self.bump();
                self.bump();
                self.done(ty, "ERROR_ELEMENT");
            }
            if !self.eat(",") {
                if self.pos != arg.pos && self.expression_first() {
                    self.error();
                    continue;
                }
                break;
            }
        }
        self.expect(")");
        self.set_newlines(old);
        self.done(list, "VALUE_ARGUMENT_LIST");
    }

    fn square_list(&mut self, kind: &'static str) {
        let m = self.start();
        let old = self.set_newlines(false);
        self.bump();
        if kind == "INDICES" && self.at("]") {
            self.error();
        }
        while !self.at("]") && !self.eof() {
            self.required_expr();
            if !self.eat(",") {
                break;
            }
        }
        self.expect("]");
        self.set_newlines(old);
        self.done(m, kind);
    }

    fn atom(&mut self) -> bool {
        let m = self.start();
        let kind = match self.kind() {
            "IDENTIFIER" => {
                if self.at("context") && self.nth_at(1, "(") {
                    self.modifiers();
                    let function = self.at("fun");
                    self.rewind(m);
                    if function && self.decl(true) {
                        return true;
                    }
                }
                self.wrapped_token("REFERENCE_EXPRESSION");
                return true;
            }
            "INTEGER_LITERAL" => "INTEGER_CONSTANT",
            "FLOAT_CONSTANT" => "FLOAT_CONSTANT",
            "CHARACTER_LITERAL" => "CHARACTER_CONSTANT",
            "OPEN_QUOTE" | "INTERPOLATION_PREFIX" => {
                self.string_template();
                return true;
            }
            _ => match self.text() {
                "true" | "false" => "BOOLEAN_CONSTANT",
                "null" => "NULL",
                "(" => {
                    let old = self.set_newlines(false);
                    self.bump();
                    self.required_expr();
                    self.expect(")");
                    self.set_newlines(old);
                    self.done(m, "PARENTHESIZED");
                    return true;
                }
                "[" => {
                    self.square_list("COLLECTION_LITERAL_EXPRESSION");
                    return true;
                }
                "{" => {
                    self.lambda();
                    return true;
                }
                "this" | "super" => {
                    self.receiver_reference();
                    return true;
                }
                "return" | "continue" | "break" | "throw" => {
                    let kind = match self.text() {
                        "break" => "BREAK",
                        "continue" => "CONTINUE",
                        "throw" => "THROW",
                        _ => "RETURN",
                    };
                    self.bump();
                    if kind == "THROW" {
                        self.required_expr();
                    } else {
                        self.label_reference();
                        if kind == "RETURN" && !self.newline() {
                            self.expr();
                        }
                    }
                    self.done(m, kind);
                    return true;
                }
                "if" | "when" | "try" | "while" | "do" | "for" => {
                    self.control();
                    return true;
                }
                "object" => {
                    if !self.decl(true) {
                        return false;
                    }
                    self.done(m, "OBJECT_LITERAL");
                    return true;
                }
                "fun" => {
                    self.anonymous_function();
                    return true;
                }
                "class" | "val" | "var" | "interface" | "typealias" => {
                    return self.decl(true);
                }
                _ => return false,
            },
        };
        self.wrapped_token(kind);
        true
    }

    fn receiver_reference(&mut self) {
        let m = self.start();
        let is_super = self.at("super");
        self.wrapped_token("REFERENCE_EXPRESSION");
        if is_super && self.at("<") {
            let ty = self.start();
            let old = self.set_newlines(false);
            self.bump();
            if !self.type_ref() || !self.eat(">") {
                self.rewind(ty);
            }
            self.set_newlines(old);
        }
        self.label_reference();
        self.done(
            m,
            if is_super {
                "SUPER_EXPRESSION"
            } else {
                "THIS_EXPRESSION"
            },
        );
    }

    fn string_template(&mut self) {
        let template = self.start();
        if self.kind() == "INTERPOLATION_PREFIX" {
            self.wrapped_token("STRING_INTERPOLATION_PREFIX");
        }
        self.bump();
        loop {
            let m = self.start();
            match self.kind() {
                "" => {
                    self.error();
                    break;
                }
                "CLOSING_QUOTE" => {
                    self.bump();
                    break;
                }
                "DANGLING_NEWLINE" => {
                    self.wrapped_token("ERROR_ELEMENT");
                    break;
                }
                "REGULAR_STRING_PART" => self.wrapped_token("LITERAL_STRING_TEMPLATE_ENTRY"),
                "ESCAPE_SEQUENCE" => self.wrapped_token("ESCAPE_STRING_TEMPLATE_ENTRY"),
                "SHORT_TEMPLATE_ENTRY_START" => {
                    self.bump();
                    let name = self.start();
                    if self.at("this") {
                        self.wrapped_token("REFERENCE_EXPRESSION");
                        self.done(name, "THIS_EXPRESSION");
                    } else if lexer::keyword(self.text()) != "IDENTIFIER" {
                        self.bump_as(lexer::keyword(self.text()));
                        self.done(name, "ERROR_ELEMENT");
                    } else if self.identifier() {
                        self.done(name, "REFERENCE_EXPRESSION");
                    } else {
                        self.error();
                    }
                    self.done(m, "SHORT_STRING_TEMPLATE_ENTRY");
                }
                "LONG_TEMPLATE_ENTRY_START" => {
                    self.bump();
                    while !self.eof() {
                        let pos = self.pos;
                        self.required_expr();
                        if self.kind() == "LONG_TEMPLATE_ENTRY_END" {
                            self.bump();
                            break;
                        }
                        self.error();
                        if self.pos == pos {
                            self.bump();
                        }
                    }
                    self.done(m, "LONG_STRING_TEMPLATE_ENTRY");
                }
                _ => self.wrapped_token("ERROR_ELEMENT"),
            }
        }
        self.done(template, "STRING_TEMPLATE");
    }

    fn statements(&mut self) {
        while !self.eof() && !self.at("}") {
            if self.eat(";") {
                continue;
            }
            let pos = self.pos;
            self.statement();
            if self.pos == pos {
                self.reject();
            } else if !self.eof()
                && !self.newline()
                && !matches!(self.text(), ";" | "}")
                && self.tokens[self.raw(self.pos - 1)].kind != "SEMICOLON"
            {
                let remainder = self.start();
                if !matches!(
                    self.text(),
                    "val"
                        | "var"
                        | "fun"
                        | "class"
                        | "interface"
                        | "typealias"
                        | "true"
                        | "false"
                        | "null"
                        | "this"
                        | "super"
                        | "if"
                        | "when"
                        | "try"
                        | "object"
                        | "throw"
                        | "return"
                        | "continue"
                        | "break"
                        | "for"
                        | "while"
                        | "do"
                ) {
                    while !self.eof() && !self.newline() && !matches!(self.text(), ";" | "{" | "}")
                    {
                        self.bump();
                    }
                }
                self.done(remainder, "ERROR_ELEMENT");
            }
        }
    }

    pub(crate) fn block(&mut self) {
        let m = self.start();
        let old = self.set_newlines(true);
        if self.eat("{") {
            self.statements();
            self.expect("}");
        } else {
            self.error();
        }
        self.set_newlines(old);
        self.done(m, "BLOCK");
    }

    fn annotated_lambda(&mut self, prefer_block: bool) -> bool {
        let m = self.start();
        let annotated = self.at("@") && self.annotations();
        let label = self.start();
        let labeled = self.label_def_start();
        if labeled {
            self.label();
        }
        if !self.at("{") {
            self.rewind(m);
            return false;
        }
        self.lambda_or_block(prefer_block);
        if labeled {
            self.done(label, "LABELED_EXPRESSION");
        }
        if annotated {
            self.done(m, "ANNOTATED_EXPRESSION");
        }
        true
    }

    pub(crate) fn lambda(&mut self) {
        self.lambda_or_block(false);
    }

    fn lambda_or_block(&mut self, prefer_block: bool) {
        let m = self.start();
        let old = self.set_newlines(true);
        self.bump();
        let params = self.start();
        let has_params = if self.at("->") {
            self.empty_before_token("VALUE_PARAMETER_LIST");
            self.bump();
            true
        } else if self.kind() == "IDENTIFIER" || matches!(self.text(), "(" | "[" | ":") {
            let prefer_params = matches!(self.nth(1), "," | ":");
            loop {
                let param = self.start();
                if matches!(self.text(), "(" | "[") {
                    self.destructuring();
                    self.done(param, "DESTRUCTURING_DECLARATION");
                } else {
                    self.name();
                }
                if self.eat(":") && !self.type_ref() {
                    self.error();
                }
                self.done(param, "VALUE_PARAMETER");
                if !self.eat(",") || self.at("->") {
                    break;
                }
            }
            if self.at("->") {
                self.done(params, "VALUE_PARAMETER_LIST");
                self.bump();
                true
            } else if prefer_params && self.at("}") {
                self.error();
                self.done(params, "VALUE_PARAMETER_LIST");
                true
            } else {
                self.rewind(params);
                false
            }
        } else {
            false
        };
        let lambda = has_params || !prefer_block;
        let body = self.start();
        self.statements();
        if lambda {
            self.done(body, "BLOCK");
            // Lambda braces belong to FUNCTION_LITERAL. Comments between a
            // brace/arrow and the statements belong to its inner BLOCK.
            let mut start = self.raw(body.pos - 1) + 1;
            let mut end = self.raw(self.pos);
            while start < end && self.tokens[start].kind == "WHITE_SPACE" {
                start += 1;
            }
            while end > start && self.tokens[end - 1].kind == "WHITE_SPACE" {
                end -= 1;
            }
            let block = *self.forest.last().unwrap();
            if !self.arena[block].children.is_empty() {
                let raw = &self.arena[block].raw;
                start = start.min(raw.start);
                end = end.max(raw.end);
            }
            if let Some(&previous) = self.forest.get(body.forest - 1) {
                start = start.max(self.arena[previous].raw.end);
            }
            self.arena[block].raw = start..end;
        }
        self.expect("}");
        self.set_newlines(old);
        if lambda {
            self.done(m, "FUNCTION_LITERAL");
            self.done(m, "LAMBDA_EXPRESSION");
        } else {
            self.done(m, "BLOCK");
        }
    }

    fn condition(&mut self) {
        let old = self.set_newlines(false);
        if self.eat("(") {
            let m = self.start();
            self.required_expr();
            self.done(m, "CONDITION");
            self.expect(")");
        } else {
            self.error();
        }
        self.set_newlines(old);
    }

    fn control_body(&mut self) {
        if !self.annotated_lambda(true) && !self.statement_expr() {
            self.empty_before_token("ERROR_ELEMENT");
        }
    }

    fn loop_body(&mut self) {
        let m = self.start();
        if !self.at(";") {
            self.control_body();
            self.done(m, "BODY");
        } else {
            self.empty_before_token("BODY");
        }
    }

    fn control(&mut self) {
        let m = self.start();
        let keyword = self.text();
        self.bump();
        let kind = match keyword {
            "if" => {
                self.condition();
                let branch = self.start();
                if !matches!(self.text(), "else" | ";") {
                    self.control_body();
                }
                if self.at(";") && self.nth_at(1, "else") {
                    self.bump();
                }
                if self.forest.len() == branch.forest {
                    self.empty_before_token("THEN");
                } else {
                    self.done(branch, "THEN");
                }
                if self.at("else") && !self.nth_at(1, "->") {
                    self.bump();
                    let branch = self.start();
                    if !self.at(";") {
                        self.control_body();
                        self.done(branch, "ELSE");
                    } else {
                        self.empty_before_token("ELSE");
                    }
                }
                "IF"
            }
            "when" => {
                self.when_body();
                "WHEN"
            }
            "try" => {
                self.block();
                let mut handled = false;
                while self.at("catch") {
                    handled = true;
                    let catch = self.start();
                    self.keyword("catch");
                    if self.at("(") {
                        self.value_params();
                    } else {
                        self.error();
                    }
                    if self.at("{") {
                        self.block();
                    } else {
                        self.error();
                    }
                    self.done(catch, "CATCH");
                }
                if self.at("finally") {
                    handled = true;
                    let finally = self.start();
                    self.keyword("finally");
                    self.block();
                    self.done(finally, "FINALLY");
                }
                if !handled {
                    self.error();
                }
                "TRY"
            }
            "for" => {
                self.for_header();
                self.loop_body();
                "FOR"
            }
            "do" => {
                if !self.at("while") {
                    self.loop_body();
                }
                if self.eat("while") {
                    self.condition();
                } else {
                    self.error();
                }
                "DO_WHILE"
            }
            _ => {
                self.condition();
                self.loop_body();
                "WHILE"
            }
        };
        self.done(m, kind);
    }

    fn for_header(&mut self) {
        if !self.eat("(") {
            self.error();
            return;
        }
        let old = self.set_newlines(false);
        if self.at(")") {
            self.error();
        } else {
            let param = self.start();
            self.modifiers();
            if matches!(self.text(), "val" | "var") {
                self.bump();
            }
            if matches!(self.text(), "(" | "[") {
                let entries = self.start();
                self.destructuring();
                self.done(entries, "DESTRUCTURING_DECLARATION");
            } else {
                self.name();
                if self.eat(":") && !self.type_ref() {
                    self.error();
                }
            }
            self.done(param, "VALUE_PARAMETER");
            if self.eat("in") {
                let range = self.start();
                self.required_expr();
                self.done(range, "LOOP_RANGE");
            } else {
                self.error();
            }
        }
        self.expect(")");
        self.set_newlines(old);
    }

    fn when_body(&mut self) {
        let old = self.set_newlines(false);
        if self.eat("(") {
            self.required_expr();
            self.expect(")");
        }
        self.set_newlines(true);
        if self.eat("{") {
            while !self.eof() && !self.at("}") {
                let entry = self.start();
                let pos = self.pos;
                if !self.eat("else") {
                    loop {
                        let cond = self.start();
                        self.set_newlines(false);
                        let kind = match self.text() {
                            "in" | "!in" => {
                                self.wrapped_token("OPERATION_REFERENCE");
                                self.required_expr();
                                "WHEN_CONDITION_IN_RANGE"
                            }
                            "is" | "!is" => {
                                self.bump();
                                if !self.type_ref() {
                                    self.error();
                                }
                                "WHEN_CONDITION_IS_PATTERN"
                            }
                            _ => {
                                if !self.expr() {
                                    self.empty_before_token("ERROR_ELEMENT");
                                }
                                "WHEN_CONDITION_WITH_EXPRESSION"
                            }
                        };
                        self.done(cond, kind);
                        self.set_newlines(true);
                        if !self.eat(",") || self.at("->") {
                            break;
                        }
                    }
                }
                if self.at("if") {
                    let guard = self.start();
                    self.bump();
                    self.required_expr();
                    self.done(guard, "WHEN_ENTRY_GUARD");
                }
                self.expect("->");
                self.control_body();
                if self.pos == pos {
                    self.reject();
                }
                self.done(entry, "WHEN_ENTRY");
                self.eat(";");
            }
            self.expect("}");
        } else {
            self.error();
        }
        self.set_newlines(old);
    }
}
