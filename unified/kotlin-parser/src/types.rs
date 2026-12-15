use crate::Parser;

impl Parser<'_> {
    pub(super) fn type_ref(&mut self) -> bool {
        let m = self.start();
        if !self.type_contents(true, true) {
            return false;
        }
        self.done(m, "TYPE_REFERENCE");
        true
    }

    pub(super) fn restricted_type_ref(&mut self) -> bool {
        let m = self.start();
        if !self.type_contents(false, false) {
            return false;
        }
        self.done(m, "TYPE_REFERENCE");
        true
    }

    pub(super) fn required_type(&mut self) {
        if !self.type_ref() {
            let m = self.start();
            self.error();
            self.done(m, "TYPE_REFERENCE");
        }
    }

    fn type_contents(&mut self, allow_intersection: bool, allow_union: bool) -> bool {
        if !self.enter() {
            return false;
        }
        let m = self.start();
        while self.annotation()
            || (self.at("suspend")
                && !matches!(self.nth(1), "," | ")" | ">")
                && self.keyword("suspend"))
        {}
        if m.pos != self.pos {
            self.done(m, "MODIFIER_LIST");
        }
        let elem = self.start();
        if self.at("context") && self.nth_at(1, "(") {
            self.context_params();
        }
        if self.at("dynamic") && !matches!(self.nth(1), "." | "<") {
            self.keyword("dynamic");
            self.done(elem, "DYNAMIC_TYPE");
        } else if self.kind() == "IDENTIFIER" {
            self.user_type();
        } else if self.at("(") {
            if self.following_paren() == "->" {
                self.function_type_tail();
                self.done(elem, "FUNCTION_TYPE");
            } else {
                self.bump();
                if !self.type_contents(true, true) {
                    self.error();
                }
                self.expect(")");
            }
        } else {
            self.rewind(m);
            self.leave();
            return false;
        }
        while self.at("?")
            && !(self.adjacent_next()
                && (self.nth_at(1, ":") || (!allow_intersection && self.nth_at(1, "."))))
        {
            self.bump();
            self.done(elem, "NULLABLE_TYPE");
        }
        if self.at(".") && self.nth_at(1, "(") {
            self.done(elem, "TYPE_REFERENCE");
            self.done(elem, "FUNCTION_TYPE_RECEIVER");
            self.bump();
            self.function_type_tail();
            self.done(elem, "FUNCTION_TYPE");
        }
        if allow_intersection && self.at("&") {
            self.done(elem, "TYPE_REFERENCE");
            self.bump();
            let rhs = self.start();
            if !self.type_contents(true, false) {
                self.error();
            }
            self.done(rhs, "TYPE_REFERENCE");
            self.done(elem, "INTERSECTION_TYPE");
        }
        if allow_union && self.at("|") && !(self.adjacent_next() && self.nth_at(1, ".")) {
            self.done(elem, "TYPE_REFERENCE");
            while self.eat("|") {
                let rhs = self.start();
                if !self.type_contents(true, false) {
                    self.error();
                }
                self.done(rhs, "TYPE_REFERENCE");
            }
            self.done(elem, "UNION_TYPE");
        }
        self.leave();
        true
    }

    pub(super) fn following_paren(&self) -> &str {
        let mut depth = 1;
        for n in 1..self.limit - self.pos {
            match self.nth(n) {
                "(" => depth += 1,
                ")" => {
                    depth -= 1;
                    if depth == 0 {
                        return self.nth(n + 1);
                    }
                }
                ";" | "}" => break,
                _ => {}
            }
        }
        ""
    }

    fn function_type_tail(&mut self) {
        self.params(true);
        self.expect("->");
        self.required_type();
    }

    pub(super) fn user_type(&mut self) {
        let m = self.start();
        loop {
            let r = self.start();
            if !self.identifier() {
                self.error();
                break;
            }
            self.done(r, "REFERENCE_EXPRESSION");
            if self.at("<") {
                self.type_args();
            }
            if !self.at(".") || self.nth_at(1, "(") {
                break;
            }
            self.done(m, "USER_TYPE");
            self.bump();
        }
        self.done(m, "USER_TYPE");
    }

    pub(super) fn type_args(&mut self) -> bool {
        let list = self.start();
        if !self.eat("<") {
            return false;
        }
        let nl = self.set_newlines(false);
        while !self.eof() && !self.at(">") {
            let item = self.start();
            let mods = self.start();
            while !matches!(self.nth(1), "," | ">" | ":")
                && (self.keyword("in") || self.keyword("out"))
            {}
            if mods.pos != self.pos {
                self.done(mods, "MODIFIER_LIST");
            }
            if !self.eat("*") {
                self.required_type();
            }
            self.done(item, "TYPE_PROJECTION");
            if !self.eat(",") {
                break;
            }
        }
        let closed = self.eat(">");
        if !closed {
            self.error();
        }
        self.set_newlines(nl);
        self.done(list, "TYPE_ARGUMENT_LIST");
        closed
    }

    pub(super) fn type_params(&mut self) {
        let list = self.start();
        if !self.eat("<") {
            return;
        }
        while !self.eof() && !self.at(">") {
            let item = self.start();
            self.modifiers();
            self.name();
            if self.eat(":") {
                self.required_type();
            }
            self.done(item, "TYPE_PARAMETER");
            if !self.eat(",") {
                break;
            }
        }
        self.expect(">");
        self.done(list, "TYPE_PARAMETER_LIST");
    }

    pub(super) fn constraints(&mut self) {
        if !self.keyword("where") {
            return;
        }
        let list = self.start();
        loop {
            let item = self.start();
            self.annotations();
            let r = self.start();
            self.name();
            self.done(r, "REFERENCE_EXPRESSION");
            self.expect(":");
            self.required_type();
            self.done(item, "TYPE_CONSTRAINT");
            if !self.eat(",") {
                break;
            }
        }
        self.done(list, "TYPE_CONSTRAINT_LIST");
    }

    pub(super) fn value_params(&mut self) {
        self.params(false);
    }

    fn params(&mut self, function_type: bool) {
        let list = self.start();
        self.expect("(");
        let nl = self.set_newlines(false);
        while !self.eof() && !self.at(")") {
            let item = self.start();
            self.modifiers();
            if function_type && !self.nth_at(1, ":") {
                self.required_type();
            } else {
                if self.at("val") || self.at("var") {
                    self.bump();
                }
                self.name();
                if self.eat(":") {
                    self.required_type();
                }
                if self.eat("=") && !self.expr() {
                    self.error();
                }
            }
            self.finish_decl(item, "VALUE_PARAMETER", false);
            if !self.eat(",") {
                break;
            }
        }
        self.expect(")");
        self.set_newlines(nl);
        self.done(list, "VALUE_PARAMETER_LIST");
    }

    pub(super) fn context_params(&mut self) {
        let list = self.start();
        self.keyword("context");
        self.expect("(");
        while !self.eof() && !self.at(")") {
            let item = self.start();
            if self.nth_at(1, ":") {
                self.name();
                self.bump();
                self.required_type();
                self.done(item, "VALUE_PARAMETER");
            } else {
                self.required_type();
                self.done(item, "CONTEXT_RECEIVER");
            }
            if !self.eat(",") {
                break;
            }
        }
        self.expect(")");
        self.done(list, "CONTEXT_PARAMETER_LIST");
    }
}
