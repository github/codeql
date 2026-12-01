// Derived from Woodstox 3.2.4 (wstx-asl), Copyright (c) 2004- Tatu Saloranta, licensed under the
// Apache License, Version 2.0 (see the crate's NOTICE file): com.ctc.wstx.sr.StreamScanner and
// com.ctc.wstx.ent.EntityDecl and its subclasses.

//! Port of `StreamScanner`, the input handling shared by the document reader and the DTD reader.

use std::rc::Rc;

use super::chars;
use super::error::{
    Exc, Location, Res, SUFFIX_EOF_EXP_NAME, SUFFIX_IN_ENTITY_REF, StreamClass, char_desc,
};
use super::input::{BufId, InputData, Inputs, SourceId};

/// An interned name (Java compares these by identity, which equals value equality here).
pub type Name = Rc<str>;

/// Port of `com.ctc.wstx.ent.EntityDecl` and its subclasses.
#[derive(Debug)]
pub struct EntityDecl {
    pub name: Name,
    pub location: Location,
    pub declared_externally: bool,
    pub kind: EntityKind,
}

#[derive(Debug)]
pub enum EntityKind {
    /// `IntEntity`: the replacement text lives in a buffer of the arena.
    Int {
        repl: BufId,
        len: usize,
        content_location: Location,
    },
    /// `ParsedExtEntity`.
    ParsedExt,
    /// `UnparsedExtEntity`.
    UnparsedExt,
}

impl EntityDecl {
    pub fn is_external(&self) -> bool {
        !matches!(self.kind, EntityKind::Int { .. })
    }

    pub fn is_parsed(&self) -> bool {
        !matches!(self.kind, EntityKind::UnparsedExt)
    }
}

/// The `Object extraArg` of `StreamScanner#findEntity`: which entity kind the DTD reader looks
/// up.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum EntArg {
    None,
    Ge,
    Pe,
}

/// The abstract methods of `StreamScanner` that `BasicStreamReader` and `FullDTDReader`
/// implement.
pub trait Hooks {
    fn find_entity(
        &mut self,
        sc: &mut Scanner,
        id: &str,
        arg: EntArg,
    ) -> Res<Option<Rc<EntityDecl>>>;
    fn handle_undeclared_entity(&mut self, sc: &mut Scanner, id: &str) -> Res<()>;
    fn handle_incomplete_entity_problem(&mut self, sc: &mut Scanner, closing: SourceId) -> Res<()>;
    fn handle_expanded_surrogate(&mut self, sc: &mut Scanner, first: u16, second: u16) -> u16;
}

const CHAR_SPACE: u16 = 0x20;
const CHAR_LOWEST_LEGAL_LOCALNAME_CHAR: u16 = b'-' as u16;
const MAX_UNICODE_CHAR: i32 = 0x0010_FFFF;

pub const fn ch(c: u8) -> u16 {
    c as u16
}

/// Port of `StreamScanner`'s state (with `WstxInputData`).
pub struct Scanner {
    pub d: InputData,
    pub io: Inputs,
    pub replace_entities: bool,
    pub curr_name: Option<Name>,
    pub input: SourceId,
    pub root_input: SourceId,
    pub curr_depth: i32,
    pub input_top_depth: i32,
    pub token_total: i64,
    pub token_row: i32,
    pub token_col: i64,
    pub doc_xml_version: i32,
}

/// `sPubidValidity`.
fn is_pubid_char(c: u16) -> bool {
    c < 0x80
        && (matches!(c as u8, b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9')
            || b"\n\r -'()+,./:=?;!*#@$_%".contains(&(c as u8)))
}

impl Scanner {
    pub fn new(io: Inputs, input: SourceId, buf: BufId) -> Self {
        Scanner {
            d: InputData::new(buf),
            io,
            replace_entities: false,
            curr_name: None,
            input,
            root_input: input,
            curr_depth: 0,
            input_top_depth: 0,
            token_total: 0,
            token_row: 1,
            token_col: 0,
            doc_xml_version: 0,
        }
    }

    /// `mInputBuffer[i]` within the current input.
    #[inline]
    pub fn at(&self, i: usize) -> u16 {
        self.io.bufs.get(self.d.buf)[i]
    }

    /// `mInputBuffer[i]` where Java may read past the input (stale or out of bounds).
    pub fn at_checked(&self, i: usize) -> Res<u16> {
        let b = self.io.bufs.get(self.d.buf);
        b.get(i)
            .copied()
            .ok_or_else(|| Exc::index_out_of_bounds(i as i64, b.len()))
    }

    pub fn set_at(&mut self, i: usize, c: u16) {
        self.io.bufs.get_mut(self.d.buf)[i] = c;
    }

    /// `mInputBuffer[mInputPtr++]`, for callers that checked `mInputPtr < mInputLen`.
    #[inline]
    pub fn take(&mut self) -> u16 {
        let c = self.at(self.d.ptr);
        self.d.ptr += 1;
        c
    }

    pub fn is_name_start_char(&self, c: u16) -> bool {
        chars::is_name_start_char(c, self.d.xml11)
    }

    pub fn is_name_char(&self, c: u16) -> bool {
        chars::is_name_char(c, self.d.xml11)
    }

    pub fn input_in_buffer(&self) -> usize {
        self.d.len.saturating_sub(self.d.ptr)
    }

    // --- locations and errors -----------------------------------------------------------

    /// Port of `StreamScanner#getLastCharLocation`.
    pub fn last_char_location(&self) -> Location {
        self.io.location(
            self.input,
            self.d.processed + self.d.ptr as i64 - 1,
            self.d.row,
            self.d.ptr as i64 - self.d.row_start,
        )
    }

    /// Port of `StreamScanner#getStartLocation`.
    pub fn start_location(&self) -> Location {
        self.io.location(
            self.input,
            self.token_total,
            self.token_row,
            self.token_col + 1,
        )
    }

    /// Port of `StreamScanner#getCurrentLocation`.
    pub fn current_location(&self) -> Location {
        self.io.location(
            self.input,
            self.d.processed + self.d.ptr as i64,
            self.d.row,
            self.d.ptr as i64 - self.d.row_start + 1,
        )
    }

    /// `constructWfcException`/`throwParseError`.
    pub fn parse_error(&self, msg: impl Into<String>) -> Exc {
        Exc::parsing(msg, self.last_char_location())
    }

    /// Port of `StreamScanner#throwUnexpectedChar`.
    pub fn unexpected_char(&self, i: i32, msg: &str) -> Exc {
        let c = i as u16;
        Exc::stream(
            StreamClass::UnexpectedChar,
            format!("Unexpected character {}{msg}", char_desc(c)),
            Some(self.last_char_location()),
        )
    }

    fn null_char_exc(&self) -> Exc {
        Exc::stream(
            StreamClass::UnexpectedChar,
            "Illegal character (NULL, unicode 0) encountered: not valid in any content",
            Some(self.last_char_location()),
        )
    }

    pub fn null_char(&self) -> Exc {
        self.null_char_exc()
    }

    /// Port of `StreamScanner#throwInvalidSpace(int, boolean)` (the exception, thrown or not).
    pub fn invalid_space(&self, i: i32) -> Exc {
        let c = i as u16;
        if c == 0 {
            return self.null_char_exc();
        }
        let mut msg = format!("Illegal character ({})", char_desc(c));
        if self.d.xml11 {
            msg.push_str(" [note: in XML 1.1, it could be included via entity expansion]");
        }
        Exc::stream(
            StreamClass::UnexpectedChar,
            msg,
            Some(self.last_char_location()),
        )
    }

    pub fn unexpected_eof(&self, msg: &str) -> Exc {
        Exc::stream(
            StreamClass::Eof,
            format!("Unexpected EOF{msg}"),
            Some(self.last_char_location()),
        )
    }

    fn unexpected_eob(&self, msg: &str) -> Exc {
        Exc::stream(
            StreamClass::Eof,
            format!("Unexpected end of input block{msg}"),
            Some(self.last_char_location()),
        )
    }

    // --- reading ------------------------------------------------------------------------

    /// Port of `StreamScanner#getNext`.
    pub fn get_next(&mut self, h: &mut impl Hooks) -> Res<i32> {
        if self.d.ptr >= self.d.len && !self.load_more(h)? {
            return Ok(-1);
        }
        Ok(i32::from(self.take()))
    }

    /// Port of `StreamScanner#peekNext`.
    pub fn peek_next(&mut self) -> Res<i32> {
        if self.d.ptr >= self.d.len && !self.load_more_from_current()? {
            return Ok(-1);
        }
        Ok(i32::from(self.at(self.d.ptr)))
    }

    /// Port of `StreamScanner#getNextChar`.
    pub fn get_next_char(&mut self, h: &mut impl Hooks, err: &str) -> Res<u16> {
        if self.d.ptr >= self.d.len {
            self.load_more_err(h, err)?;
        }
        Ok(self.take())
    }

    /// `(mInputPtr < mInputLen) ? mInputBuffer[mInputPtr++] : getNextChar(err)`.
    #[inline]
    pub fn next_char(&mut self, h: &mut impl Hooks, err: &str) -> Res<u16> {
        if self.d.ptr < self.d.len {
            Ok(self.take())
        } else {
            self.get_next_char(h, err)
        }
    }

    /// Port of `StreamScanner#getNextCharFromCurrent`.
    pub fn get_next_char_from_current(&mut self, err: &str) -> Res<u16> {
        if self.d.ptr >= self.d.len {
            self.load_more_from_current_err(err)?;
        }
        Ok(self.take())
    }

    /// `(mInputPtr < mInputLen) ? mInputBuffer[mInputPtr++] : getNextCharFromCurrent(err)`.
    #[inline]
    pub fn next_char_from_current(&mut self, err: &str) -> Res<u16> {
        if self.d.ptr < self.d.len {
            Ok(self.take())
        } else {
            self.get_next_char_from_current(err)
        }
    }

    /// Port of `StreamScanner#getNextAfterWS`.
    pub fn get_next_after_ws(&mut self, h: &mut impl Hooks) -> Res<i32> {
        if self.d.ptr >= self.d.len && !self.load_more(h)? {
            return Ok(-1);
        }
        let mut c = self.take();
        while c <= CHAR_SPACE {
            if c == ch(b'\n') || c == ch(b'\r') {
                self.skip_crlf(c)?;
            } else if c != CHAR_SPACE && c != ch(b'\t') {
                return Err(self.invalid_space(i32::from(c)));
            }
            if self.d.ptr >= self.d.len && !self.load_more(h)? {
                return Ok(-1);
            }
            c = self.take();
        }
        Ok(i32::from(c))
    }

    /// Port of `StreamScanner#getNextCharAfterWS`.
    pub fn get_next_char_after_ws(&mut self, h: &mut impl Hooks, err: &str) -> Res<u16> {
        if self.d.ptr >= self.d.len {
            self.load_more_err(h, err)?;
        }
        let mut c = self.take();
        while c <= CHAR_SPACE {
            if c == ch(b'\n') || c == ch(b'\r') {
                self.skip_crlf(c)?;
            } else if c != CHAR_SPACE && c != ch(b'\t') {
                return Err(self.invalid_space(i32::from(c)));
            }
            if self.d.ptr >= self.d.len {
                self.load_more_err(h, err)?;
            }
            c = self.take();
        }
        Ok(c)
    }

    /// Port of `StreamScanner#getNextInCurrAfterWS(String)`.
    pub fn get_next_in_curr_after_ws(&mut self, err: &str) -> Res<u16> {
        let c = self.get_next_char_from_current(err)?;
        self.get_next_in_curr_after_ws_from(err, c)
    }

    /// Port of `StreamScanner#getNextInCurrAfterWS(String, char)`.
    pub fn get_next_in_curr_after_ws_from(&mut self, err: &str, mut c: u16) -> Res<u16> {
        while c <= CHAR_SPACE {
            if c == ch(b'\n') || c == ch(b'\r') {
                self.skip_crlf(c)?;
            } else if c != CHAR_SPACE && c != ch(b'\t') {
                return Err(self.invalid_space(i32::from(c)));
            }
            if self.d.ptr >= self.d.len {
                self.load_more_from_current_err(err)?;
            }
            c = self.take();
        }
        Ok(c)
    }

    /// Port of `StreamScanner#skipCRLF`.
    pub fn skip_crlf(&mut self, c: u16) -> Res<bool> {
        let result = if c == ch(b'\r') && self.peek_next()? == i32::from(b'\n') {
            self.d.ptr += 1;
            true
        } else {
            false
        };
        self.d.row += 1;
        self.d.row_start = self.d.ptr as i64;
        Ok(result)
    }

    pub fn mark_lf(&mut self) {
        self.d.row += 1;
        self.d.row_start = self.d.ptr as i64;
    }

    pub fn mark_lf_at(&mut self, ptr: usize) {
        self.d.row += 1;
        self.d.row_start = ptr as i64;
    }

    /// Port of `StreamScanner#initInputSource` (LF normalisation is off for every input).
    pub fn init_input_source(&mut self, new_input: SourceId) {
        self.input = new_input;
        self.d.ptr = 0;
        self.d.len = 0;
        self.input_top_depth = self.curr_depth;
        self.io
            .init_input_location(new_input, &mut self.d, self.curr_depth);
    }

    /// Port of `StreamScanner#loadMore()`.
    pub fn load_more(&mut self, h: &mut impl Hooks) -> Res<bool> {
        let mut input = self.input;
        loop {
            self.d.processed += self.d.len as i64;
            self.d.row_start -= self.d.len as i64;
            let count = self.io.read_into(input, &mut self.d)?;
            if count > 0 {
                return Ok(true);
            }
            self.io.close(input);
            if input == self.root_input {
                return Ok(false);
            }
            let Some(parent) = self.io.parent(input) else {
                return Err(Exc::runtime("java.lang.Error", "Internal error"));
            };
            if self.curr_depth != self.io.scope_id(input) {
                h.handle_incomplete_entity_problem(self, input)?;
            }
            self.input = parent;
            input = parent;
            self.io.restore_context(input, &mut self.d);
            self.input_top_depth = self.io.scope_id(input);
            if self.d.ptr < self.d.len {
                return Ok(true);
            }
        }
    }

    /// Port of `StreamScanner#loadMore(String)`.
    pub fn load_more_err(&mut self, h: &mut impl Hooks, err: &str) -> Res<()> {
        if !self.load_more(h)? {
            return Err(self.unexpected_eof(err));
        }
        Ok(())
    }

    /// Port of `StreamScanner#loadMoreFromCurrent()`.
    pub fn load_more_from_current(&mut self) -> Res<bool> {
        self.d.processed += self.d.len as i64;
        self.d.row_start -= self.d.len as i64;
        let count = self.io.read_into(self.input, &mut self.d)?;
        Ok(count > 0)
    }

    /// Port of `StreamScanner#loadMoreFromCurrent(String)`.
    pub fn load_more_from_current_err(&mut self, err: &str) -> Res<()> {
        if !self.load_more_from_current()? {
            return Err(self.unexpected_eob(err));
        }
        Ok(())
    }

    /// Port of `StreamScanner#ensureInput`.
    pub fn ensure_input(&mut self, min_amount: usize) -> Res<bool> {
        if self.input_in_buffer() >= min_amount {
            return Ok(true);
        }
        self.io.read_more(self.input, &mut self.d, min_amount)
    }

    /// Port of `StreamScanner#closeAllInput(false)`.
    pub fn close_all_input(&mut self) {
        let mut input = self.input;
        loop {
            self.io.close(input);
            if input == self.root_input {
                break;
            }
            let Some(parent) = self.io.parent(input) else {
                break;
            };
            input = parent;
            self.input = parent;
        }
    }

    // --- entities -----------------------------------------------------------------------

    /// Port of `StreamScanner#resolveSimpleEntity`.
    pub fn resolve_simple_entity(&mut self, h: &mut impl Hooks, check_std: bool) -> Res<u16> {
        let mut ptr = self.d.ptr;
        let mut c = self.at_checked(ptr)?;
        ptr += 1;
        if c == ch(b'#') {
            c = self.at_checked(ptr)?;
            ptr += 1;
            let mut value: i32 = 0;
            let input_len = self.d.len;
            if c == ch(b'x') {
                while ptr < input_len {
                    c = self.at(ptr);
                    ptr += 1;
                    if c == ch(b';') {
                        break;
                    }
                    value <<= 4;
                    match c {
                        0x30..=0x39 => value += i32::from(c - 0x30),
                        0x61..=0x66 => value += 10 + i32::from(c - 0x61),
                        0x41..=0x46 => value += 10 + i32::from(c - 0x41),
                        _ => {
                            self.d.ptr = ptr;
                            return Err(self.unexpected_char(
                                i32::from(c),
                                "; expected a hex digit (0-9a-fA-F).",
                            ));
                        }
                    }
                    if value > MAX_UNICODE_CHAR {
                        return Err(self.unicode_overflow());
                    }
                }
            } else {
                while c != ch(b';') {
                    if (0x30..=0x39).contains(&c) {
                        value = value * 10 + i32::from(c - 0x30);
                        if value > MAX_UNICODE_CHAR {
                            return Err(self.unicode_overflow());
                        }
                    } else {
                        self.d.ptr = ptr;
                        return Err(
                            self.unexpected_char(i32::from(c), "; expected a decimal number.")
                        );
                    }
                    if ptr >= input_len {
                        break;
                    }
                    c = self.at(ptr);
                    ptr += 1;
                }
            }
            if c == ch(b';') {
                self.d.ptr = ptr;
                return self.check_and_expand_char(h, value);
            }
        } else if check_std {
            // The rest of `amp;`, `apos;`, `gt;`, `lt;` or `quot;`, and whether Java checks the
            // input length before reading each character.
            let (tail, result): (&[(u8, bool)], u8) = match c {
                0x61 => {
                    let second = self.at_checked(ptr)?;
                    ptr += 1;
                    match second {
                        0x6D => (&[(b'p', false), (b';', true)], b'&'),
                        0x70 => (&[(b'o', false), (b's', true), (b';', true)], b'\''),
                        _ => return Ok(0),
                    }
                }
                0x67 => (&[(b't', false), (b';', false)], b'>'),
                0x6C => (&[(b't', false), (b';', false)], b'<'),
                0x71 => (
                    &[(b'u', false), (b'o', false), (b't', true), (b';', true)],
                    b'"',
                ),
                _ => return Ok(0),
            };
            for &(expected, checked) in tail {
                if checked && ptr >= self.d.len {
                    return Ok(0);
                }
                let next = self.at_checked(ptr)?;
                ptr += 1;
                if next != ch(expected) {
                    return Ok(0);
                }
            }
            self.d.ptr = ptr;
            return Ok(ch(result));
        }
        Ok(0)
    }

    /// Port of `StreamScanner#resolveCharOnlyEntity`.
    pub fn resolve_char_only_entity(&mut self, h: &mut impl Hooks, check_std: bool) -> Res<u16> {
        let mut avail = self.input_in_buffer();
        if avail < 6 {
            self.d.ptr -= 1;
            if !self.ensure_input(6)? {
                avail = self.input_in_buffer();
                if avail < 3 {
                    return Err(self.unexpected_eof(SUFFIX_IN_ENTITY_REF));
                }
            } else {
                avail = 6;
            }
            self.d.ptr += 1;
        }
        let p = self.d.ptr;
        let c = self.at(p);
        if c == ch(b'#') {
            self.d.ptr += 1;
            return self.resolve_char_ent(h);
        }
        if check_std && let Some((len, r)) = self.std_entity_at(p, avail)? {
            self.d.ptr += len;
            return Ok(r);
        }
        Ok(0)
    }

    /// The predefined entity (`amp`, `apos`, `lt`, `gt`, `quot`) starting at `p`, as
    /// `resolveCharOnlyEntity` and `resolveNonCharEntity` recognise them: the length including
    /// the `;` and the character.
    fn std_entity_at(&self, p: usize, avail: usize) -> Res<Option<(usize, u16)>> {
        let at = |i: usize| self.at_checked(p + i);
        let c = at(0)?;
        if c == ch(b'a') {
            let d = at(1)?;
            if d == ch(b'm') {
                if avail >= 4 && at(2)? == ch(b'p') && at(3)? == ch(b';') {
                    return Ok(Some((4, ch(b'&'))));
                }
            } else if d == ch(b'p')
                && avail >= 5
                && at(2)? == ch(b'o')
                && at(3)? == ch(b's')
                && at(4)? == ch(b';')
            {
                return Ok(Some((5, ch(b'\''))));
            }
        } else if c == ch(b'l') || c == ch(b'g') {
            if avail >= 3 && at(1)? == ch(b't') && at(2)? == ch(b';') {
                return Ok(Some((3, if c == ch(b'l') { ch(b'<') } else { ch(b'>') })));
            }
        } else if c == ch(b'q')
            && avail >= 5
            && at(1)? == ch(b'u')
            && at(2)? == ch(b'o')
            && at(3)? == ch(b't')
            && at(4)? == ch(b';')
        {
            return Ok(Some((5, ch(b'"'))));
        }
        Ok(None)
    }

    /// Port of `StreamScanner#resolveNonCharEntity`.
    pub fn resolve_non_char_entity(&mut self, h: &mut impl Hooks) -> Res<Option<Rc<EntityDecl>>> {
        let mut avail = self.input_in_buffer();
        if avail < 6 {
            self.d.ptr -= 1;
            if !self.ensure_input(6)? {
                avail = self.input_in_buffer();
                if avail < 3 {
                    return Err(self.unexpected_eof(SUFFIX_IN_ENTITY_REF));
                }
            } else {
                avail = 6;
            }
            self.d.ptr += 1;
        }
        let p = self.d.ptr;
        let c = self.at(p);
        if c == ch(b'#') || self.std_entity_at(p, avail)?.is_some() {
            return Ok(None);
        }
        self.d.ptr += 1;
        let id = self.parse_entity_name(h, c)?;
        self.curr_name = Some(Rc::clone(&id));
        h.find_entity(self, &id, EntArg::None)
    }

    /// Port of `StreamScanner#fullyResolveEntity`.
    pub fn fully_resolve_entity(&mut self, h: &mut impl Hooks, allow_ext: bool) -> Res<u16> {
        let c = self.get_next_char_from_current(SUFFIX_IN_ENTITY_REF)?;
        if c == ch(b'#') {
            return self.resolve_char_ent(h);
        }
        let id = self.parse_entity_name(h, c)?;
        match &*id {
            "amp" => return Ok(ch(b'&')),
            "apos" => return Ok(ch(b'\'')),
            "gt" => return Ok(ch(b'>')),
            "lt" => return Ok(ch(b'<')),
            "quot" => return Ok(ch(b'"')),
            _ => {}
        }
        self.expand_entity_by_name(h, &id, allow_ext, EntArg::None)?;
        Ok(0)
    }

    /// Port of `StreamScanner#expandEntity(String, boolean, Object)`.
    pub fn expand_entity_by_name(
        &mut self,
        h: &mut impl Hooks,
        id: &Name,
        allow_ext: bool,
        arg: EntArg,
    ) -> Res<Option<Rc<EntityDecl>>> {
        self.curr_name = Some(Rc::clone(id));
        let Some(ed) = h.find_entity(self, id, arg)? else {
            if self.replace_entities {
                // `expandUnresolvedEntity`: there is no undeclared-entity resolver.
                h.handle_undeclared_entity(self, id)?;
            }
            return Ok(None);
        };
        self.expand_entity(&ed, allow_ext)?;
        Ok(Some(ed))
    }

    /// Port of `StreamScanner#expandEntity(EntityDecl, boolean)`.
    fn expand_entity(&mut self, ed: &EntityDecl, allow_ext: bool) -> Res<()> {
        let id = &ed.name;
        if self.io.is_or_is_expanded_from(self.input, id) {
            return Err(self.parse_error(format!(
                "Illegal entity expansion: entity '{id}' expands itself recursively."
            )));
        }
        if !ed.is_parsed() {
            return Err(self.parse_error(format!(
                "Illegal reference to unparsed external entity '{id}'."
            )));
        }
        let is_ext = ed.is_external();
        if is_ext && !allow_ext {
            return Err(self.parse_error(format!("Encountered a reference to external parsed entity '{id}' when expanding attribute value: not legal as per XML 1.0/1.1 #3.1.")));
        }
        let old_input = self.input;
        self.io.save_context(old_input, &self.d);
        let new_input = if let EntityKind::Int {
            repl,
            len,
            content_location,
        } = &ed.kind
        {
            self.io.add_char_array_source(
                old_input,
                Rc::clone(id),
                *repl,
                *len,
                content_location.clone(),
            )
        } else {
            let version = if self.doc_xml_version == 0 {
                super::io::XML_V_10
            } else {
                self.doc_xml_version
            };
            self.io
                .add_empty_external_source(old_input, Some(Rc::clone(id)), version)?
        };
        self.init_input_source(new_input);
        Ok(())
    }

    // --- names --------------------------------------------------------------------------

    /// Port of `StreamScanner#parseLocalName`.
    pub fn parse_local_name(&mut self, c: u16) -> Res<Name> {
        if !self.is_name_start_char(c) {
            if c == ch(b':') {
                return Err(self.unexpected_char(i32::from(c), " (missing namespace prefix?)"));
            }
            return Err(self.unexpected_char(i32::from(c), " (expected a name start character)"));
        }
        let mut ptr = self.d.ptr;
        let start = ptr - 1;
        loop {
            if ptr >= self.d.len {
                self.d.ptr = ptr;
                return self.parse_local_name2(start);
            }
            let c = self.at(ptr);
            if c < CHAR_LOWEST_LEGAL_LOCALNAME_CHAR || !self.is_name_char(c) {
                break;
            }
            ptr += 1;
        }
        self.d.ptr = ptr;
        Ok(self.name_from(start, ptr))
    }

    fn name_from(&self, start: usize, end: usize) -> Name {
        Rc::from(String::from_utf16_lossy(
            &self.io.bufs.get(self.d.buf)[start..end],
        ))
    }

    fn parse_local_name2(&mut self, start: usize) -> Res<Name> {
        let mut out: Vec<u16> = self.io.bufs.get(self.d.buf)[start..self.d.len].to_vec();
        loop {
            if self.d.ptr >= self.d.len && !self.load_more_from_current()? {
                break;
            }
            let c = self.at(self.d.ptr);
            if c < CHAR_LOWEST_LEGAL_LOCALNAME_CHAR || !self.is_name_char(c) {
                break;
            }
            self.d.ptr += 1;
            out.push(c);
        }
        Ok(Rc::from(String::from_utf16_lossy(&out)))
    }

    /// Port of `StreamScanner#parseFullName()`.
    pub fn parse_full_name(&mut self, h: &mut impl Hooks) -> Res<Name> {
        if self.d.ptr >= self.d.len {
            self.load_more_from_current()?;
        }
        // Java reads the (possibly stale) buffer even when no more input was loaded.
        let c = self.at_checked(self.d.ptr)?;
        self.d.ptr += 1;
        self.parse_full_name_from(h, c)
    }

    /// Port of `StreamScanner#parseFullName(char)` (namespace-aware: colons are errors).
    pub fn parse_full_name_from(&mut self, h: &mut impl Hooks, c: u16) -> Res<Name> {
        if !self.is_name_start_char(c) {
            if c == ch(b':') {
                let rest = self.parse_fname_for_error(h)?;
                return Err(self.ns_colon_error(&rest));
            }
            if c <= CHAR_SPACE {
                return Err(self.unexpected_char(i32::from(c), " (missing name?)"));
            }
            return Err(self.unexpected_char(i32::from(c), " (expected a name start character)"));
        }
        let mut ptr = self.d.ptr;
        let start = ptr - 1;
        loop {
            if ptr >= self.d.len {
                self.d.ptr = ptr;
                return self.parse_full_name2(h, start);
            }
            let c = self.at(ptr);
            if c == ch(b':') {
                self.d.ptr = ptr;
                let prefix = String::from_utf16_lossy(&self.io.bufs.get(self.d.buf)[start..ptr]);
                let rest = self.parse_fname_for_error(h)?;
                return Err(self.ns_colon_error(&format!("{prefix}{rest}")));
            }
            if c < CHAR_LOWEST_LEGAL_LOCALNAME_CHAR || !self.is_name_char(c) {
                break;
            }
            ptr += 1;
        }
        self.d.ptr = ptr;
        Ok(self.name_from(start, ptr))
    }

    fn parse_full_name2(&mut self, h: &mut impl Hooks, start: usize) -> Res<Name> {
        let mut out: Vec<u16> = self.io.bufs.get(self.d.buf)[start..self.d.len].to_vec();
        loop {
            if self.d.ptr >= self.d.len && !self.load_more_from_current()? {
                break;
            }
            let c = self.at(self.d.ptr);
            if c == ch(b':') {
                let rest = self.parse_fname_for_error(h)?;
                return Err(
                    self.ns_colon_error(&format!("{}:{rest}", String::from_utf16_lossy(&out)))
                );
            } else if c < CHAR_LOWEST_LEGAL_LOCALNAME_CHAR || !self.is_name_char(c) {
                break;
            }
            self.d.ptr += 1;
            out.push(c);
        }
        Ok(Rc::from(String::from_utf16_lossy(&out)))
    }

    fn ns_colon_error(&self, name: &str) -> Exc {
        self.parse_error(format!("Illegal name '{name}' (PI target, entity/notation name): can not contain a colon (XML Namespaces 1.0#6)"))
    }

    /// Port of `StreamScanner#parseFNameForError`.
    pub fn parse_fname_for_error(&mut self, h: &mut impl Hooks) -> Res<String> {
        let mut sb = Vec::new();
        loop {
            let c = if self.d.ptr < self.d.len {
                self.take()
            } else {
                let i = self.get_next(h)?;
                if i < 0 {
                    break;
                }
                i as u16
            };
            if c != ch(b':') && !self.is_name_char(c) {
                self.d.ptr -= 1;
                break;
            }
            sb.push(c);
        }
        Ok(String::from_utf16_lossy(&sb))
    }

    /// Port of `StreamScanner#parseEntityName`.
    pub fn parse_entity_name(&mut self, h: &mut impl Hooks, c: u16) -> Res<Name> {
        let id = self.parse_full_name_from(h, c)?;
        if self.d.ptr >= self.d.len && !self.load_more_from_current()? {
            return Err(self.parse_error(format!(
                "Missing semicolon after reference for entity '{id}'"
            )));
        }
        let c = self.take();
        if c != ch(b';') {
            return Err(self.unexpected_char(
                i32::from(c),
                &format!("; expected a semi-colon after the reference for entity '{id}'"),
            ));
        }
        Ok(id)
    }

    /// Port of `StreamScanner#skipFullName`.
    pub fn skip_full_name(&mut self, h: &mut impl Hooks, c: u16) -> Res<usize> {
        if !self.is_name_start_char(c) {
            self.d.ptr -= 1;
            return Ok(0);
        }
        let mut count = 1;
        loop {
            let c = self.next_char(h, SUFFIX_EOF_EXP_NAME)?;
            if c != ch(b':') && !self.is_name_char(c) {
                break;
            }
            count += 1;
        }
        Ok(count)
    }

    /// Port of `StreamScanner#parseSystemId`.
    pub fn parse_system_id(
        &mut self,
        h: &mut impl Hooks,
        quote: u16,
        convert_lfs: bool,
        err: &str,
    ) -> Res<String> {
        let mut buf = Vec::new();
        loop {
            let mut c = self.next_char(h, err)?;
            if c == quote {
                break;
            }
            if c == ch(b'\n') {
                self.mark_lf();
            } else if c == ch(b'\r') {
                if self.peek_next()? == i32::from(b'\n') {
                    self.d.ptr += 1;
                    if !convert_lfs {
                        buf.push(ch(b'\r'));
                    }
                    c = ch(b'\n');
                } else if convert_lfs {
                    c = ch(b'\n');
                }
            }
            buf.push(c);
        }
        Ok(String::from_utf16_lossy(&buf))
    }

    /// Port of `StreamScanner#parsePublicId`.
    pub fn parse_public_id(
        &mut self,
        h: &mut impl Hooks,
        quote: u16,
        normalize: bool,
        err: &str,
    ) -> Res<String> {
        let mut buf: Vec<u16> = Vec::new();
        let mut space_to_add = false;
        loop {
            let mut c = self.next_char(h, err)?;
            if c == quote {
                break;
            }
            if c == ch(b'\n') {
                self.mark_lf();
                if normalize {
                    space_to_add = true;
                    continue;
                }
            } else if c == ch(b'\r') {
                if self.peek_next()? == i32::from(b'\n') {
                    self.d.ptr += 1;
                    if normalize {
                        space_to_add = true;
                        continue;
                    }
                    buf.push(ch(b'\r'));
                    c = ch(b'\n');
                } else if normalize {
                    space_to_add = true;
                    continue;
                }
            } else if c == CHAR_SPACE {
                if normalize {
                    space_to_add = true;
                    continue;
                }
            } else if !is_pubid_char(c) {
                return Err(self.unexpected_char(i32::from(c), " in public identifier"));
            }
            if space_to_add {
                if c == CHAR_SPACE {
                    continue;
                }
                space_to_add = false;
                if !buf.is_empty() {
                    buf.push(CHAR_SPACE);
                }
            }
            buf.push(c);
        }
        Ok(String::from_utf16_lossy(&buf))
    }

    /// Port of `StreamScanner#resolveCharEnt`.
    fn resolve_char_ent(&mut self, h: &mut impl Hooks) -> Res<u16> {
        let mut value: i32 = 0;
        let mut c = self.get_next_char(h, SUFFIX_IN_ENTITY_REF)?;
        if c == ch(b'x') {
            loop {
                c = self.next_char_from_current(SUFFIX_IN_ENTITY_REF)?;
                if c == ch(b';') {
                    break;
                }
                value <<= 4;
                match c {
                    0x30..=0x39 => value += i32::from(c - 0x30),
                    0x61..=0x66 => value += 10 + i32::from(c - 0x61),
                    0x41..=0x46 => value += 10 + i32::from(c - 0x41),
                    _ => {
                        return Err(self
                            .unexpected_char(i32::from(c), "; expected a hex digit (0-9a-fA-F)."));
                    }
                }
                if value > MAX_UNICODE_CHAR {
                    return Err(self.unicode_overflow());
                }
            }
        } else {
            while c != ch(b';') {
                if (0x30..=0x39).contains(&c) {
                    value = value * 10 + i32::from(c - 0x30);
                    if value > MAX_UNICODE_CHAR {
                        return Err(self.unicode_overflow());
                    }
                } else {
                    return Err(self.unexpected_char(i32::from(c), "; expected a decimal number."));
                }
                c = self.next_char_from_current(SUFFIX_IN_ENTITY_REF)?;
            }
        }
        self.check_and_expand_char(h, value)
    }

    /// Port of `StreamScanner#checkAndExpandChar`.
    fn check_and_expand_char(&mut self, h: &mut impl Hooks, mut value: i32) -> Res<u16> {
        if value >= 0xD800 {
            if value < 0xE000 {
                return Err(self.illegal_char(value));
            }
            if value > 0xFFFF {
                if value > MAX_UNICODE_CHAR {
                    return Err(self.unicode_overflow());
                }
                value -= 0x10000;
                let first = ((value >> 10) + 0xD800) as u16;
                let second = ((value & 0x3FF) + 0xDC00) as u16;
                return Ok(h.handle_expanded_surrogate(self, first, second));
            } else if value >= 0xFFFE {
                return Err(self.illegal_char(value));
            }
        } else if value < 32 {
            if value == 0 {
                return Err(self.parse_error(
                    "Invalid character reference: null character not allowed in XML content.",
                ));
            }
            if !self.d.xml11 && value != 0x9 && value != 0xA && value != 0xD {
                return Err(self.illegal_char(value));
            }
        }
        Ok(value as u16)
    }

    fn unicode_overflow(&self) -> Exc {
        self.parse_error("Illegal character entity: value higher than max allowed (0x10ffff)")
    }

    fn illegal_char(&self, value: i32) -> Exc {
        self.parse_error(format!("Illegal character entity: expansion character (code 0x{value:x}) not a valid XML character"))
    }
}

/// Hooks for code paths that cannot reach them (no entity lookups or input switches).
pub struct NoHooks;

impl Hooks for NoHooks {
    fn find_entity(&mut self, _: &mut Scanner, _: &str, _: EntArg) -> Res<Option<Rc<EntityDecl>>> {
        Ok(None)
    }

    fn handle_undeclared_entity(&mut self, _: &mut Scanner, _: &str) -> Res<()> {
        Ok(())
    }

    fn handle_incomplete_entity_problem(&mut self, _: &mut Scanner, _: SourceId) -> Res<()> {
        Ok(())
    }

    fn handle_expanded_surrogate(&mut self, _: &mut Scanner, first: u16, _: u16) -> u16 {
        first
    }
}
