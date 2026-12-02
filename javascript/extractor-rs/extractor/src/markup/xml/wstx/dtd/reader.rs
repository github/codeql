// Derived from Woodstox 3.2.4 (wstx-asl), Copyright (c) 2004- Tatu Saloranta, licensed under the
// Apache License, Version 2.0 (see the crate's NOTICE file): com.ctc.wstx.dtd.FullDTDReader and
// com.ctc.wstx.dtd.MinimalDTDReader.

//! Port of `FullDTDReader` for a non-validating reader: declarations are parsed (and checked as
//! Woodstox checks them), content models are only skipped over.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::rc::Rc;

use super::super::error::{
    ERR_DTD_ATTR_TYPE, ERR_DTD_DEFAULT_TYPE, ERR_DTD_MAINLEVEL_KEYWORD, ERR_DTD_NOTATION_REDEFD,
    ERR_WF_PI_MISSING_TARGET, ERR_WF_PI_XML_MISSING_SPACE, ERR_WF_PI_XML_TARGET, Exc, Location,
    Res, SUFFIX_IN_DEF_ATTR_VALUE, SUFFIX_IN_DTD_EXTERNAL, SUFFIX_IN_DTD_INTERNAL,
    SUFFIX_IN_ENTITY_REF, jstring, message_format,
};
use super::super::input::{BufId, InputData, Inputs, SourceId};
use super::super::scanner::{EntArg, EntityDecl, EntityKind, Hooks, Name, Scanner, ch};
use super::super::text::TextBuffer;
use super::{
    CONTENT_ALLOW_ANY_TEXT, CONTENT_ALLOW_NONE, CONTENT_ALLOW_WS, DefaultAttrValue, DtdElement,
    DtdSubset, NameKey, TYPE_CDATA, TYPE_ENTITIES, TYPE_ENTITY, TYPE_ENUMERATED, TYPE_ID,
    TYPE_IDREF, TYPE_IDREFS, TYPE_NMTOKEN, TYPE_NMTOKENS, TYPE_NOTATION,
};

const CHAR_SPACE: u16 = 0x20;
const CHAR_FIRST_PURE_TEXT: u16 = b'>' as u16 + 1;
const EXP_ENTITY_VALUE_LEN: usize = 500;

/// Nested content-model groups beyond which Java's recursive `readContentSpec` overflowed the
/// CLI's default thread stack: 5,234 nested groups parsed, 5,281 did not (a warm JIT did worse).
pub const MAX_CONTENT_SPEC_DEPTH: usize = 5300;

/// The state of `FullDTDReader` besides its `StreamScanner` part; implements the scanner hooks.
struct DtdState {
    is_external: bool,
    param_entities: Option<HashMap<Name, Rc<EntityDecl>>>,
    predefd_pes: Option<HashMap<Name, Rc<EntityDecl>>>,
    general_entities: Option<HashMap<Name, Rc<EntityDecl>>>,
    predefd_ges: Option<HashMap<Name, Rc<EntityDecl>>>,
    /// Notation names and their locations.
    notations: Option<HashMap<Name, Location>>,
    elements: Option<HashMap<NameKey, DtdElement>>,
    /// The undeclared entities of the attribute default value being read (`mCurrAttrDefault`).
    curr_attr_default: Option<DefaultAttrValue>,
    expanding_pe: bool,
    value_buffer: Option<TextBuffer>,
    surrogate_second: u16,
    include_count: i32,
    check_forbidden_pes: bool,
}

impl DtdState {
    fn error_msg(&self) -> &'static str {
        if self.is_external {
            SUFFIX_IN_DTD_EXTERNAL
        } else {
            SUFFIX_IN_DTD_INTERNAL
        }
    }
}

impl Hooks for DtdState {
    /// Port of `FullDTDReader#findEntity(String, Object)`.
    fn find_entity(
        &mut self,
        _sc: &mut Scanner,
        id: &str,
        arg: EntArg,
    ) -> Res<Option<Rc<EntityDecl>>> {
        let (predefd, own) = match arg {
            EntArg::Pe => (&self.predefd_pes, &self.param_entities),
            EntArg::Ge => (&self.predefd_ges, &self.general_entities),
            EntArg::None => return Err(Exc::runtime("java.lang.Error", "Internal error")),
        };
        if let Some(ed) = predefd.as_ref().and_then(|m| m.get(id)) {
            return Ok(Some(Rc::clone(ed)));
        }
        Ok(own.as_ref().and_then(|m| m.get(id)).cloned())
    }

    /// Port of `FullDTDReader#handleUndeclaredEntity` (the validity violation is only a
    /// warning, and no warnings are reported).
    fn handle_undeclared_entity(&mut self, sc: &mut Scanner, id: &str) -> Res<()> {
        if let Some(def) = &mut self.curr_attr_default {
            def.add_undeclared(
                Rc::from(id),
                sc.last_char_location().checked()?,
                self.expanding_pe,
            );
        }
        Ok(())
    }

    /// Port of `FullDTDReader#handleIncompleteEntityProblem`.
    fn handle_incomplete_entity_problem(&mut self, sc: &mut Scanner, closing: SourceId) -> Res<()> {
        if sc.io.scope_id(closing) == 0 {
            let id = sc.io.entity_id(closing);
            return Err(sc.parse_error(format!(
                "Entity &{};: Incomplete PE: has to fully contain a declaration (as per xml 1.0.3, section 2.8, WFC 'PE Between Declarations')",
                id.as_deref().unwrap_or("null")
            )));
        }
        Ok(())
    }

    fn handle_expanded_surrogate(&mut self, _sc: &mut Scanner, first: u16, second: u16) -> u16 {
        self.surrogate_second = second;
        first
    }
}

/// Port of `FullDTDReader`.
pub struct DtdReader {
    sc: Scanner,
    st: DtdState,
}

impl DtdReader {
    /// Port of `FullDTDReader#readInternalSubset`: reads the internal subset from the document's
    /// input, then hands the input state back.
    pub fn read_internal_subset(
        io: Inputs,
        input: SourceId,
        data: &InputData,
        xml11: bool,
        xml_version: i32,
    ) -> (Res<DtdSubset>, Inputs, InputData) {
        let mut r = DtdReader::new(io, input, data.buf, xml11, xml_version, false, None);
        r.sc.d.copy_buffer_state_from(data);
        let result = r.parse_dtd();
        let mut out = *data;
        out.copy_buffer_state_from(&r.sc.d);
        (result, r.sc.io, out)
    }

    /// Port of `FullDTDReader#readExternalSubset` for the (always empty) external subset.
    pub fn read_external_subset(
        io: Inputs,
        input: SourceId,
        buf: BufId,
        xml11: bool,
        xml_version: i32,
        int_subset: Option<&DtdSubset>,
    ) -> (Res<DtdSubset>, Inputs) {
        let mut r = DtdReader::new(io, input, buf, xml11, xml_version, true, int_subset);
        r.sc.io.init_input_location(input, &mut r.sc.d, 0);
        let result = r.parse_dtd();
        (result, r.sc.io)
    }

    fn new(
        io: Inputs,
        input: SourceId,
        buf: BufId,
        xml11: bool,
        xml_version: i32,
        is_external: bool,
        int_subset: Option<&DtdSubset>,
    ) -> Self {
        let mut sc = Scanner::new(io, input, buf);
        sc.d.xml11 = xml11;
        sc.replace_entities = true;
        sc.doc_xml_version = xml_version;
        let non_empty =
            |m: Option<&HashMap<Name, Rc<EntityDecl>>>| m.filter(|m| !m.is_empty()).cloned();
        DtdReader {
            sc,
            st: DtdState {
                is_external,
                param_entities: None,
                predefd_pes: non_empty(int_subset.and_then(|s| s.param_entities.as_ref())),
                general_entities: None,
                predefd_ges: non_empty(int_subset.and_then(|s| s.general_entities.as_ref())),
                notations: None,
                elements: None,
                curr_attr_default: None,
                expanding_pe: false,
                value_buffer: None,
                surrogate_second: 0,
                include_count: 0,
                check_forbidden_pes: false,
            },
        }
    }

    fn err_msg(&self) -> &'static str {
        self.st.error_msg()
    }

    fn dtd_unexpected_char(&self, i: i32, extra: &str) -> Exc {
        self.sc
            .unexpected_char(i, &format!("{}{extra}", self.err_msg()))
    }

    fn wfc(&self, msg: impl Into<String>) -> Exc {
        self.sc.parse_error(msg)
    }

    fn get_next_after_ws(&mut self) -> Res<i32> {
        self.sc.get_next_after_ws(&mut self.st)
    }

    /// Port of `MinimalDTDReader#dtdNextFromCurr`.
    fn dtd_next_from_curr(&mut self) -> Res<u16> {
        let err = self.err_msg();
        self.sc.next_char_from_current(err)
    }

    /// Port of `MinimalDTDReader#dtdNextChar`.
    fn dtd_next_char(&mut self) -> Res<u16> {
        let err = self.err_msg();
        self.sc.next_char(&mut self.st, err)
    }

    fn next_char(&mut self) -> Res<u16> {
        let err = self.err_msg();
        self.sc.next_char(&mut self.st, err)
    }

    /// Port of `FullDTDReader#parseDTD`.
    fn parse_dtd(&mut self) -> Res<DtdSubset> {
        loop {
            self.st.check_forbidden_pes = false;
            let i = self.get_next_after_ws()?;
            if i < 0 {
                if self.st.is_external {
                    break;
                }
                return Err(self.sc.unexpected_eof(SUFFIX_IN_DTD_INTERNAL));
            }
            if i == i32::from(b'%') {
                self.expand_pe()?;
                continue;
            }
            self.sc.token_total = self.sc.d.processed + self.sc.d.ptr as i64;
            self.sc.token_row = self.sc.d.row;
            self.sc.token_col = self.sc.d.ptr as i64 - self.sc.d.row_start;
            if i == i32::from(b'<') {
                self.st.check_forbidden_pes =
                    !self.st.is_external && self.sc.input == self.sc.root_input;
                self.parse_directive()?;
                continue;
            }
            if i == i32::from(b']') {
                if self.st.include_count == 0 && !self.st.is_external {
                    break;
                }
                if self.st.include_count > 0 {
                    let mut c = self.dtd_next_from_curr()?;
                    if c == ch(b']') {
                        c = self.dtd_next_from_curr()?;
                        if c == ch(b'>') {
                            self.st.include_count -= 1;
                            continue;
                        }
                    }
                    return Err(self.dtd_unexpected_char(
                        i32::from(c),
                        "; expected ']]>' to close conditional include section",
                    ));
                }
            }
            if self.st.is_external {
                return Err(self.dtd_unexpected_char(i, "; expected a '<' to start a directive"));
            }
            return Err(self.dtd_unexpected_char(
                i,
                "; expected a '<' to start a directive, or \"]>\" to end internal subset",
            ));
        }
        if self.st.include_count > 0 {
            let suffix = if self.st.include_count == 1 {
                "an INCLUDE block".to_owned()
            } else {
                format!("{} INCLUDE blocks", self.st.include_count)
            };
            return Err(self.sc.unexpected_eof(&format!(
                "{}; expected closing marker for {suffix}",
                self.err_msg()
            )));
        }
        let elements = self.st.elements.take().map(|m| {
            m.into_iter()
                .map(|(k, mut e)| {
                    e.finish();
                    (k, Rc::new(e))
                })
                .collect::<HashMap<_, _>>()
        });
        let has_ns_defaults = elements
            .as_ref()
            .is_some_and(|m| m.values().any(|e| e.ns_defaults.is_some()));
        Ok(DtdSubset {
            general_entities: self.st.general_entities.take(),
            param_entities: if self.st.is_external {
                None
            } else {
                self.st.param_entities.take()
            },
            elements,
            has_ns_defaults,
        })
    }

    /// Port of `FullDTDReader#parseDirective`.
    fn parse_directive(&mut self) -> Res<()> {
        let mut c = self.dtd_next_from_curr()?;
        if c == ch(b'?') {
            return self.read_pi();
        }
        if c != ch(b'!') {
            return Err(
                self.dtd_unexpected_char(i32::from(c), "; expected '!' to start a directive")
            );
        }
        c = self.dtd_next_from_curr()?;
        if c == ch(b'-') {
            c = self.dtd_next_from_curr()?;
            if c != ch(b'-') {
                return Err(self.dtd_unexpected_char(i32::from(c), "; expected '-' for a comment"));
            }
            self.skip_comment()
        } else if c == ch(b'[') {
            self.check_inclusion()
        } else if (ch(b'A')..=ch(b'Z')).contains(&c) {
            self.handle_declaration(c)
        } else {
            Err(self.dtd_unexpected_char(i32::from(c), ERR_DTD_MAINLEVEL_KEYWORD))
        }
    }

    /// Port of `MinimalDTDReader#skipComment`.
    fn skip_comment(&mut self) -> Res<()> {
        loop {
            let mut c = self.dtd_next_from_curr()?;
            if c == ch(b'-') {
                c = self.dtd_next_from_curr()?;
                if c == ch(b'-') {
                    break;
                }
            } else if c == ch(b'\n') || c == ch(b'\r') {
                self.sc.skip_crlf(c)?;
            }
        }
        let c = self.dtd_next_from_curr()?;
        if c != ch(b'>') {
            return Err(self.wfc("String '--' not allowed in comment (missing '>'?)"));
        }
        Ok(())
    }

    /// Port of `FullDTDReader#loadMoreScoped`.
    fn load_more_scoped(&mut self, curr_scope: SourceId, entity: &str, loc: &Location) -> Res<()> {
        let check = self.sc.input == curr_scope;
        let err = self.err_msg();
        self.sc.load_more_err(&mut self.st, err)?;
        if check && self.sc.input != curr_scope {
            return Err(self.wfc(format!(
                "Unterminated entity value for entity '{entity}' (definition started at {loc})"
            )));
        }
        Ok(())
    }

    /// Port of `FullDTDReader#dtdNextIfAvailable`: 0 at the end of the input.
    fn dtd_next_if_available(&mut self) -> Res<u16> {
        let c = if self.sc.d.ptr < self.sc.d.len {
            self.sc.take()
        } else {
            let i = self.sc.peek_next()?;
            if i < 0 {
                return Ok(0);
            }
            self.sc.d.ptr += 1;
            i as u16
        };
        if c == 0 {
            return Err(self.sc.null_char());
        }
        Ok(c)
    }

    /// Port of `FullDTDReader#getNextExpanded`.
    fn get_next_expanded(&mut self) -> Res<u16> {
        loop {
            let c = self.next_char()?;
            if c != ch(b'%') {
                return Ok(c);
            }
            self.expand_pe()?;
        }
    }

    /// Port of `FullDTDReader#skipDtdWs`.
    fn skip_dtd_ws(&mut self, handle_pes: bool) -> Res<u16> {
        loop {
            let c = self.next_char()?;
            if c > CHAR_SPACE {
                if c == ch(b'%') && handle_pes {
                    self.expand_pe()?;
                    continue;
                }
                return Ok(c);
            }
            if c == ch(b'\n') || c == ch(b'\r') {
                self.sc.skip_crlf(c)?;
            } else if c != CHAR_SPACE && c != ch(b'\t') {
                return Err(self.sc.invalid_space(i32::from(c)));
            }
        }
    }

    /// Port of `FullDTDReader#skipObligatoryDtdWs`.
    fn skip_obligatory_dtd_ws(&mut self) -> Res<u16> {
        let i = self.sc.peek_next()?;
        let mut c;
        if i == -1 {
            c = self.next_char()?;
            if c > CHAR_SPACE && c != ch(b'%') {
                return Ok(c);
            }
        } else {
            c = self.sc.take();
            if c > CHAR_SPACE && c != ch(b'%') {
                return Err(
                    self.dtd_unexpected_char(i32::from(c), "; expected a separating white space")
                );
            }
        }
        loop {
            if c == ch(b'%') {
                self.expand_pe()?;
            } else if c > CHAR_SPACE {
                break;
            } else if c == ch(b'\n') || c == ch(b'\r') {
                self.sc.skip_crlf(c)?;
            } else if c != CHAR_SPACE && c != ch(b'\t') {
                return Err(self.sc.invalid_space(i32::from(c)));
            }
            c = self.next_char()?;
        }
        Ok(c)
    }

    /// Port of `FullDTDReader#expandPE`.
    fn expand_pe(&mut self) -> Res<()> {
        if self.st.check_forbidden_pes {
            return Err(self.wfc("Can not have parameter entities in the internal subset, except for defining complete declarations (XML 1.0, #2.8, WFC 'PEs In Internal Subset')"));
        }
        let c = self.dtd_next_from_curr()?;
        let id = self.read_dtd_name(c)?;
        let c = self.dtd_next_from_curr()?;
        if c != ch(b';') {
            return Err(self
                .dtd_unexpected_char(i32::from(c), "; expected ';' to end parameter entity name"));
        }
        self.st.expanding_pe = true;
        self.sc
            .expand_entity_by_name(&mut self.st, &id, true, EntArg::Pe)?;
        Ok(())
    }

    /// Port of `FullDTDReader#checkDTDKeyword`: `None` if the keyword matched.
    fn check_dtd_keyword(&mut self, exp: &str) -> Res<Option<String>> {
        let exp: Vec<u16> = exp.encode_utf16().collect();
        let mut i = 0;
        let mut c = CHAR_SPACE;
        while i < exp.len() {
            if self.sc.d.ptr < self.sc.d.len {
                c = self.sc.take();
            } else {
                c = self.dtd_next_if_available()?;
                if c == 0 {
                    return Ok(Some(jstring(&exp[..i])));
                }
            }
            if c != exp[i] {
                break;
            }
            i += 1;
        }
        if i == exp.len() {
            c = self.dtd_next_if_available()?;
            if c == 0 {
                return Ok(None);
            }
            if !self.sc.is_name_char(c) {
                self.sc.d.ptr -= 1;
                return Ok(None);
            }
        }
        let mut sb = exp[..i].to_vec();
        sb.push(c);
        loop {
            c = self.dtd_next_if_available()?;
            if c == 0 {
                break;
            }
            if !self.sc.is_name_char(c) && c != ch(b':') {
                self.sc.d.ptr -= 1;
                break;
            }
            sb.push(c);
        }
        Ok(Some(jstring(&sb)))
    }

    /// Port of `FullDTDReader#readDTDKeyword`.
    fn read_dtd_keyword(&mut self, prefix: &[u16]) -> Res<String> {
        let mut sb = prefix.to_vec();
        loop {
            let c = if self.sc.d.ptr < self.sc.d.len {
                self.sc.take()
            } else {
                let c = self.dtd_next_if_available()?;
                if c == 0 {
                    break;
                }
                c
            };
            if !self.sc.is_name_char(c) && c != ch(b':') {
                self.sc.d.ptr -= 1;
                break;
            }
            sb.push(c);
        }
        Ok(jstring(&sb))
    }

    /// Port of `FullDTDReader#checkPublicSystemKeyword`: whether the keyword is `PUBLIC`.
    fn check_public_system_keyword(&mut self, c: u16) -> Res<bool> {
        let err_id = if c == ch(b'P') {
            match self.check_dtd_keyword("UBLIC")? {
                None => return Ok(true),
                Some(k) => format!("P{k}"),
            }
        } else if c == ch(b'S') {
            match self.check_dtd_keyword("YSTEM")? {
                None => return Ok(false),
                Some(k) => format!("S{k}"),
            }
        } else {
            if !self.sc.is_name_start_char(c) {
                return Err(self
                    .dtd_unexpected_char(i32::from(c), "; expected 'PUBLIC' or 'SYSTEM' keyword"));
            }
            self.read_dtd_keyword(&[c])?
        };
        Err(self.wfc(format!(
            "Unrecognized keyword '{err_id}'; expected 'PUBLIC' or 'SYSTEM'"
        )))
    }

    /// Port of `FullDTDReader#readDTDName`.
    fn read_dtd_name(&mut self, c: u16) -> Res<Name> {
        if !self.sc.is_name_start_char(c) {
            return Err(self.dtd_unexpected_char(i32::from(c), "; expected an identifier"));
        }
        self.sc.parse_full_name_from(&mut self.st, c)
    }

    /// Port of `FullDTDReader#readDTDNmtoken`.
    fn read_dtd_nmtoken(&mut self, mut c: u16) -> Res<String> {
        let mut out = Vec::new();
        loop {
            if !self.sc.is_name_char(c) && c != ch(b':') {
                if out.is_empty() {
                    return Err(self.dtd_unexpected_char(
                        i32::from(c),
                        "; expected a NMTOKEN character to start a NMTOKEN",
                    ));
                }
                self.sc.d.ptr -= 1;
                break;
            }
            out.push(c);
            if self.sc.d.ptr < self.sc.d.len {
                c = self.sc.take();
            } else {
                c = self.dtd_next_if_available()?;
                if c == 0 {
                    break;
                }
            }
        }
        Ok(String::from_utf16_lossy(&out))
    }

    /// Port of `FullDTDReader#readDTDQName` (namespace-aware).
    fn read_dtd_qname(&mut self, first: u16) -> Res<NameKey> {
        let mut local = self.sc.parse_local_name(first)?;
        let c = self.dtd_next_if_available()?;
        let prefix = if c == 0 {
            None
        } else if c == ch(b':') {
            let prefix = local;
            let c = self.dtd_next_from_curr()?;
            local = self.sc.parse_local_name(c)?;
            Some(prefix)
        } else {
            self.sc.d.ptr -= 1;
            None
        };
        Ok(NameKey::new(prefix, local))
    }

    /// Port of `FullDTDReader#readArity`.
    fn read_arity(&mut self) -> Res<u16> {
        let c = self.next_char()?;
        if c == ch(b'?') || c == ch(b'*') || c == ch(b'+') {
            return Ok(c);
        }
        self.sc.d.ptr -= 1;
        Ok(CHAR_SPACE)
    }

    fn value_buffer(&mut self) -> TextBuffer {
        let mut tb = self
            .st
            .value_buffer
            .take()
            .unwrap_or_else(|| TextBuffer::temporary(EXP_ENTITY_VALUE_LEN));
        tb.reset_initialized(&mut self.sc.io.recycler);
        tb
    }

    /// Appends to the value buffer's current segment as Java's `outBuf[outPtr++] = c` does,
    /// starting a new segment when it is full.
    fn push_value(tb: &mut TextBuffer, out_ptr: &mut usize, c: u16) {
        if *out_ptr >= tb.current_len() {
            tb.set_current_length(*out_ptr);
            tb.finish_current_segment();
            *out_ptr = 0;
        }
        tb.cur_mut()[*out_ptr] = c;
        *out_ptr += 1;
    }

    /// Port of `FullDTDReader#parseEntityValue`: the replacement text.
    fn parse_entity_value(&mut self, id: &Name, loc: &Location, quote: u16) -> Res<Vec<u16>> {
        let curr_scope = self.sc.input;
        let mut tb = self.value_buffer();
        tb.get_current_segment(&self.sc.io.bufs, &mut self.sc.io.recycler);
        let mut out_ptr = tb.current_segment_size();
        loop {
            if self.sc.d.ptr >= self.sc.d.len {
                self.load_more_scoped(curr_scope, id, loc)?;
            }
            let mut c = self.sc.take();
            if c >= CHAR_FIRST_PURE_TEXT {
            } else if c == quote {
                if self.sc.input == curr_scope {
                    break;
                }
            } else if c == ch(b'&') {
                let d = self.sc.resolve_char_only_entity(&mut self.st, false)?;
                if d != 0 {
                    c = d;
                    if self.st.surrogate_second != 0 {
                        Self::push_value(&mut tb, &mut out_ptr, c);
                        c = self.st.surrogate_second;
                        self.st.surrogate_second = 0;
                    }
                } else {
                    let mut first = true;
                    loop {
                        Self::push_value(&mut tb, &mut out_ptr, c);
                        if self.sc.d.ptr >= self.sc.d.len {
                            self.load_more_scoped(curr_scope, id, loc)?;
                        }
                        c = self.sc.take();
                        if c == ch(b';') {
                            break;
                        }
                        if first {
                            first = false;
                            if self.sc.is_name_start_char(c) {
                                continue;
                            }
                        } else if self.sc.is_name_char(c) {
                            continue;
                        }
                        if first {
                            return Err(self.dtd_unexpected_char(
                                i32::from(c),
                                "; expected entity name after '&'",
                            ));
                        }
                        return Err(self.dtd_unexpected_char(
                            i32::from(c),
                            "; expected semi-colon after entity name",
                        ));
                    }
                }
            } else if c == ch(b'%') {
                self.expand_pe()?;
                continue;
            } else if c < CHAR_SPACE {
                if c == ch(b'\n') {
                    self.sc.mark_lf();
                } else if c == ch(b'\r') {
                    if self.sc.skip_crlf(c)? {
                        Self::push_value(&mut tb, &mut out_ptr, c);
                        c = ch(b'\n');
                    }
                } else if c != ch(b'\t') {
                    return Err(self.sc.invalid_space(i32::from(c)));
                }
            }
            Self::push_value(&mut tb, &mut out_ptr, c);
        }
        tb.set_current_length(out_ptr);
        let c = self.skip_dtd_ws(true)?;
        if c != ch(b'>') {
            return Err(self.dtd_unexpected_char(
                i32::from(c),
                "; expected closing '>' after ENTITY declaration",
            ));
        }
        let result = tb.contents(&self.sc.io.bufs);
        self.st.value_buffer = Some(tb);
        Ok(result)
    }

    /// Port of `FullDTDReader#parseAttrDefaultValue`.
    fn parse_attr_default_value(
        &mut self,
        def: &mut DefaultAttrValue,
        quote: u16,
        attr_name: &NameKey,
        loc: &Location,
        got_fixed: bool,
    ) -> Res<()> {
        if quote != ch(b'"') && quote != ch(b'\'') {
            let mut msg =
                "; expected a single or double quote to enclose the default value".to_owned();
            if !got_fixed {
                msg.push_str(", or one of keywords (#REQUIRED, #IMPLIED, #FIXED)");
            }
            let _ = write!(msg, " (for attribute '{attr_name}')");
            return Err(self.dtd_unexpected_char(i32::from(quote), &msg));
        }
        let curr_scope = self.sc.input;
        let mut tb = self.value_buffer();
        let mut out_ptr = 0;
        tb.get_current_segment(&self.sc.io.bufs, &mut self.sc.io.recycler);
        loop {
            if self.sc.d.ptr >= self.sc.d.len {
                let check = self.sc.input == curr_scope;
                let err = self.err_msg();
                self.sc.load_more_err(&mut self.st, err)?;
                if check && self.sc.input != curr_scope {
                    return Err(self.wfc(format!(
                        "Unterminated attribute default value for attribute '{attr_name}' (definition started at {loc})"
                    )));
                }
            }
            let mut c = self.sc.take();
            if c < CHAR_FIRST_PURE_TEXT {
                if c <= CHAR_SPACE {
                    if c == ch(b'\n') {
                        self.sc.mark_lf();
                    } else if c == ch(b'\r') {
                        c = self
                            .sc
                            .get_next_char(&mut self.st, SUFFIX_IN_DEF_ATTR_VALUE)?;
                        if c != ch(b'\n') {
                            self.sc.d.ptr -= 1;
                            c = ch(b'\r');
                        } else {
                            Self::push_value(&mut tb, &mut out_ptr, ch(b'\r'));
                        }
                        self.sc.mark_lf();
                    } else if c != CHAR_SPACE && c != ch(b'\t') {
                        return Err(self.sc.invalid_space(i32::from(c)));
                    }
                } else if c == quote {
                    if self.sc.input == curr_scope {
                        break;
                    }
                } else if c == ch(b'&') {
                    c = if self.sc.input_in_buffer() >= 3 {
                        self.sc.resolve_simple_entity(&mut self.st, true)?
                    } else {
                        self.sc.resolve_char_only_entity(&mut self.st, true)?
                    };
                    if c == 0 {
                        let c = self.sc.get_next_char(&mut self.st, SUFFIX_IN_ENTITY_REF)?;
                        let id = self.sc.parse_entity_name(&mut self.st, c)?;
                        self.st.curr_attr_default =
                            Some(std::mem::replace(def, DefaultAttrValue::implied()));
                        self.st.expanding_pe = false;
                        let result =
                            self.sc
                                .expand_entity_by_name(&mut self.st, &id, false, EntArg::Ge);
                        if let Some(d) = self.st.curr_attr_default.take() {
                            *def = d;
                        }
                        result?;
                        continue;
                    }
                    if self.st.surrogate_second != 0 {
                        Self::push_value(&mut tb, &mut out_ptr, c);
                        c = self.st.surrogate_second;
                        self.st.surrogate_second = 0;
                    }
                } else if c == ch(b'<') {
                    return Err(self.dtd_unexpected_char(i32::from(c), SUFFIX_IN_DEF_ATTR_VALUE));
                }
            }
            Self::push_value(&mut tb, &mut out_ptr, c);
        }
        tb.set_current_length(out_ptr);
        def.value = Some(tb.contents_as_string(&self.sc.io.bufs));
        self.st.value_buffer = Some(tb);
        Ok(())
    }

    /// Port of `FullDTDReader#readPI` (without a DTD event listener).
    fn read_pi(&mut self) -> Res<()> {
        let target = self.sc.parse_full_name(&mut self.st)?;
        if target.is_empty() {
            return Err(self.wfc(ERR_WF_PI_MISSING_TARGET));
        }
        if target.eq_ignore_ascii_case("xml") {
            return Err(self.wfc(message_format(ERR_WF_PI_XML_TARGET, &[&target])));
        }
        let mut c = self.dtd_next_from_curr()?;
        if c > CHAR_SPACE {
            if c != ch(b'?') || self.dtd_next_from_curr()? != ch(b'>') {
                return Err(self
                    .sc
                    .unexpected_char(i32::from(c), ERR_WF_PI_XML_MISSING_SPACE));
            }
            return Ok(());
        }
        loop {
            c = self.dtd_next_from_curr()?;
            if c == ch(b'?') {
                loop {
                    c = self.dtd_next_from_curr()?;
                    if c != ch(b'?') {
                        break;
                    }
                }
                if c == ch(b'>') {
                    break;
                }
            }
            if c < CHAR_SPACE {
                if c == ch(b'\n') || c == ch(b'\r') {
                    self.sc.skip_crlf(c)?;
                } else if c != ch(b'\t') {
                    return Err(self.sc.invalid_space(i32::from(c)));
                }
            }
        }
        Ok(())
    }

    /// Port of `FullDTDReader#checkInclusion`.
    fn check_inclusion(&mut self) -> Res<()> {
        if !self.st.is_external && self.sc.input == self.sc.root_input {
            return Err(self.wfc("Internal DTD subset can not use (INCLUDE/IGNORE) directives (except via external entities)"));
        }
        let mut c = self.skip_dtd_ws(true)?;
        let keyword = if c != ch(b'I') {
            self.read_dtd_keyword(&[c])?
        } else {
            c = self.dtd_next_from_curr()?;
            if c == ch(b'G') {
                match self.check_dtd_keyword("NORE")? {
                    None => return self.handle_ignored(),
                    Some(k) => format!("IG{k}"),
                }
            } else if c == ch(b'N') {
                match self.check_dtd_keyword("CLUDE")? {
                    None => return self.handle_included(),
                    Some(k) => format!("IN{k}"),
                }
            } else {
                self.sc.d.ptr -= 1;
                self.read_dtd_keyword(&[ch(b'I')])?
            }
        };
        Err(self.wfc(format!(
            "Unrecognized directive '{keyword}'; expected either 'IGNORE' or 'INCLUDE'"
        )))
    }

    fn handle_included(&mut self) -> Res<()> {
        let c = self.skip_dtd_ws(false)?;
        if c != ch(b'[') {
            return Err(self.dtd_unexpected_char(
                i32::from(c),
                "; expected '[' to follow 'INCLUDE' directive",
            ));
        }
        self.st.include_count += 1;
        Ok(())
    }

    fn handle_ignored(&mut self) -> Res<()> {
        let c = self.skip_dtd_ws(false)?;
        let mut count = 1;
        if c != ch(b'[') {
            return Err(self
                .dtd_unexpected_char(i32::from(c), "; expected '[' to follow 'IGNORE' directive"));
        }
        let err = self.err_msg();
        loop {
            let c = self.sc.next_char(&mut self.st, err)?;
            if c < CHAR_SPACE {
                if c == ch(b'\n') || c == ch(b'\r') {
                    self.sc.skip_crlf(c)?;
                } else if c != ch(b'\t') {
                    return Err(self.sc.invalid_space(i32::from(c)));
                }
            } else if c == ch(b']') {
                if self.sc.get_next_char(&mut self.st, err)? == ch(b']')
                    && self.sc.get_next_char(&mut self.st, err)? == ch(b'>')
                {
                    count -= 1;
                    if count < 1 {
                        return Ok(());
                    }
                } else {
                    self.sc.d.ptr -= 1;
                }
            } else if c == ch(b'<') {
                if self.sc.get_next_char(&mut self.st, err)? == ch(b'!')
                    && self.sc.get_next_char(&mut self.st, err)? == ch(b'[')
                {
                    count += 1;
                } else {
                    self.sc.d.ptr -= 1;
                }
            }
        }
    }

    /// Port of `FullDTDReader#handleDeclaration`.
    fn handle_declaration(&mut self, c: u16) -> Res<()> {
        self.sc.curr_depth = 1;
        let result = self.handle_declaration_inner(c);
        self.sc.curr_depth = 0;
        result
    }

    fn handle_declaration_inner(&mut self, mut c: u16) -> Res<()> {
        let keyw = if c == ch(b'A') {
            match self.check_dtd_keyword("TTLIST")? {
                None => return self.handle_attlist_decl(),
                Some(k) => format!("A{k}"),
            }
        } else if c == ch(b'E') {
            c = self.dtd_next_from_curr()?;
            if c == ch(b'N') {
                match self.check_dtd_keyword("TITY")? {
                    None => return self.handle_entity_decl(),
                    Some(k) => format!("EN{k}"),
                }
            } else if c == ch(b'L') {
                match self.check_dtd_keyword("EMENT")? {
                    None => return self.handle_element_decl(),
                    Some(k) => format!("EL{k}"),
                }
            } else {
                self.read_dtd_keyword(&[ch(b'E')])?
            }
        } else if c == ch(b'N') {
            match self.check_dtd_keyword("OTATION")? {
                None => return self.handle_notation_decl(),
                Some(k) => format!("N{k}"),
            }
        } else if c == ch(b'T') {
            match self.check_dtd_keyword("ARGETNS")? {
                None => return self.handle_target_ns_decl(),
                Some(k) => format!("T{k}"),
            }
        } else {
            self.read_dtd_keyword(&[c])?
        };
        Err(self.wfc(format!(
            "Unrecognized DTD directive '<!{keyw} >'; expected ATTLIST, ELEMENT, ENTITY or NOTATION (or, for DTD++, TARGETNS)"
        )))
    }

    /// Port of `FullDTDReader#handleAttlistDecl`.
    fn handle_attlist_decl(&mut self) -> Res<()> {
        let c = self.skip_obligatory_dtd_ws()?;
        let elem_name = self.read_dtd_qname(c)?;
        let loc = self.sc.start_location().checked()?;
        self.st
            .elements
            .get_or_insert_with(HashMap::new)
            .entry(elem_name.clone())
            .or_insert_with(DtdElement::placeholder);
        loop {
            let mut c = self.get_next_expanded()?;
            if c <= CHAR_SPACE {
                self.sc.d.ptr -= 1;
                c = self.skip_dtd_ws(true)?;
            }
            if c == ch(b'>') {
                break;
            }
            self.handle_attr_decl(&elem_name, c, &loc)?;
        }
        Ok(())
    }

    /// Port of `FullDTDReader#handleElementDecl` (content models are not constructed).
    fn handle_element_decl(&mut self) -> Res<()> {
        let mut c = self.skip_obligatory_dtd_ws()?;
        let elem_name = self.read_dtd_qname(c)?;
        // Java keeps the declaration's location, which only an error would report; building it
        // can still fail.
        self.sc.start_location().checked()?;
        c = self.skip_obligatory_dtd_ws()?;
        let mut vld_content = CONTENT_ALLOW_ANY_TEXT;
        if c == ch(b'(') {
            c = self.skip_dtd_ws(true)?;
            if c == ch(b'#') {
                self.read_mixed_spec()?;
                vld_content = CONTENT_ALLOW_ANY_TEXT;
            } else {
                self.sc.d.ptr -= 1;
                self.read_content_spec(&elem_name)?;
                vld_content = CONTENT_ALLOW_WS;
            }
        } else if self.sc.is_name_start_char(c) {
            let keyw = if c == ch(b'A') {
                self.check_dtd_keyword("NY")?.map(|k| format!("A{k}"))
            } else if c == ch(b'E') {
                match self.check_dtd_keyword("MPTY")? {
                    None => {
                        vld_content = CONTENT_ALLOW_NONE;
                        None
                    }
                    Some(k) => Some(format!("E{k}")),
                }
            } else {
                self.sc.d.ptr -= 1;
                Some(self.read_dtd_keyword(&[c])?)
            };
            if let Some(keyw) = keyw {
                return Err(self.wfc(format!(
                    "Unrecognized DTD content spec keyword '{keyw}' (for element <{elem_name}>); expected ANY or EMPTY"
                )));
            }
        } else {
            return Err(self.dtd_unexpected_char(
                i32::from(c),
                &format!(": excepted '(' to start content specification for element <{elem_name}>"),
            ));
        }
        c = self.skip_dtd_ws(true)?;
        if c != ch(b'>') {
            return Err(self.dtd_unexpected_char(
                i32::from(c),
                &format!("; expected '>' to finish the element declaration for <{elem_name}>"),
            ));
        }
        let m = self.st.elements.get_or_insert_with(HashMap::new);
        match m.remove(&elem_name) {
            Some(old) if old.is_defined() => {
                m.insert(elem_name, old);
            }
            Some(old) => {
                m.insert(elem_name, old.define(vld_content));
            }
            None => {
                m.insert(elem_name, DtdElement::defined(vld_content));
            }
        }
        Ok(())
    }

    /// Port of `FullDTDReader#readMixedSpec` with `construct` false.
    fn read_mixed_spec(&mut self) -> Res<()> {
        if let Some(keyw) = self.check_dtd_keyword("PCDATA")? {
            return Err(self.wfc(format!(
                "Unrecognized directive #{keyw}'; expected #PCDATA (or element name)"
            )));
        }
        let mut count = 0;
        loop {
            let mut c = self.skip_dtd_ws(true)?;
            if c == ch(b')') {
                break;
            }
            if c == ch(b'|') {
                c = self.skip_dtd_ws(true)?;
            } else if c == ch(b',') {
                return Err(self.dtd_unexpected_char(
                    i32::from(c),
                    " (sequences not allowed within mixed content)",
                ));
            } else if c == ch(b'(') {
                return Err(self.dtd_unexpected_char(
                    i32::from(c),
                    " (sub-content specs not allowed within mixed content)",
                ));
            } else {
                return Err(self.dtd_unexpected_char(
                    i32::from(c),
                    "; expected either '|' to separate elements, or ')' to close the list",
                ));
            }
            self.read_dtd_qname(c)?;
            count += 1;
        }
        let c = self.next_char()?;
        if c != ch(b'*') {
            if count > 0 {
                return Err(
                    self.wfc("Missing trailing '*' after a non-empty mixed content specification")
                );
            }
            self.sc.d.ptr -= 1;
        }
        Ok(())
    }

    /// Port of `FullDTDReader#readContentSpec` with `construct` false. Java recurses for each
    /// parenthesised group; this keeps the groups on a stack instead and fails like Java's
    /// `StackOverflowError` beyond [`MAX_CONTENT_SPEC_DEPTH`] (deviation D5).
    fn read_content_spec(&mut self, elem_name: &NameKey) -> Res<()> {
        struct Group {
            count: usize,
            is_choice: bool,
            choice_set: bool,
        }
        let new_group = || Group {
            count: 0,
            is_choice: false,
            choice_set: false,
        };
        let mut groups = vec![new_group()];
        loop {
            let mut c = self.skip_dtd_ws(true)?;
            let Some(group) = groups.last_mut() else {
                return Ok(());
            };
            if c == ch(b')') {
                if group.count == 0 {
                    return Err(self.wfc(format!(
                        "Empty content specification for '{elem_name}' (need at least one entry)"
                    )));
                }
                // The group's arity, then the group counts as one entry of its parent.
                self.read_arity()?;
                groups.pop();
                match groups.last_mut() {
                    None => return Ok(()),
                    Some(parent) => parent.count += 1,
                }
                continue;
            }
            if c == ch(b'|') || c == ch(b',') {
                let new_choice = c == ch(b'|');
                if !group.choice_set {
                    group.is_choice = new_choice;
                    group.choice_set = true;
                } else if group.is_choice != new_choice {
                    return Err(self.wfc("Can not mix content spec separators ('|' and ','); need to use parenthesis groups"));
                }
                c = self.skip_dtd_ws(true)?;
            } else if group.count > 0 {
                return Err(
                    self.dtd_unexpected_char(i32::from(c), " (missing separator '|' or ','?)")
                );
            }
            if c == ch(b'(') {
                if groups.len() >= MAX_CONTENT_SPEC_DEPTH {
                    return Err(Exc::stack_overflow());
                }
                groups.push(new_group());
                continue;
            }
            if c == ch(b'|') || c == ch(b',') {
                return Err(self.dtd_unexpected_char(i32::from(c), " (missing element name?)"));
            }
            self.read_dtd_qname(c)?;
            self.read_arity()?;
            if let Some(group) = groups.last_mut() {
                group.count += 1;
            }
        }
    }

    /// Port of `FullDTDReader#handleEntityDecl`.
    fn handle_entity_decl(&mut self) -> Res<()> {
        let mut c = self.dtd_next_from_curr()?;
        let mut got_separator = false;
        let mut is_param = false;
        loop {
            if c == ch(b'%') {
                let d = self.dtd_next_if_available()?;
                if d == 0 || d <= CHAR_SPACE {
                    is_param = true;
                    // Java tests `c == '\r'` (always false) here, so only LF is handled.
                    if d == ch(b'\n') {
                        self.sc.skip_crlf(d)?;
                    }
                    break;
                }
                if !self.sc.is_name_start_char(d) {
                    return Err(self.dtd_unexpected_char(
                        i32::from(d),
                        "; expected a space (for PE declaration) or PE reference name",
                    ));
                }
                self.sc.d.ptr -= 1;
                got_separator = true;
                self.expand_pe()?;
                c = self.dtd_next_char()?;
            } else if c > CHAR_SPACE {
                break;
            } else {
                got_separator = true;
                c = self.dtd_next_from_curr()?;
            }
        }
        if !got_separator {
            return Err(self.dtd_unexpected_char(
                i32::from(c),
                "; expected a space separating ENTITY keyword and entity name",
            ));
        }
        if is_param {
            c = self.skip_dtd_ws(true)?;
        }
        let id = self.read_dtd_name(c)?;
        // Java keeps the declaration's location, which only an error would report; building it
        // can still fail.
        self.sc.start_location().checked()?;
        c = self.skip_obligatory_dtd_ws()?;
        let kind = if c == ch(b'\'') || c == ch(b'"') {
            self.dtd_next_from_curr()?;
            let content_loc = self.sc.last_char_location().checked()?;
            self.sc.d.ptr -= 1;
            let contents = self.parse_entity_value(&id, &content_loc, c)?;
            let len = contents.len();
            let repl = self.sc.io.bufs.add(contents);
            EntityKind::Int {
                repl,
                len,
                content_location: content_loc,
            }
        } else {
            if !self.sc.is_name_start_char(c) {
                return Err(self.dtd_unexpected_char(
                    i32::from(c),
                    "; expected either quoted value, or keyword 'PUBLIC' or 'SYSTEM'",
                ));
            }
            self.handle_external_entity_decl(is_param, c)?
        };
        let ent = Rc::new(EntityDecl {
            name: Rc::clone(&id),
            declared_externally: self.st.is_external,
            kind,
        });
        let m = if is_param {
            self.st.param_entities.get_or_insert_with(HashMap::new)
        } else {
            self.st.general_entities.get_or_insert_with(HashMap::new)
        };
        // A redefinition is ignored (with a warning nobody listens to).
        m.entry(id).or_insert(ent);
        Ok(())
    }

    /// Port of `FullDTDReader#handleNotationDecl`.
    fn handle_notation_decl(&mut self) -> Res<()> {
        let mut c = self.skip_obligatory_dtd_ws()?;
        let id = self.read_dtd_name(c)?;
        c = self.skip_obligatory_dtd_ws()?;
        let is_public = self.check_public_system_keyword(c)?;
        c = self.skip_obligatory_dtd_ws()?;
        let err = self.err_msg();
        if is_public {
            if c != ch(b'"') && c != ch(b'\'') {
                return Err(self.dtd_unexpected_char(
                    i32::from(c),
                    "; expected a quote to start the public identifier",
                ));
            }
            self.sc.parse_public_id(&mut self.st, c, err)?;
            c = self.skip_dtd_ws(true)?;
        }
        if c == ch(b'"') || c == ch(b'\'') {
            self.sc.parse_system_id(&mut self.st, c, err)?;
            c = self.skip_dtd_ws(true)?;
        } else if !is_public {
            return Err(self.dtd_unexpected_char(
                i32::from(c),
                "; expected a quote to start the system identifier",
            ));
        }
        if c != ch(b'>') {
            return Err(self.dtd_unexpected_char(
                i32::from(c),
                "; expected closing '>' after NOTATION declaration",
            ));
        }
        let evt_loc = self.sc.start_location().checked()?;
        let m = self.st.notations.get_or_insert_with(HashMap::new);
        if let Some(old) = m.get(&id) {
            return Err(Exc::parsing(
                message_format(ERR_DTD_NOTATION_REDEFD, &[&id, &old.to_string()]),
                evt_loc,
            ));
        }
        m.insert(id, evt_loc);
        Ok(())
    }

    /// Port of `FullDTDReader#handleTargetNsDecl` (the DTD++ namespace is not used further).
    fn handle_target_ns_decl(&mut self) -> Res<()> {
        let mut c = self.skip_obligatory_dtd_ws()?;
        if self.sc.is_name_start_char(c) {
            self.sc.parse_local_name(c)?;
            c = self.skip_obligatory_dtd_ws()?;
        }
        if c != ch(b'"') && c != ch(b'\'') {
            if c == ch(b'>') {
                return Err(self.wfc("Missing namespace URI for TARGETNS directive"));
            }
            return Err(self.dtd_unexpected_char(
                i32::from(c),
                "; expected a single or double quote to enclose the namespace URI",
            ));
        }
        self.sc
            .parse_system_id(&mut self.st, c, "in namespace URI")?;
        c = self.skip_dtd_ws(true)?;
        if c != ch(b'>') {
            return Err(
                self.dtd_unexpected_char(i32::from(c), "; expected '>' to end TARGETNS directive")
            );
        }
        Ok(())
    }

    /// Port of `FullDTDReader#handleAttrDecl`.
    fn handle_attr_decl(&mut self, elem: &NameKey, c: u16, loc: &Location) -> Res<()> {
        let attr_name = self.read_dtd_qname(c)?;
        let mut c = self.skip_obligatory_dtd_ws()?;
        let value_type;
        if c == ch(b'(') {
            self.parse_enumerated(false)?;
            value_type = TYPE_ENUMERATED;
        } else {
            let type_str = self.read_dtd_name(c)?;
            match &*type_str {
                "CDATA" => value_type = TYPE_CDATA,
                "ID" => value_type = TYPE_ID,
                "IDREF" => value_type = TYPE_IDREF,
                "IDREFS" => value_type = TYPE_IDREFS,
                "ENTITY" => value_type = TYPE_ENTITY,
                "ENTITIES" => value_type = TYPE_ENTITIES,
                "NOTATION" => {
                    value_type = TYPE_NOTATION;
                    c = self.skip_obligatory_dtd_ws()?;
                    if c != ch(b'(') {
                        return Err(self.dtd_unexpected_char(
                            i32::from(c),
                            "Excepted '(' to start the list of NOTATION ids",
                        ));
                    }
                    self.parse_enumerated(true)?;
                }
                "NMTOKEN" => value_type = TYPE_NMTOKEN,
                "NMTOKENS" => value_type = TYPE_NMTOKENS,
                _ => {
                    return Err(self.wfc(format!(
                        "Attribute '{attr_name}' (of element <{elem}>): Unrecognized attribute type '{type_str}'{ERR_DTD_ATTR_TYPE}"
                    )));
                }
            }
        }
        c = self.skip_obligatory_dtd_ws()?;
        let mut def = if c == ch(b'#') {
            let c = self.get_next_expanded()?;
            let def_type = self.read_dtd_name(c)?;
            match &*def_type {
                "REQUIRED" => DefaultAttrValue::required(),
                "IMPLIED" => DefaultAttrValue::implied(),
                "FIXED" => {
                    let mut def = DefaultAttrValue::fixed();
                    let c = self.skip_obligatory_dtd_ws()?;
                    self.parse_attr_default_value(&mut def, c, &attr_name, loc, true)?;
                    def
                }
                _ => {
                    return Err(self.wfc(format!(
                        "Attribute '{attr_name}' (of element <{elem}>): Unrecognized attribute default value directive #{def_type}{ERR_DTD_DEFAULT_TYPE}"
                    )));
                }
            }
        } else {
            let mut def = DefaultAttrValue::optional();
            self.parse_attr_default_value(&mut def, c, &attr_name, loc, false)?;
            def
        };
        // `checkXmlIdAttr`/`checkXmlSpaceAttr` only report validity warnings.
        let element = self
            .st
            .elements
            .get_or_insert_with(HashMap::new)
            .get_mut(elem)
            .ok_or_else(|| Exc::internal("missing element"))?;
        let attr = if attr_name.is_ns_declaration() {
            if !def.has_default_value() {
                return Ok(());
            }
            element.add_ns_default(
                &attr_name,
                value_type,
                std::mem::replace(&mut def, DefaultAttrValue::implied()),
            )
        } else {
            element.add_attribute(attr_name, value_type, def)
        };
        if let Some(attr) = attr
            && attr.def.borrow().has_default_value()
        {
            attr.normalize_default();
        }
        Ok(())
    }

    /// Port of `FullDTDReader#parseEnumerated` (the values themselves are not needed).
    fn parse_enumerated(&mut self, is_notation: bool) -> Res<()> {
        let mut c = self.skip_dtd_ws(true)?;
        if c == ch(b')') {
            return Err(
                self.dtd_unexpected_char(i32::from(c), " (empty list; missing identifier(s))?")
            );
        }
        self.read_enum_or_notation_entry(c, is_notation)?;
        loop {
            c = self.skip_dtd_ws(true)?;
            if c == ch(b')') {
                break;
            }
            if c != ch(b'|') {
                return Err(self.dtd_unexpected_char(i32::from(c), "; missing '|' separator?"));
            }
            c = self.skip_dtd_ws(true)?;
            self.read_enum_or_notation_entry(c, is_notation)?;
        }
        Ok(())
    }

    fn read_enum_or_notation_entry(&mut self, c: u16, is_notation: bool) -> Res<()> {
        if is_notation {
            self.read_dtd_name(c)?;
        } else {
            self.read_dtd_nmtoken(c)?;
        }
        Ok(())
    }

    /// Port of `FullDTDReader#handleExternalEntityDecl`.
    fn handle_external_entity_decl(&mut self, is_param: bool, c: u16) -> Res<EntityKind> {
        let is_public = self.check_public_system_keyword(c)?;
        let err = self.err_msg();
        let mut c;
        if is_public {
            c = self.skip_obligatory_dtd_ws()?;
            if c != ch(b'"') && c != ch(b'\'') {
                return Err(self.dtd_unexpected_char(
                    i32::from(c),
                    "; expected a quote to start the public identifier",
                ));
            }
            self.sc.parse_public_id(&mut self.st, c, err)?;
            c = self.get_next_expanded()?;
            if c <= CHAR_SPACE {
                c = self.skip_dtd_ws(true)?;
            } else if c != ch(b'>') {
                self.sc.d.ptr -= 1;
                c = self.skip_obligatory_dtd_ws()?;
            }
            if c == ch(b'>') {
                return Err(self.wfc("Unexpected end of ENTITY declaration (expected a system id after public id): trying to use an SGML DTD instead of XML one?"));
            }
        } else {
            c = self.skip_obligatory_dtd_ws()?;
        }
        if c != ch(b'"') && c != ch(b'\'') {
            return Err(self.dtd_unexpected_char(
                i32::from(c),
                "; expected a quote to start the system identifier",
            ));
        }
        self.sc.parse_system_id(&mut self.st, c, err)?;
        let mut unparsed = false;
        if is_param {
            c = self.skip_dtd_ws(true)?;
        } else {
            let i = self.sc.peek_next()?;
            if i == i32::from(b'>') {
                c = ch(b'>');
                self.sc.d.ptr += 1;
            } else if i < 0 {
                c = self.skip_dtd_ws(true)?;
            } else if i == i32::from(b'%') {
                c = self.get_next_expanded()?;
            } else {
                self.sc.d.ptr += 1;
                c = i as u16;
                if c > CHAR_SPACE {
                    return Err(self.dtd_unexpected_char(
                        i32::from(c),
                        "; expected a separating space or closing '>'",
                    ));
                }
                c = self.skip_dtd_ws(true)?;
            }
            if c != ch(b'>') {
                if !self.sc.is_name_start_char(c) {
                    return Err(self.dtd_unexpected_char(
                        i32::from(c),
                        "; expected either NDATA keyword, or closing '>'",
                    ));
                }
                if let Some(keyw) = self.check_dtd_keyword("DATA")? {
                    return Err(self.wfc(format!(
                        "Unrecognized keyword '{keyw}'; expected NOTATION (or closing '>')"
                    )));
                }
                c = self.skip_obligatory_dtd_ws()?;
                self.read_dtd_name(c)?;
                c = self.skip_dtd_ws(true)?;
                unparsed = true;
            }
        }
        if c != ch(b'>') {
            return Err(self.dtd_unexpected_char(i32::from(c), "; expected closing '>'"));
        }
        Ok(if unparsed {
            EntityKind::UnparsedExt
        } else {
            EntityKind::ParsedExt
        })
    }
}
