// Derived from Woodstox 3.2.4 (wstx-asl), Copyright (c) 2004- Tatu Saloranta, licensed under the
// Apache License, Version 2.0 (see the crate's NOTICE file): com.ctc.wstx.sr.BasicStreamReader,
// com.ctc.wstx.sr.ValidatingStreamReader and com.ctc.wstx.stax.WstxInputFactory#createSR.

//! Port of Woodstox's stream reader.
//!
//! It is configured as `StAXXmlPopulator#newXMLStreamReader` configures it: namespace-aware, non-coalescing, lazy, CDATA reported as such, prolog white
//! space not reported, entity references not replaced, DTDs supported but not validated, no
//! line-feed or attribute-value normalisation, external entities resolved to empty input.

use std::collections::HashMap;
use std::rc::Rc;

use super::dtd::reader::DtdReader;
use super::dtd::{
    CONTENT_ALLOW_ANY_TEXT, CONTENT_ALLOW_NONE, CONTENT_ALLOW_VALIDATABLE_TEXT, CONTENT_ALLOW_WS,
    DtdSubset, DtdValidator,
};
use super::elem_stack::{Builder, ElemStack};
use super::error::{
    ERR_BRACKET_IN_TEXT, ERR_CDATA_IN_EPILOG, ERR_DTD_DUP, ERR_DTD_IN_EPILOG,
    ERR_HYPHENS_IN_COMMENT, ERR_NS_EMPTY, ERR_WF_ENTITY_EXT_DECLARED, ERR_WF_PI_MISSING_TARGET,
    ERR_WF_PI_XML_MISSING_SPACE, ERR_WF_PI_XML_TARGET, Exc, Location, Res, SUFFIX_EOF_EXP_NAME,
    SUFFIX_IN_ATTR_VALUE, SUFFIX_IN_CDATA, SUFFIX_IN_CLOSE_ELEMENT, SUFFIX_IN_COMMENT,
    SUFFIX_IN_DOC, SUFFIX_IN_DTD, SUFFIX_IN_DTD_INTERNAL, SUFFIX_IN_ELEMENT, SUFFIX_IN_EPILOG,
    SUFFIX_IN_PROC_INSTR, SUFFIX_IN_PROLOG, StreamClass, message_format, token_type_desc,
};
use super::events::{
    CDATA, CHARACTERS, COMMENT, DTD, END_DOCUMENT, END_ELEMENT, ENTITY_REFERENCE,
    PROCESSING_INSTRUCTION, SPACE, START_DOCUMENT, START_ELEMENT,
};
use super::input::{InputData, Inputs, SourceId};
use super::io::{ByteStream, Recycler, StreamBootstrapper, XML_V_10, XML_V_UNKNOWN};
use super::scanner::{EntArg, EntityDecl, Hooks, Name, Scanner, ch};
use super::text::TextBuffer;

const STATE_PROLOG: i32 = 0;
const STATE_TREE: i32 = 1;
const STATE_EPILOG: i32 = 2;
const STATE_CLOSED: i32 = 4;

const TOKEN_STARTED: i32 = 1;
const TOKEN_PARTIAL_SINGLE: i32 = 2;
const TOKEN_FULL_SINGLE: i32 = 3;
const TOKEN_FULL_COALESCED: i32 = 4;

/// `mStTextThreshold` when not coalescing.
const TEXT_THRESHOLD: i32 = TOKEN_PARTIAL_SINGLE;
/// `ReaderConfig#setShortestReportedTextSegment(16)` from `configureForSpeed`.
const SHORTEST_TEXT_SEGMENT: usize = 16;

const DOC_STANDALONE_UNKNOWN: i32 = 0;
const DOC_STANDALONE_YES: i32 = 1;
const DOC_STANDALONE_NO: i32 = 2;

const CHAR_SPACE: u16 = 0x20;
const CHAR_FIRST_PURE_TEXT: u16 = b'>' as u16 + 1;

const MASK_GET_TEXT: i32 = (1 << CHARACTERS)
    | (1 << CDATA)
    | (1 << SPACE)
    | (1 << COMMENT)
    | (1 << DTD)
    | (1 << ENTITY_REFERENCE);

/// The document reader's part of the scanner hooks.
struct DocState {
    elem: ElemStack,
    general_entities: Option<HashMap<Name, Rc<EntityDecl>>>,
    doc_standalone: i32,
}

impl Hooks for DocState {
    /// Port of `BasicStreamReader#findEntity`.
    fn find_entity(
        &mut self,
        sc: &mut Scanner,
        id: &str,
        _arg: EntArg,
    ) -> Res<Option<Rc<EntityDecl>>> {
        let ed = self
            .general_entities
            .as_ref()
            .and_then(|m| m.get(id))
            .cloned();
        if self.doc_standalone == DOC_STANDALONE_YES
            && let Some(ed) = &ed
            && ed.declared_externally
        {
            return Err(sc.parse_error(message_format(ERR_WF_ENTITY_EXT_DECLARED, &[&ed.name])));
        }
        Ok(ed)
    }

    /// Port of `BasicStreamReader#handleUndeclaredEntity`.
    fn handle_undeclared_entity(&mut self, sc: &mut Scanner, id: &str) -> Res<()> {
        let pattern = if self.doc_standalone == DOC_STANDALONE_YES {
            "Undeclared general entity \"{0}\" (document in stand-alone mode; perhaps declared externally?)"
        } else {
            "Undeclared general entity \"{0}\""
        };
        Err(sc.parse_error(message_format(pattern, &[id])))
    }

    /// Port of `BasicStreamReader#handleIncompleteEntityProblem`.
    fn handle_incomplete_entity_problem(&mut self, sc: &mut Scanner, closing: SourceId) -> Res<()> {
        let top = if self.elem.is_empty() {
            "[ROOT]".to_owned()
        } else {
            self.elem.top_element_desc()?
        };
        let id = sc.io.entity_id(closing);
        Err(sc.parse_error(format!(
            "Unexpected end of entity expansion for entity &{}; was expecting a close tag for element <{top}>",
            id.as_deref().unwrap_or("null")
        )))
    }

    /// Port of `BasicStreamReader#handleExpandedSurrogate`.
    fn handle_expanded_surrogate(&mut self, sc: &mut Scanner, first: u16, second: u16) -> u16 {
        sc.d.ptr -= 1;
        let p = sc.d.ptr;
        sc.set_at(p, second);
        first
    }
}

/// Port of `ValidatingStreamReader` (with `BasicStreamReader`).
pub struct StreamReader {
    sc: Scanner,
    st: DocState,
    text: TextBuffer,
    root_prefix: Option<Name>,
    root_lname: Option<Name>,
    dtd_public_id: Option<String>,
    dtd_system_id: Option<String>,
    st_doctype_found: bool,
    token_state: i32,
    st_empty_elem: bool,
    parse_state: i32,
    curr_token: i32,
    secondary_token: i32,
    validate_text: bool,
    pending_exception: Option<Exc>,
    vld_content: i32,
    doc_input_encoding: Option<String>,
}

impl StreamReader {
    /// Port of `WstxInputFactory#createXMLStreamReader(InputStream)` as
    /// `StAXXmlPopulator#newXMLStreamReader` configures the factory. The recycler carries
    /// Woodstox's thread-local buffer recycler from file to file.
    pub fn new(bytes: Rc<[u8]>, mut recycler: Recycler) -> Result<StreamReader, (Exc, Recycler)> {
        let mut bs = StreamBootstrapper::new(ByteStream::new(bytes));
        let reader = match bs.bootstrap_input(&mut recycler, true, XML_V_UNKNOWN) {
            Ok(r) => r,
            Err(e) => return Err((e.wrap_io(), recycler)),
        };
        let xml11 = bs.declared_xml11();
        let mut io = Inputs::new(recycler);
        let input = io.add_reader_source(None, None, reader, &bs);
        let Some(buf) = io.buffer_of(input) else {
            return Err((Exc::internal("no input buffer"), io.recycler));
        };
        let mut sc = Scanner::new(io, input, buf);
        sc.d.xml11 = xml11;
        sc.doc_xml_version = bs.declared_version;
        let doc_standalone = match bs.standalone.as_deref() {
            None => DOC_STANDALONE_UNKNOWN,
            Some("yes") => DOC_STANDALONE_YES,
            Some(_) => DOC_STANDALONE_NO,
        };
        sc.io.init_input_location(input, &mut sc.d, 0);
        Ok(StreamReader {
            sc,
            st: DocState {
                elem: ElemStack::new(),
                general_entities: None,
                doc_standalone,
            },
            text: TextBuffer::recyclable(),
            root_prefix: None,
            root_lname: None,
            dtd_public_id: None,
            dtd_system_id: None,
            st_doctype_found: false,
            token_state: TOKEN_FULL_COALESCED,
            st_empty_elem: false,
            parse_state: STATE_PROLOG,
            curr_token: START_DOCUMENT,
            secondary_token: START_DOCUMENT,
            validate_text: false,
            pending_exception: None,
            vld_content: CONTENT_ALLOW_ANY_TEXT,
            doc_input_encoding: bs.input_encoding.clone(),
        })
    }

    /// Hands the buffer recycler on to the next file.
    pub fn into_recycler(self) -> Recycler {
        self.sc.io.recycler
    }

    // --- accessors the populator uses ---------------------------------------------------

    /// Port of `BasicStreamReader#getEventType` (CDATA is reported as such).
    pub fn event_type(&self) -> i32 {
        self.curr_token
    }

    /// Port of `BasicStreamReader#getLocation`.
    pub fn location(&self) -> Res<Location> {
        self.sc.start_location().checked()
    }

    /// Port of `BasicStreamReader#getEncoding`.
    pub fn encoding(&self) -> Option<&str> {
        self.doc_input_encoding.as_deref()
    }

    /// Port of `BasicStreamReader#getDTDRootName`.
    pub fn dtd_root_name(&self) -> Option<String> {
        let lname = self.root_lname.as_ref()?;
        Some(match &self.root_prefix {
            None => lname.to_string(),
            Some(p) => format!("{p}:{lname}"),
        })
    }

    pub fn dtd_public_id(&self) -> Option<&str> {
        self.dtd_public_id.as_deref()
    }

    pub fn dtd_system_id(&self) -> Option<&str> {
        self.dtd_system_id.as_deref()
    }

    fn check_elem_state(&self, start_only: bool) -> Res<()> {
        let ok =
            self.curr_token == START_ELEMENT || (!start_only && self.curr_token == END_ELEMENT);
        if ok {
            Ok(())
        } else if start_only {
            Err(Exc::illegal_state("Current state not START_ELEMENT"))
        } else {
            Err(Exc::illegal_state(
                "Current state not START_ELEMENT or END_ELEMENT",
            ))
        }
    }

    /// Port of `BasicStreamReader#getNamespaceCount`.
    pub fn namespace_count(&self) -> Res<usize> {
        self.check_elem_state(false)?;
        Ok(self.st.elem.current_ns_count())
    }

    /// Port of `getNamespacePrefix(i)` and `getNamespaceURI(i)` (null URIs as "").
    pub fn namespace(&self, i: usize) -> Res<(Option<Name>, String)> {
        self.check_elem_state(false)?;
        let (prefix, uri) = self.st.elem.local_ns(i);
        Ok((prefix, uri.map_or_default(|u| u.to_string())))
    }

    /// Port of `BasicStreamReader#getLocalName` for elements.
    pub fn local_name(&self) -> Res<Name> {
        if self.curr_token == START_ELEMENT || self.curr_token == END_ELEMENT {
            return self.st.elem.local_name();
        }
        Err(Exc::illegal_state(
            "Current state not START_ELEMENT, END_ELEMENT or ENTITY_REFERENCE",
        ))
    }

    /// `getName().getPrefix()`.
    pub fn prefix(&self) -> Res<Option<Name>> {
        self.check_elem_state(false)?;
        self.st.elem.prefix()
    }

    /// `getName().getNamespaceURI()`.
    pub fn name_namespace_uri(&self) -> Res<String> {
        self.check_elem_state(false)?;
        Ok(self.st.elem.ns_uri()?.map_or_default(|u| u.to_string()))
    }

    pub fn attribute_count(&self) -> Res<usize> {
        self.check_elem_state(true)?;
        Ok(self.st.elem.attrs.count())
    }

    /// `getAttributeLocalName(i)`, `getAttributeValue(i)` and
    /// `getAttributeName(i).getNamespaceURI()`.
    pub fn attribute(&self, i: usize) -> Res<(Name, String, String)> {
        self.check_elem_state(true)?;
        let a = &self.st.elem.attrs;
        Ok((
            Rc::clone(a.local_name(i)),
            a.value(i),
            a.uri(i).map_or_default(|u| u.to_string()),
        ))
    }

    /// Port of `BasicStreamReader#getText`, as UTF-16 (a text split into several events can
    /// split a surrogate pair).
    pub fn text(&mut self) -> Res<Vec<u16>> {
        if (1 << self.curr_token) & MASK_GET_TEXT == 0 {
            return Err(Exc::illegal_state(format!(
                "Not a textual event ({})",
                token_type_desc(self.curr_token)
            )));
        }
        if self.token_state < TEXT_THRESHOLD {
            self.safe_finish_token()?;
        }
        if self.curr_token == ENTITY_REFERENCE || self.curr_token == DTD {
            // The populator never asks for these.
            return Ok(Vec::new());
        }
        Ok(self.text.contents(&self.sc.io.bufs))
    }

    /// The element stack, which the populator's error recovery manipulates.
    pub fn elem_stack_is_empty(&self) -> bool {
        self.st.elem.is_empty()
    }

    pub fn elem_stack_local_name(&self) -> Res<Name> {
        self.st.elem.local_name()
    }

    pub fn elem_stack_pop(&mut self) -> Res<i32> {
        self.st.elem.pop()
    }

    /// `getInputElementStack().push(null, "dummy")`.
    /// Accounts for `chars` more characters consumed by `loadMore` calls whose reads failed.
    pub fn skip_failed_loads(&mut self, chars: i64) {
        self.sc.d.processed += chars;
        self.sc.d.row_start -= chars;
    }

    pub fn elem_stack_push_dummy(&mut self) {
        self.st.elem.push(None, Rc::from("dummy"));
    }

    /// Port of `BasicStreamReader#close`.
    pub fn close(&mut self) {
        if self.parse_state != STATE_CLOSED {
            self.parse_state = STATE_CLOSED;
            if self.curr_token != END_DOCUMENT {
                self.curr_token = END_DOCUMENT;
                self.secondary_token = END_DOCUMENT;
            }
            self.sc.close_all_input();
            self.text.recycle(true, &mut self.sc.io.recycler);
        }
    }

    // --- next() ------------------------------------------------------------------------

    /// Port of `BasicStreamReader#next`.
    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> Res<i32> {
        if let Some(e) = self.pending_exception.take() {
            return Err(e);
        }
        self.next_inner().map_err(Exc::wrap_io)
    }

    fn next_inner(&mut self) -> Res<i32> {
        if self.parse_state == STATE_TREE {
            let t = self.next_from_tree()?;
            self.curr_token = t;
            if t == CDATA {
                if self.validate_text && self.token_state < TEXT_THRESHOLD {
                    self.finish_token(false)?;
                }
            } else if t == CHARACTERS && self.validate_text && self.token_state < TEXT_THRESHOLD {
                self.finish_token(false)?;
            }
            return Ok(t);
        }
        if self.parse_state == STATE_PROLOG {
            self.next_from_prolog(true)?;
        } else if self.parse_state == STATE_EPILOG {
            if self.next_from_prolog(false)? {
                self.secondary_token = 0;
            }
        } else {
            if self.secondary_token == END_DOCUMENT {
                self.secondary_token = 0;
                return Ok(END_DOCUMENT);
            }
            return Err(Exc::runtime("java.util.NoSuchElementException", ""));
        }
        Ok(self.curr_token)
    }

    fn get_next(&mut self) -> Res<i32> {
        self.sc.get_next(&mut self.st)
    }

    fn get_next_char(&mut self, err: &str) -> Res<u16> {
        self.sc.get_next_char(&mut self.st, err)
    }

    fn next_char(&mut self, err: &str) -> Res<u16> {
        self.sc.next_char(&mut self.st, err)
    }

    fn set_token_location(&mut self, back: i64) {
        self.sc.token_total = self.sc.d.processed + self.sc.d.ptr as i64 - back;
        self.sc.token_row = self.sc.d.row;
        self.sc.token_col = self.sc.d.ptr as i64 - self.sc.d.row_start - back;
    }

    /// Port of `BasicStreamReader#nextFromProlog`: whether the end of input was reached.
    fn next_from_prolog(&mut self, is_prolog: bool) -> Res<bool> {
        let mut i;
        if self.token_state < TEXT_THRESHOLD {
            self.token_state = TOKEN_FULL_COALESCED;
            i = self.skip_token()?;
        } else {
            self.set_token_location(0);
            i = self.get_next()?;
        }
        if (0..=i32::from(CHAR_SPACE)).contains(&i) {
            // Prolog white space is not reported.
            self.sc.d.ptr -= 1;
            i = self.sc.get_next_after_ws(&mut self.st)?;
            if i >= 0 {
                self.set_token_location(1);
            }
        }
        if i < 0 {
            self.handle_eof(is_prolog)?;
            self.parse_state = STATE_CLOSED;
            return Ok(true);
        }
        let suffix = if is_prolog {
            SUFFIX_IN_PROLOG
        } else {
            SUFFIX_IN_EPILOG
        };
        if i != i32::from(b'<') {
            return Err(self
                .sc
                .unexpected_char(i, &format!("{suffix}; expected '<'")));
        }
        let c = self.get_next_char(suffix)?;
        if c == ch(b'?') {
            self.curr_token = self.read_pi_primary()?;
        } else if c == ch(b'!') {
            self.next_from_prolog_bang(is_prolog)?;
        } else if c == ch(b'/') {
            if is_prolog {
                return Err(self
                    .sc
                    .parse_error("Unexpected character combination '</' in prolog."));
            }
            return Err(self.sc.parse_error(
                "Unexpected character combination '</' in epilog (extra close tag?).",
            ));
        } else if c == ch(b':') || self.sc.is_name_start_char(c) {
            if !is_prolog {
                // `handleExtraRoot`: only allowed when reading multiple documents.
                return Err(self
                    .sc
                    .parse_error("Illegal to have multiple roots (start tag in epilog?)."));
            }
            self.handle_root_elem(c)?;
            self.curr_token = START_ELEMENT;
        } else {
            return Err(self
                .sc
                .unexpected_char(i32::from(c), &format!("{suffix}, after '<'.")));
        }
        Ok(false)
    }

    /// Port of `BasicStreamReader#handleRootElem`.
    fn handle_root_elem(&mut self, c: u16) -> Res<()> {
        self.parse_state = STATE_TREE;
        self.handle_start_elem(c)
    }

    /// Port of `BasicStreamReader#handleEOF`.
    fn handle_eof(&mut self, is_prolog: bool) -> Res<i32> {
        self.curr_token = END_DOCUMENT;
        self.secondary_token = END_DOCUMENT;
        self.text.recycle(true, &mut self.sc.io.recycler);
        if is_prolog {
            return Err(self.sc.unexpected_eof(SUFFIX_IN_PROLOG));
        }
        Ok(self.curr_token)
    }

    /// Port of `BasicStreamReader#nextFromPrologBang`.
    fn next_from_prolog_bang(&mut self, is_prolog: bool) -> Res<()> {
        let mut i = self.get_next()?;
        if i < 0 {
            return Err(self.sc.unexpected_eof(SUFFIX_IN_PROLOG));
        }
        if i == i32::from(b'D') {
            if let Some(keyw) = self.check_keyword(ch(b'D'), "DOCTYPE")? {
                return Err(self.sc.parse_error(format!(
                    "Unrecognized XML directive '<!{keyw}' (misspelled DOCTYPE?)."
                )));
            }
            if !is_prolog {
                return Err(self.sc.parse_error(ERR_DTD_IN_EPILOG));
            }
            if self.st_doctype_found {
                return Err(self.sc.parse_error(ERR_DTD_DUP));
            }
            self.st_doctype_found = true;
            self.curr_token = DTD;
            return self.start_dtd();
        } else if i == i32::from(b'-') {
            let suffix = if is_prolog {
                SUFFIX_IN_PROLOG
            } else {
                SUFFIX_IN_EPILOG
            };
            let c = self.get_next_char(suffix)?;
            if c != ch(b'-') {
                return Err(self.sc.unexpected_char(i, " (malformed comment?)"));
            }
            self.token_state = TOKEN_STARTED;
            self.curr_token = COMMENT;
            return Ok(());
        } else if i == i32::from(b'[') {
            i = self.sc.peek_next()?;
            if i == i32::from(b'C') {
                return Err(self.sc.unexpected_char(i, ERR_CDATA_IN_EPILOG));
            }
        }
        Err(self
            .sc
            .unexpected_char(i, " after '<!' (malformed comment?)"))
    }

    /// Port of `BasicStreamReader#checkKeyword`: `None` if the keyword is there.
    fn check_keyword(&mut self, mut c: u16, expected: &str) -> Res<Option<String>> {
        let exp: Vec<u16> = expected.encode_utf16().collect();
        let mut ptr = 0;
        let len = exp.len();
        while exp[ptr] == c {
            ptr += 1;
            if ptr >= len {
                break;
            }
            if self.sc.d.ptr < self.sc.d.len {
                c = self.sc.take();
            } else {
                let ci = self.get_next()?;
                if ci < 0 {
                    break;
                }
                c = ci as u16;
            }
        }
        if ptr == len {
            let i = self.sc.peek_next()?;
            if i < 0 || (!self.sc.is_name_char(i as u16) && i != i32::from(b':')) {
                return Ok(None);
            }
        }
        let mut sb = exp[..ptr].to_vec();
        sb.push(c);
        loop {
            if self.sc.d.ptr < self.sc.d.len {
                c = self.sc.take();
            } else {
                let ci = self.get_next()?;
                if ci < 0 {
                    break;
                }
                c = ci as u16;
            }
            if !self.sc.is_name_char(c) {
                self.sc.d.ptr -= 1;
                break;
            }
            sb.push(c);
        }
        Ok(Some(String::from_utf16_lossy(&sb)))
    }

    /// Port of `BasicStreamReader#checkCData`.
    fn check_cdata(&mut self) -> Res<()> {
        let c = self.sc.get_next_char_from_current(SUFFIX_IN_CDATA)?;
        if let Some(wrong) = self.check_keyword(c, "CDATA")? {
            return Err(self.sc.parse_error(format!(
                "Unrecognized XML directive '{wrong}'; expected 'CDATA'."
            )));
        }
        let c = self.sc.get_next_char_from_current(SUFFIX_IN_CDATA)?;
        if c != ch(b'[') {
            return Err(self
                .sc
                .unexpected_char(i32::from(c), "excepted '[' after '<![CDATA'"));
        }
        Ok(())
    }

    /// Port of `BasicStreamReader#startDTD` (namespace-aware).
    #[allow(clippy::too_many_lines)] // a port of one Java method
    fn start_dtd(&mut self) -> Res<()> {
        self.text.reset_initialized(&mut self.sc.io.recycler);
        let mut c = self.sc.get_next_in_curr_after_ws(SUFFIX_IN_DTD)?;
        let s = self.sc.parse_local_name(c)?;
        c = self.get_next_char(SUFFIX_IN_DTD)?;
        if c == ch(b':') {
            self.root_prefix = Some(s);
            let c = self.get_next_char(SUFFIX_EOF_EXP_NAME)?;
            self.root_lname = Some(self.sc.parse_local_name(c)?);
        } else if c <= CHAR_SPACE || c == ch(b'[') || c == ch(b'>') {
            self.sc.d.ptr -= 1;
            self.root_prefix = None;
            self.root_lname = Some(s);
        } else {
            return Err(self.sc.unexpected_char(
                i32::from(c),
                " in DOCTYPE declaration; expected '[' or white space.",
            ));
        }
        c = self.sc.get_next_in_curr_after_ws(SUFFIX_IN_DTD)?;
        if c != ch(b'[') && c != ch(b'>') {
            let keyw;
            if c == ch(b'P') {
                let n = self.get_next_char(SUFFIX_IN_DTD)?;
                keyw = self.check_keyword(n, "UBLIC")?.map(|k| format!("P{k}"));
                if keyw.is_none() {
                    let n = self.get_next_char(SUFFIX_IN_DTD)?;
                    if !self.skip_ws(n)? {
                        return Err(self.sc.unexpected_char(
                            i32::from(c),
                            &format!(
                                "{SUFFIX_IN_DTD}; expected a space between PUBLIC keyword and public id"
                            ),
                        ));
                    }
                    c = self.sc.get_next_char_from_current(SUFFIX_IN_DTD)?;
                    if c != ch(b'"') && c != ch(b'\'') {
                        return Err(self.sc.unexpected_char(
                            i32::from(c),
                            &format!("{SUFFIX_IN_DTD}; expected a public identifier."),
                        ));
                    }
                    self.dtd_public_id =
                        Some(
                            self.sc
                                .parse_public_id(&mut self.st, c, false, SUFFIX_IN_DTD)?,
                        );
                    let n = self.get_next_char(SUFFIX_IN_DTD)?;
                    if !self.skip_ws(n)? {
                        return Err(self.sc.unexpected_char(
                            i32::from(c),
                            &format!(
                                "{SUFFIX_IN_DTD}; expected a space between public and system identifiers"
                            ),
                        ));
                    }
                    c = self.sc.get_next_char_from_current(SUFFIX_IN_DTD)?;
                    if c != ch(b'"') && c != ch(b'\'') {
                        return Err(self.sc.parse_error(format!(
                            "{SUFFIX_IN_DTD}; expected a system identifier."
                        )));
                    }
                    self.dtd_system_id =
                        Some(
                            self.sc
                                .parse_system_id(&mut self.st, c, false, SUFFIX_IN_DTD)?,
                        );
                }
            } else if c == ch(b'S') {
                self.dtd_public_id = None;
                let n = self.get_next_char(SUFFIX_IN_DTD)?;
                keyw = self.check_keyword(n, "YSTEM")?.map(|k| format!("S{k}"));
                if keyw.is_none() {
                    c = self.sc.get_next_in_curr_after_ws(SUFFIX_IN_DTD)?;
                    if c != ch(b'"') && c != ch(b'\'') {
                        return Err(self.sc.unexpected_char(
                            i32::from(c),
                            &format!("{SUFFIX_IN_DTD}; expected a system identifier."),
                        ));
                    }
                    let id = self
                        .sc
                        .parse_system_id(&mut self.st, c, false, SUFFIX_IN_DTD)?;
                    self.dtd_system_id = if id.is_empty() { None } else { Some(id) };
                }
            } else if !self.sc.is_name_start_char(c) {
                return Err(self.sc.unexpected_char(
                    i32::from(c),
                    &format!("{SUFFIX_IN_DTD}; expected keywords 'PUBLIC' or 'SYSTEM'."),
                ));
            } else {
                self.sc.d.ptr -= 1;
                keyw = self.check_keyword(c, "SYSTEM")?;
            }
            if let Some(keyw) = keyw {
                return Err(self.sc.parse_error(format!(
                    "Unexpected keyword '{keyw}'; expected 'PUBLIC' or 'SYSTEM'"
                )));
            }
            c = self.sc.get_next_in_curr_after_ws(SUFFIX_IN_DTD)?;
        }
        if c != ch(b'[') && c != ch(b'>') {
            return Err(self.sc.unexpected_char(
                i32::from(c),
                &format!("{SUFFIX_IN_DTD}; expected closing '>'."),
            ));
        }
        self.sc.d.ptr -= 1;
        self.token_state = TOKEN_STARTED;
        Ok(())
    }

    /// Port of `ValidatingStreamReader#finishDTD` (DTD support on, not validating; the
    /// internal subset text is never needed).
    fn finish_dtd(&mut self) -> Res<()> {
        let mut c = self.get_next_char(SUFFIX_IN_DTD)?;
        let mut int_subset = None;
        if c == ch(b'[') {
            let io = std::mem::take(&mut self.sc.io);
            let (result, io, data) = DtdReader::read_internal_subset(
                io,
                self.sc.input,
                &self.sc.d,
                self.sc.d.xml11,
                self.sc.doc_xml_version,
            );
            self.sc.io = io;
            self.restore_buffer_state(&data);
            int_subset = Some(result?);
            c = self
                .sc
                .get_next_char_after_ws(&mut self.st, SUFFIX_IN_DTD_INTERNAL)?;
        }
        if c != ch(b'>') {
            return Err(self.sc.unexpected_char(
                i32::from(c),
                "; expected '>' to finish DOCTYPE declaration.",
            ));
        }
        let mut ext_subset = None;
        if self.dtd_public_id.is_some() || self.dtd_system_id.is_some() {
            ext_subset = Some(self.find_dtd_ext_subset(int_subset.as_ref())?);
        }
        // `combineWithExternalSubset` with an empty external subset keeps the internal one.
        let dtd: DtdSubset = match (int_subset, ext_subset) {
            (Some(i), _) => i,
            (None, Some(e)) => e,
            (None, None) => return Ok(()),
        };
        self.st.general_entities.clone_from(&dtd.general_entities);
        let validator = DtdValidator::new(&dtd);
        self.st.elem.set_validator(validator);
        Ok(())
    }

    fn restore_buffer_state(&mut self, data: &InputData) {
        self.sc.d.copy_buffer_state_from(data);
    }

    /// Port of `ValidatingStreamReader#findDtdExtSubset` with an empty DTD cache.
    fn find_dtd_ext_subset(&mut self, int_subset: Option<&DtdSubset>) -> Res<DtdSubset> {
        // `constructDtdId` resolves the system id as a URL, which can fail.
        if let Some(sys_id) = self.dtd_system_id.as_deref()
            && !sys_id.is_empty()
        {
            super::url::url_from_system_id(sys_id)?;
        }
        let Some(_) = &self.dtd_system_id else {
            return Err(self.sc.parse_error(format!(
                "Can not resolve DTD with public id '{}'; missing system identifier.",
                self.dtd_public_id.as_deref().unwrap_or("null")
            )));
        };
        let version = if self.sc.doc_xml_version == XML_V_UNKNOWN {
            XML_V_10
        } else {
            self.sc.doc_xml_version
        };
        let src = self
            .sc
            .io
            .add_empty_external_source(self.sc.input, None, version)?;
        let io = std::mem::take(&mut self.sc.io);
        let (result, io) = DtdReader::read_external_subset(
            io,
            src,
            self.sc.d.buf,
            self.sc.d.xml11,
            self.sc.doc_xml_version,
            int_subset,
        );
        self.sc.io = io;
        result
    }

    /// Port of `BasicStreamReader#nextFromTree`.
    #[allow(clippy::too_many_lines)] // a port of one Java method
    fn next_from_tree(&mut self) -> Res<i32> {
        let i = if self.token_state < TEXT_THRESHOLD {
            if self.vld_content == CONTENT_ALLOW_VALIDATABLE_TEXT
                && (self.curr_token == CHARACTERS || self.curr_token == CDATA)
            {
                return Err(self
                    .sc
                    .parse_error("Internal error: skipping validatable text"));
            }
            self.skip_token()?
        } else {
            if self.curr_token == START_ELEMENT {
                if self.st_empty_elem {
                    self.st_empty_elem = false;
                    return Ok(END_ELEMENT);
                }
            } else if self.curr_token == END_ELEMENT {
                let vld = self.st.elem.pop()?;
                self.vld_content = vld;
                self.validate_text = vld == CONTENT_ALLOW_VALIDATABLE_TEXT;
                if self.st.elem.is_empty() {
                    self.parse_state = STATE_EPILOG;
                    if self.next_from_prolog(false)? {
                        self.secondary_token = 0;
                    }
                    self.text.recycle(false, &mut self.sc.io.recycler);
                    return Ok(self.curr_token);
                }
            } else if self.curr_token == CDATA && self.token_state <= TOKEN_PARTIAL_SINGLE {
                self.set_token_location(0);
                let c = self.next_char(SUFFIX_IN_CDATA)?;
                if self.read_cdata_primary(c)? {
                    if self.text.size() > 0 {
                        return Ok(CDATA);
                    }
                } else if self.text.size() == 0 && self.read_cdata_secondary(1)? {
                    if self.text.size() > 0 {
                        self.token_state = TOKEN_FULL_SINGLE;
                        return Ok(CDATA);
                    }
                } else {
                    self.token_state = TOKEN_PARTIAL_SINGLE;
                    return Ok(CDATA);
                }
            }
            self.set_token_location(0);
            self.get_next()?
        };
        if i < 0 {
            if !self.st.elem.is_empty() {
                let desc = self.st.elem.top_element_desc()?;
                return Err(self
                    .sc
                    .unexpected_eof(&format!("; was expecting a close tag for element <{desc}>")));
            }
            return self.handle_eof(false);
        }
        // Java loops here, but without entity replacement every iteration returns.
        if i == i32::from(b'&') {
            if self.vld_content == CONTENT_ALLOW_NONE {
                return Err(self.report_invalid_content(ENTITY_REFERENCE)?);
            }
            let c = self.sc.resolve_char_only_entity(&mut self.st, true)?;
            if c != 0 {
                if self.vld_content <= CONTENT_ALLOW_WS
                    && c > CHAR_SPACE
                    && self.vld_content < CONTENT_ALLOW_WS
                {
                    return Err(self.report_invalid_content(CHARACTERS)?);
                }
                self.text.reset_initialized(&mut self.sc.io.recycler);
                self.text
                    .append_char(c, &self.sc.io.bufs, &mut self.sc.io.recycler);
                self.token_state = TOKEN_STARTED;
                return Ok(CHARACTERS);
            }
            // The entity (`mCurrEntity`) is never asked for.
            self.sc.resolve_non_char_entity(&mut self.st)?;
            self.token_state = TOKEN_FULL_COALESCED;
            return Ok(ENTITY_REFERENCE);
        }
        if i == i32::from(b'<') {
            let c = self.get_next_char(SUFFIX_IN_ELEMENT)?;
            if c == ch(b'?') {
                if self.vld_content == CONTENT_ALLOW_NONE {
                    return Err(self.report_invalid_content(PROCESSING_INSTRUCTION)?);
                }
                return self.read_pi_primary();
            }
            if c == ch(b'!') {
                let t = self.next_from_tree_comment_or_cdata()?;
                if self.vld_content == CONTENT_ALLOW_NONE {
                    return Err(self.report_invalid_content(t)?);
                }
                return Ok(t);
            }
            if c == ch(b'/') {
                self.read_end_elem()?;
                if self.sc.curr_depth == self.sc.input_top_depth {
                    let top = if self.st.elem.is_empty() {
                        "[ROOT]".to_owned()
                    } else {
                        self.st.elem.top_element_desc()?
                    };
                    let id = self.sc.io.entity_id(self.sc.input);
                    return Err(self.sc.parse_error(format!(
                        "Improper GE/element nesting: entity &{} contains closing tag for <{top}>",
                        id.as_deref().unwrap_or("null")
                    )));
                }
                self.sc.curr_depth -= 1;
                return Ok(END_ELEMENT);
            }
            if c == ch(b':') || self.sc.is_name_start_char(c) {
                self.handle_start_elem(c)?;
                return Ok(START_ELEMENT);
            }
            if c == ch(b'[') {
                return Err(self.sc.unexpected_char(
                    i32::from(c),
                    " in content after '<' (malformed <![CDATA[]] directive?)",
                ));
            }
            return Err(self.sc.unexpected_char(
                i32::from(c),
                " in content after '<' (malformed start element?).",
            ));
        }
        if self.vld_content <= CONTENT_ALLOW_WS && i <= i32::from(CHAR_SPACE) {
            self.token_state = if self.read_space_primary(i as u16)? {
                TOKEN_FULL_COALESCED
            } else {
                TOKEN_STARTED
            };
            return Ok(SPACE);
        }
        if self.read_text_primary(i as u16)? {
            self.token_state = TOKEN_FULL_SINGLE;
        } else if self.text.size() >= SHORTEST_TEXT_SEGMENT {
            self.token_state = TOKEN_PARTIAL_SINGLE;
        } else {
            self.token_state = TOKEN_STARTED;
        }
        Ok(CHARACTERS)
    }

    /// Port of `ValidatingStreamReader#reportInvalidContent` (always an error).
    fn report_invalid_content(&self, evt_type: i32) -> Res<Exc> {
        let desc = self.st.elem.top_element_desc()?;
        let msg = match self.vld_content {
            CONTENT_ALLOW_NONE => message_format(
                "Element <{0}> has EMPTY content specification; can not contain {1}",
                &[&desc, &token_type_desc(evt_type)],
            ),
            CONTENT_ALLOW_WS => message_format(
                "Element <{0}> has non-mixed content specification; can not contain non-white space text, or any CDATA sections",
                &[&desc],
            ),
            CONTENT_ALLOW_VALIDATABLE_TEXT | CONTENT_ALLOW_ANY_TEXT => message_format(
                "Element <{0}> has ANY content specification; can not contain {1}",
                &[&desc, &token_type_desc(evt_type)],
            ),
            _ => {
                return Ok(self.sc.parse_error(format!(
                    "Internal error: trying to report invalid content for {evt_type}"
                )));
            }
        };
        Ok(Exc::stream(
            StreamClass::Validation,
            msg,
            Some(self.sc.last_char_location()),
        ))
    }

    /// Port of `BasicStreamReader#handleStartElem` (namespace-aware).
    fn handle_start_elem(&mut self, c: u16) -> Res<()> {
        self.token_state = TOKEN_FULL_COALESCED;
        let s = self.sc.parse_local_name(c)?;
        let mut c = self.sc.next_char_from_current(SUFFIX_EOF_EXP_NAME)?;
        if c == ch(b':') {
            let n = self.sc.next_char_from_current(SUFFIX_EOF_EXP_NAME)?;
            let local = self.sc.parse_local_name(n)?;
            self.st.elem.push(Some(s), local);
            c = self.sc.next_char_from_current(SUFFIX_IN_ELEMENT)?;
        } else {
            self.st.elem.push(None, s);
        }
        let empty = if c == ch(b'>') {
            false
        } else {
            self.handle_ns_attrs(c)?
        };
        if !empty {
            self.sc.curr_depth += 1;
        }
        self.st_empty_elem = empty;
        let vld = self.st.elem.resolve_and_validate_element(&self.sc)?;
        self.vld_content = vld;
        self.validate_text = vld == CONTENT_ALLOW_VALIDATABLE_TEXT;
        Ok(())
    }

    /// Port of `BasicStreamReader#handleNsAttrs`: whether the element is empty.
    fn handle_ns_attrs(&mut self, mut c: u16) -> Res<bool> {
        loop {
            if c <= CHAR_SPACE {
                c = self
                    .sc
                    .get_next_in_curr_after_ws_from(SUFFIX_IN_ELEMENT, c)?;
            } else if c != ch(b'/') && c != ch(b'>') {
                return Err(self
                    .sc
                    .unexpected_char(i32::from(c), " excepted space, or '>' or \"/>\""));
            }
            if c == ch(b'/') {
                c = self.sc.get_next_char_from_current(SUFFIX_IN_ELEMENT)?;
                if c != ch(b'>') {
                    return Err(self.sc.unexpected_char(i32::from(c), " expected '>'"));
                }
                return Ok(true);
            } else if c == ch(b'>') {
                return Ok(false);
            } else if c == ch(b'<') {
                return Err(self
                    .sc
                    .parse_error("Unexpected '<' character in element (missing closing '>'?)"));
            }
            let s = self.sc.parse_local_name(c)?;
            c = self.sc.next_char_from_current(SUFFIX_EOF_EXP_NAME)?;
            let (prefix, local) = if c == ch(b':') {
                let n = self.sc.next_char_from_current(SUFFIX_EOF_EXP_NAME)?;
                (Some(s), self.sc.parse_local_name(n)?)
            } else {
                self.sc.d.ptr -= 1;
                (None, s)
            };
            c = self.sc.next_char_from_current(SUFFIX_IN_ELEMENT)?;
            if c <= CHAR_SPACE {
                c = self
                    .sc
                    .get_next_in_curr_after_ws_from(SUFFIX_IN_ELEMENT, c)?;
            }
            if c != ch(b'=') {
                return Err(self.sc.unexpected_char(i32::from(c), " expected '='"));
            }
            c = self.sc.next_char_from_current(SUFFIX_IN_ELEMENT)?;
            if c <= CHAR_SPACE {
                c = self
                    .sc
                    .get_next_in_curr_after_ws_from(SUFFIX_IN_ELEMENT, c)?;
            }
            if c != ch(b'"') && c != ch(b'\'') {
                return Err(self.sc.unexpected_char(
                    i32::from(c),
                    &format!("{SUFFIX_IN_ELEMENT} Expected a quote"),
                ));
            }
            let mut start_len = None;
            let attrs = &mut self.st.elem.attrs;
            let builder = if prefix.as_deref() == Some("xmlns") {
                let Some(b) = attrs.ns_builder(&local) else {
                    return Err(self.sc.parse_error(format!(
                        "Duplicate declaration for namespace prefix '{local}'."
                    )));
                };
                start_len = Some(attrs.builder(b).char_size());
                b
            } else if &*local == "xmlns" && prefix.is_none() {
                let Some(b) = attrs.default_ns_builder() else {
                    return Err(self
                        .sc
                        .parse_error("Duplicate default namespace declaration."));
                };
                b
            } else {
                attrs.attr_builder(prefix, local)
            };
            self.st.elem.attrs.builder(builder).start_new_entry();
            self.parse_non_normalized_attr_value(c, builder)?;
            if !self.sc.d.xml11
                && let Some(start) = start_len
                && self.st.elem.attrs.builder(builder).char_size() == start
            {
                return Err(self.sc.parse_error(ERR_NS_EMPTY));
            }
            c = self.sc.next_char_from_current(SUFFIX_IN_ELEMENT)?;
        }
    }

    /// Port of `BasicStreamReader#parseNonNormalizedAttrValue`.
    fn parse_non_normalized_attr_value(&mut self, quote: u16, b: Builder) -> Res<()> {
        let curr_scope = self.sc.input;
        loop {
            let mut c = self.next_char(SUFFIX_IN_ATTR_VALUE)?;
            if c < CHAR_FIRST_PURE_TEXT {
                if c < CHAR_SPACE {
                    if c == ch(b'\n') {
                        self.sc.mark_lf();
                    } else if c == ch(b'\r') {
                        c = self.get_next_char(SUFFIX_IN_ATTR_VALUE)?;
                        if c != ch(b'\n') {
                            self.sc.d.ptr -= 1;
                            c = ch(b'\r');
                        } else {
                            self.st.elem.attrs.builder(b).push(ch(b'\r'));
                        }
                        self.sc.mark_lf();
                    } else if c != ch(b'\t') {
                        return Err(self.sc.invalid_space(i32::from(c)));
                    }
                } else if c == quote {
                    if self.sc.input == curr_scope {
                        break;
                    }
                } else if c == ch(b'&') {
                    let r = if self.sc.input_in_buffer() >= 3 {
                        self.sc.resolve_simple_entity(&mut self.st, true)?
                    } else {
                        0
                    };
                    if r != 0 {
                        c = r;
                    } else {
                        c = self.sc.fully_resolve_entity(&mut self.st, false)?;
                        if c == 0 {
                            continue;
                        }
                    }
                } else if c == ch(b'<') {
                    return Err(self
                        .sc
                        .parse_error(format!("Unexpected '<' {SUFFIX_IN_ATTR_VALUE}")));
                }
            }
            self.st.elem.attrs.builder(b).push(c);
        }
        Ok(())
    }

    /// Port of `BasicStreamReader#readEndElem`.
    fn read_end_elem(&mut self) -> Res<()> {
        self.token_state = TOKEN_FULL_COALESCED;
        if self.st.elem.is_empty() {
            let name = self.sc.parse_fname_for_error(&mut self.st)?;
            return Err(self.sc.parse_error(format!(
                "Unbalanced close tag </{name}>; no open start tag."
            )));
        }
        let mut c = self.sc.next_char_from_current(SUFFIX_IN_CLOSE_ELEMENT)?;
        if !self.sc.is_name_start_char(c) && c != ch(b':') {
            if c <= CHAR_SPACE {
                return Err(self
                    .sc
                    .unexpected_char(i32::from(c), "; missing element name?"));
            }
            return Err(self
                .sc
                .unexpected_char(i32::from(c), "; expected an element name."));
        }
        let exp_prefix = self.st.elem.prefix()?;
        let exp_local = self.st.elem.local_name()?;
        if let Some(prefix) = exp_prefix.as_ref().filter(|p| !p.is_empty()) {
            let pu: Vec<u16> = prefix.encode_utf16().collect();
            let mut i = 0;
            loop {
                if c != pu[i] {
                    return Err(self.wrong_end(exp_prefix.as_ref(), &exp_local, i, true)?);
                }
                i += 1;
                if i >= pu.len() {
                    break;
                }
                c = self.sc.next_char_from_current(SUFFIX_IN_CLOSE_ELEMENT)?;
            }
            c = self.sc.next_char_from_current(SUFFIX_IN_CLOSE_ELEMENT)?;
            if c != ch(b':') {
                return Err(self.wrong_end(exp_prefix.as_ref(), &exp_local, i, true)?);
            }
            c = self.sc.next_char_from_current(SUFFIX_IN_CLOSE_ELEMENT)?;
        } else if c == ch(b':') {
            c = self.sc.next_char_from_current(SUFFIX_IN_CLOSE_ELEMENT)?;
        }
        let lu: Vec<u16> = exp_local.encode_utf16().collect();
        let len = lu.len();
        let mut i = 0;
        loop {
            if lu.get(i) != Some(&c) {
                return Err(self.wrong_end(exp_prefix.as_ref(), &exp_local, i, false)?);
            }
            i += 1;
            if i >= len {
                break;
            }
            c = self.sc.next_char_from_current(SUFFIX_IN_CLOSE_ELEMENT)?;
        }
        c = self.sc.next_char_from_current(SUFFIX_IN_CLOSE_ELEMENT)?;
        if c <= CHAR_SPACE {
            c = self
                .sc
                .get_next_in_curr_after_ws_from(SUFFIX_IN_CLOSE_ELEMENT, c)?;
        } else if c == ch(b'>') {
        } else if c == ch(b':') || self.sc.is_name_char(c) {
            return Err(self.wrong_end(exp_prefix.as_ref(), &exp_local, len, false)?);
        }
        if c != ch(b'>') {
            return Err(self.sc.unexpected_char(
                i32::from(c),
                &format!("{SUFFIX_IN_CLOSE_ELEMENT} Expected '>'."),
            ));
        }
        Ok(())
    }

    /// Port of `BasicStreamReader#reportWrongEndPrefix`/`#reportWrongEndElem`.
    fn wrong_end(
        &mut self,
        prefix: Option<&Name>,
        local: &Name,
        mut done: usize,
        in_prefix: bool,
    ) -> Res<Exc> {
        self.sc.d.ptr -= 1;
        let full = match prefix.filter(|p| !p.is_empty()) {
            Some(p) => {
                if !in_prefix {
                    done += 1 + p.encode_utf16().count();
                }
                format!("{p}:{local}")
            }
            None if in_prefix => format!("null:{local}"),
            None => local.to_string(),
        };
        let rest = self.sc.parse_fname_for_error(&mut self.st)?;
        let units: Vec<u16> = full.encode_utf16().collect();
        let act = format!(
            "{}{rest}",
            String::from_utf16_lossy(&units[..done.min(units.len())])
        );
        Ok(self.sc.parse_error(format!(
            "Unexpected close tag </{act}>; expected </{full}>."
        )))
    }

    /// Port of `BasicStreamReader#nextFromTreeCommentOrCData`.
    fn next_from_tree_comment_or_cdata(&mut self) -> Res<i32> {
        let c = self.sc.get_next_char_from_current(SUFFIX_IN_DOC)?;
        if c == ch(b'[') {
            self.check_cdata()?;
            let c = self.sc.next_char_from_current(SUFFIX_IN_CDATA)?;
            self.read_cdata_primary(c)?;
            return Ok(CDATA);
        }
        if c == ch(b'-') && self.sc.get_next_char_from_current(SUFFIX_IN_DOC)? == ch(b'-') {
            self.token_state = TOKEN_STARTED;
            return Ok(COMMENT);
        }
        Err(self.sc.parse_error(
            "Unrecognized XML directive; expected CDATA or comment ('<![CDATA[' or '<!--').",
        ))
    }

    /// Port of `BasicStreamReader#skipToken` (not coalescing).
    fn skip_token(&mut self) -> Res<i32> {
        let result: i32 = match self.curr_token {
            CDATA => {
                if self.token_state <= TOKEN_PARTIAL_SINGLE {
                    self.skip_comment_or_cdata(SUFFIX_IN_CDATA, ch(b']'), false)?;
                }
                self.get_next()?
            }
            COMMENT => {
                self.skip_comment_or_cdata(SUFFIX_IN_COMMENT, ch(b'-'), true)?;
                0
            }
            CHARACTERS => {
                let i = self.get_next()?;
                self.skip_token_text(i)?
            }
            DTD => {
                self.finish_dtd()?;
                0
            }
            PROCESSING_INSTRUCTION => loop {
                let mut c = self.sc.next_char_from_current(SUFFIX_IN_PROC_INSTR)?;
                if c == ch(b'?') {
                    loop {
                        c = self.sc.next_char_from_current(SUFFIX_IN_PROC_INSTR)?;
                        if c != ch(b'?') {
                            break;
                        }
                    }
                    if c == ch(b'>') {
                        break 0;
                    }
                }
                if c < CHAR_SPACE {
                    if c == ch(b'\n') || c == ch(b'\r') {
                        self.sc.skip_crlf(c)?;
                    } else if c != ch(b'\t') {
                        return Err(self.sc.invalid_space(i32::from(c)));
                    }
                }
            },
            SPACE => 'outer: loop {
                while self.sc.d.ptr < self.sc.d.len {
                    let c = self.sc.take();
                    if c > CHAR_SPACE {
                        break 'outer i32::from(c);
                    }
                    if c == ch(b'\n') || c == ch(b'\r') {
                        self.sc.skip_crlf(c)?;
                    } else if c != CHAR_SPACE && c != ch(b'\t') {
                        return Err(self.sc.invalid_space(i32::from(c)));
                    }
                }
                if !self.sc.load_more(&mut self.st)? {
                    break -1;
                }
            },
            t @ (ENTITY_REFERENCE | START_DOCUMENT | END_DOCUMENT) => {
                return Err(Exc::illegal_state(format!(
                    "skipToken() called when current token is {}",
                    token_type_desc(t)
                )));
            }
            t => {
                return Err(Exc::illegal_state(format!(
                    "Internal error: unexpected token {}",
                    token_type_desc(t)
                )));
            }
        };
        if result < 1 {
            self.set_token_location(0);
            return if result < 0 {
                Ok(result)
            } else {
                self.get_next()
            };
        }
        self.set_token_location(1);
        Ok(result)
    }

    /// Port of `BasicStreamReader#skipCommentOrCData`.
    fn skip_comment_or_cdata(&mut self, err: &str, end: u16, prevent_doubles: bool) -> Res<()> {
        loop {
            let mut c;
            loop {
                c = self.sc.next_char_from_current(err)?;
                if c < CHAR_SPACE {
                    if c == ch(b'\n') || c == ch(b'\r') {
                        self.sc.skip_crlf(c)?;
                    } else if c != ch(b'\t') {
                        return Err(self.sc.invalid_space(i32::from(c)));
                    }
                }
                if c == end {
                    break;
                }
            }
            c = self.get_next_char(err)?;
            if c == end {
                c = self.get_next_char(err)?;
                if c == ch(b'>') {
                    break;
                }
                if prevent_doubles {
                    return Err(self
                        .sc
                        .parse_error("String '--' not allowed in comment (missing '>'?)"));
                }
                while c == end {
                    c = self.sc.next_char_from_current(err)?;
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

    /// Port of `BasicStreamReader#skipTokenText` (entities not replaced).
    fn skip_token_text(&mut self, mut i: i32) -> Res<i32> {
        'main: loop {
            if i == i32::from(b'<') {
                return Ok(i);
            }
            if i == i32::from(b'&') {
                if self.sc.resolve_char_only_entity(&mut self.st, true)? == 0 {
                    return Ok(i);
                }
            } else if i < i32::from(CHAR_SPACE) {
                if i == 13 || i == 10 {
                    self.sc.skip_crlf(i as u16)?;
                } else if i < 0 {
                    return Ok(i);
                } else if i != 9 {
                    return Err(self.sc.invalid_space(i));
                }
            }
            while self.sc.d.ptr < self.sc.d.len {
                let c = self.sc.take();
                if c < CHAR_FIRST_PURE_TEXT {
                    i = i32::from(c);
                    continue 'main;
                }
            }
            i = self.get_next()?;
        }
    }

    /// Port of `BasicStreamReader#safeFinishToken`: errors become unchecked exceptions.
    fn safe_finish_token(&mut self) -> Res<()> {
        let defer = self.curr_token == CHARACTERS;
        self.finish_token(defer).map_err(Exc::lazy)
    }

    /// Port of `BasicStreamReader#finishToken` (not coalescing).
    fn finish_token(&mut self, defer_errors: bool) -> Res<()> {
        match self.curr_token {
            CDATA => {
                self.token_state = if self.read_cdata_secondary(SHORTEST_TEXT_SEGMENT)? {
                    TOKEN_FULL_SINGLE
                } else {
                    TOKEN_PARTIAL_SINGLE
                };
                Ok(())
            }
            CHARACTERS => {
                self.token_state =
                    if self.read_text_secondary(SHORTEST_TEXT_SEGMENT, defer_errors)? {
                        TOKEN_FULL_SINGLE
                    } else {
                        TOKEN_PARTIAL_SINGLE
                    };
                Ok(())
            }
            SPACE => {
                self.read_space_secondary()?;
                self.token_state = TOKEN_FULL_COALESCED;
                Ok(())
            }
            COMMENT => {
                self.read_comment()?;
                self.token_state = TOKEN_FULL_COALESCED;
                Ok(())
            }
            DTD => {
                let r = self.finish_dtd();
                self.token_state = TOKEN_FULL_COALESCED;
                r
            }
            PROCESSING_INSTRUCTION => {
                self.read_pi()?;
                self.token_state = TOKEN_FULL_COALESCED;
                Ok(())
            }
            t
            @ (START_ELEMENT | END_ELEMENT | ENTITY_REFERENCE | START_DOCUMENT | END_DOCUMENT) => {
                Err(Exc::illegal_state(format!(
                    "finishToken() called when current token is {}",
                    token_type_desc(t)
                )))
            }
            t => Err(Exc::illegal_state(format!(
                "Internal error: unexpected token {}",
                token_type_desc(t)
            ))),
        }
    }

    /// Port of `BasicStreamReader#readComment`.
    fn read_comment(&mut self) -> Res<()> {
        let input_len = self.sc.d.len;
        let mut ptr = self.sc.d.ptr;
        let start = ptr;
        while ptr < input_len {
            let c = self.sc.at(ptr);
            ptr += 1;
            if c > ch(b'-') {
                continue;
            }
            if c < CHAR_SPACE {
                if c == ch(b'\n') {
                    self.sc.mark_lf_at(ptr);
                } else if c == ch(b'\r') {
                    if ptr < input_len {
                        if self.sc.at(ptr) == ch(b'\n') {
                            ptr += 1;
                        }
                        self.sc.mark_lf_at(ptr);
                    } else {
                        ptr -= 1;
                        break;
                    }
                } else if c != ch(b'\t') {
                    return Err(self.sc.invalid_space(i32::from(c)));
                }
            } else if c == ch(b'-') {
                if ptr + 1 >= input_len {
                    ptr -= 1;
                    break;
                }
                if self.sc.at(ptr) != ch(b'-') {
                    continue;
                }
                if self.sc.at(ptr + 1) != ch(b'>') {
                    return Err(self.sc.parse_error(ERR_HYPHENS_IN_COMMENT));
                }
                self.text
                    .reset_with_shared(self.sc.d.buf, start, ptr - start - 1);
                self.sc.d.ptr = ptr + 2;
                return Ok(());
            }
        }
        self.sc.d.ptr = ptr;
        let chars = self.sc.io.bufs.get(self.sc.d.buf)[start..ptr].to_vec();
        self.text.reset_with_copy(&chars, &mut self.sc.io.recycler);
        self.read_comment2()
    }

    /// Appends `c` at `*out_ptr` of the text buffer's current segment, starting a new segment
    /// first when the current one is full (`if (outPtr >= outBuf.length) {...}`).
    fn put_before(&mut self, out_ptr: &mut usize, c: u16) {
        if *out_ptr >= self.text.current_len() {
            self.text.finish_current_segment();
            *out_ptr = 0;
        }
        self.text.cur_mut()[*out_ptr] = c;
        *out_ptr += 1;
    }

    /// Appends `c`, then starts a new segment if that filled the current one
    /// (`outBuf[outPtr++] = c; if (outPtr >= outBuf.length) {...}`).
    fn put_after(&mut self, out_ptr: &mut usize, c: u16) {
        self.text.cur_mut()[*out_ptr] = c;
        *out_ptr += 1;
        if *out_ptr >= self.text.current_len() {
            self.text.finish_current_segment();
            *out_ptr = 0;
        }
    }

    fn current_segment(&mut self) -> usize {
        let (bufs, recycler) = (&self.sc.io.bufs, &mut self.sc.io.recycler);
        self.text.get_current_segment(bufs, recycler);
        self.text.current_segment_size()
    }

    /// Port of `BasicStreamReader#readComment2`.
    fn read_comment2(&mut self) -> Res<()> {
        let mut out_ptr = self.current_segment();
        loop {
            let mut c = self.sc.next_char_from_current(SUFFIX_IN_COMMENT)?;
            if c < CHAR_SPACE {
                if c == ch(b'\n') {
                    self.sc.mark_lf();
                } else if c == ch(b'\r') {
                    if self.sc.skip_crlf(c)? {
                        self.put_before(&mut out_ptr, c);
                        c = ch(b'\n');
                    }
                } else if c != ch(b'\t') {
                    return Err(self.sc.invalid_space(i32::from(c)));
                }
            } else if c == ch(b'-') {
                c = self.sc.get_next_char_from_current(SUFFIX_IN_COMMENT)?;
                if c == ch(b'-') {
                    c = self.sc.get_next_char_from_current(SUFFIX_IN_COMMENT)?;
                    if c != ch(b'>') {
                        return Err(self.sc.parse_error(ERR_HYPHENS_IN_COMMENT));
                    }
                    break;
                }
                c = ch(b'-');
                self.sc.d.ptr -= 1;
            }
            self.put_before(&mut out_ptr, c);
        }
        self.text.set_current_length(out_ptr);
        Ok(())
    }

    /// Port of `BasicStreamReader#readPIPrimary`.
    fn read_pi_primary(&mut self) -> Res<i32> {
        let target = self.sc.parse_full_name(&mut self.st)?;
        self.sc.curr_name = Some(Rc::clone(&target));
        if target.is_empty() {
            return Err(self.sc.parse_error(ERR_WF_PI_MISSING_TARGET));
        }
        if target.eq_ignore_ascii_case("xml") {
            return Err(self
                .sc
                .parse_error(message_format(ERR_WF_PI_XML_TARGET, &[&target])));
        }
        let c = self.sc.next_char_from_current(SUFFIX_IN_PROC_INSTR)?;
        if c <= CHAR_SPACE {
            self.token_state = TOKEN_STARTED;
            self.skip_ws(c)?;
        } else {
            self.token_state = TOKEN_FULL_COALESCED;
            self.text.reset_with_empty();
            if c != ch(b'?')
                || self.sc.get_next_char_from_current(SUFFIX_IN_PROC_INSTR)? != ch(b'>')
            {
                return Err(self
                    .sc
                    .unexpected_char(i32::from(c), ERR_WF_PI_XML_MISSING_SPACE));
            }
        }
        Ok(PROCESSING_INSTRUCTION)
    }

    /// Port of `BasicStreamReader#readPI`.
    fn read_pi(&mut self) -> Res<()> {
        let mut ptr = self.sc.d.ptr;
        let start = ptr;
        let input_len = self.sc.d.len;
        'outer: while ptr < input_len {
            let mut c = self.sc.at(ptr);
            ptr += 1;
            if c < CHAR_SPACE {
                if c == ch(b'\n') {
                    self.sc.mark_lf_at(ptr);
                } else if c == ch(b'\r') {
                    if ptr < input_len {
                        if self.sc.at(ptr) == ch(b'\n') {
                            ptr += 1;
                        }
                        self.sc.mark_lf_at(ptr);
                    } else {
                        ptr -= 1;
                        break;
                    }
                } else if c != ch(b'\t') {
                    return Err(self.sc.invalid_space(i32::from(c)));
                }
            } else if c == ch(b'?') {
                loop {
                    if ptr >= input_len {
                        ptr -= 1;
                        break 'outer;
                    }
                    c = self.sc.at(ptr);
                    ptr += 1;
                    if c == ch(b'>') {
                        self.sc.d.ptr = ptr;
                        self.text
                            .reset_with_shared(self.sc.d.buf, start, ptr - start - 2);
                        return Ok(());
                    }
                    if c != ch(b'?') {
                        ptr -= 1;
                        break;
                    }
                }
            }
        }
        self.sc.d.ptr = ptr;
        let chars = self.sc.io.bufs.get(self.sc.d.buf)[start..ptr].to_vec();
        self.text.reset_with_copy(&chars, &mut self.sc.io.recycler);
        self.read_pi2()
    }

    /// Port of `BasicStreamReader#readPI2` (with Java's local input pointer).
    fn read_pi2(&mut self) -> Res<()> {
        let mut in_ptr = self.sc.d.ptr;
        let mut in_len = self.sc.d.len;
        let mut out_ptr = self.current_segment();
        loop {
            if in_ptr >= in_len {
                self.sc.load_more_from_current_err(SUFFIX_IN_PROC_INSTR)?;
                in_ptr = self.sc.d.ptr;
                in_len = self.sc.d.len;
            }
            let mut c = self.sc.at(in_ptr);
            in_ptr += 1;
            if c < CHAR_SPACE {
                if c == ch(b'\n') {
                    self.sc.mark_lf_at(in_ptr);
                } else if c == ch(b'\r') {
                    self.sc.d.ptr = in_ptr;
                    if self.sc.skip_crlf(c)? {
                        self.put_before(&mut out_ptr, c);
                        c = ch(b'\n');
                    }
                    in_ptr = self.sc.d.ptr;
                    in_len = self.sc.d.len;
                } else if c != ch(b'\t') {
                    return Err(self.sc.invalid_space(i32::from(c)));
                }
            } else if c == ch(b'?') {
                self.sc.d.ptr = in_ptr;
                loop {
                    c = self.sc.next_char_from_current(SUFFIX_IN_PROC_INSTR)?;
                    if c == ch(b'>') {
                        self.text.set_current_length(out_ptr);
                        return Ok(());
                    } else if c == ch(b'?') {
                        self.put_before(&mut out_ptr, c);
                    } else {
                        self.sc.d.ptr -= 1;
                        in_ptr = self.sc.d.ptr;
                        in_len = self.sc.d.len;
                        c = ch(b'?');
                        break;
                    }
                }
            }
            self.put_before(&mut out_ptr, c);
        }
    }

    /// Port of `BasicStreamReader#readCDataPrimary`: whether the whole section was read.
    fn read_cdata_primary(&mut self, mut c: u16) -> Res<bool> {
        let mut ptr = self.sc.d.ptr;
        let input_len = self.sc.d.len;
        let start = ptr - 1;
        loop {
            if c < CHAR_SPACE {
                if c == ch(b'\n') {
                    self.sc.mark_lf_at(ptr);
                } else if c == ch(b'\r') {
                    if ptr >= input_len {
                        ptr -= 1;
                        break;
                    }
                    if self.sc.at(ptr) == ch(b'\n') {
                        ptr += 1;
                    }
                    self.sc.mark_lf_at(ptr);
                } else if c != ch(b'\t') {
                    return Err(self.sc.invalid_space(i32::from(c)));
                }
            } else if c == ch(b']') {
                if ptr + 1 >= input_len {
                    ptr -= 1;
                    break;
                }
                if self.sc.at(ptr) == ch(b']') {
                    ptr += 1;
                    loop {
                        if ptr >= input_len {
                            ptr -= 2;
                            break;
                        }
                        c = self.sc.at(ptr);
                        ptr += 1;
                        if c == ch(b'>') {
                            self.sc.d.ptr = ptr;
                            let len = ptr - (start + 3);
                            self.text.reset_with_shared(self.sc.d.buf, start, len);
                            self.token_state = TOKEN_FULL_SINGLE;
                            return Ok(true);
                        }
                        if c != ch(b']') {
                            ptr -= 1;
                            break;
                        }
                    }
                }
            }
            if ptr >= input_len {
                break;
            }
            c = self.sc.at(ptr);
            ptr += 1;
        }
        self.sc.d.ptr = ptr;
        self.text
            .reset_with_shared(self.sc.d.buf, start, ptr - start);
        self.token_state = if self.text.size() < SHORTEST_TEXT_SEGMENT {
            TOKEN_STARTED
        } else {
            TOKEN_PARTIAL_SINGLE
        };
        Ok(false)
    }

    /// Port of `BasicStreamReader#readCDataSecondary`: whether the section ended. Like Java,
    /// it reads through a local copy of `mInputPtr` that is only written back at some points,
    /// which matters for the state an error leaves behind.
    fn read_cdata_secondary(&mut self, shortest_segment: usize) -> Res<bool> {
        let mut in_ptr = self.sc.d.ptr;
        let mut in_len = self.sc.d.len;
        let mut out_ptr = self.current_segment();
        loop {
            if in_ptr >= in_len {
                self.sc.load_more_err(&mut self.st, SUFFIX_IN_CDATA)?;
                in_ptr = self.sc.d.ptr;
                in_len = self.sc.d.len;
            }
            let mut c = self.sc.at(in_ptr);
            in_ptr += 1;
            if c < CHAR_SPACE {
                if c == ch(b'\n') {
                    self.sc.mark_lf_at(in_ptr);
                } else if c == ch(b'\r') {
                    self.sc.d.ptr = in_ptr;
                    if self.sc.skip_crlf(c)? {
                        self.put_after(&mut out_ptr, c);
                        c = ch(b'\n');
                    }
                    in_ptr = self.sc.d.ptr;
                    in_len = self.sc.d.len;
                } else if c != ch(b'\t') {
                    return Err(self.sc.invalid_space(i32::from(c)));
                }
            } else if c == ch(b']') {
                self.sc.d.ptr = in_ptr;
                if self.check_cdata_end(&mut out_ptr)? {
                    return Ok(true);
                }
                in_ptr = self.sc.d.ptr;
                in_len = self.sc.d.len;
                continue;
            }
            self.text.cur_mut()[out_ptr] = c;
            out_ptr += 1;
            if out_ptr >= self.text.current_len() {
                let len = self.text.current_len();
                self.text.set_current_length(len);
                if self.text.size() >= shortest_segment {
                    self.sc.d.ptr = in_ptr;
                    return Ok(false);
                }
                self.text.finish_current_segment();
                out_ptr = 0;
            }
        }
    }

    /// Port of `BasicStreamReader#checkCDataEnd`.
    fn check_cdata_end(&mut self, out_ptr: &mut usize) -> Res<bool> {
        let mut bracket_count = 0;
        let mut c;
        loop {
            bracket_count += 1;
            c = self.sc.next_char_from_current(SUFFIX_IN_CDATA)?;
            if c != ch(b']') {
                break;
            }
        }
        let is_match = bracket_count >= 2 && c == ch(b'>');
        if is_match {
            bracket_count -= 2;
        }
        while bracket_count > 0 {
            bracket_count -= 1;
            self.put_after(out_ptr, ch(b']'));
        }
        self.text.set_current_length(*out_ptr);
        if is_match {
            return Ok(true);
        }
        self.sc.d.ptr -= 1;
        // Java re-reads the current segment and its size after this call.
        *out_ptr = self.current_segment();
        Ok(false)
    }

    /// Port of `BasicStreamReader#readTextPrimary` (no LF normalisation or indentation
    /// detection): whether the text ended within the buffer.
    fn read_text_primary(&mut self, mut c: u16) -> Res<bool> {
        let mut ptr = self.sc.d.ptr;
        let start = ptr - 1;
        let input_len = self.sc.d.len;
        loop {
            if c < CHAR_FIRST_PURE_TEXT {
                if c == ch(b'<') {
                    ptr -= 1;
                    self.sc.d.ptr = ptr;
                    self.text
                        .reset_with_shared(self.sc.d.buf, start, ptr - start);
                    return Ok(true);
                }
                if c < CHAR_SPACE {
                    if c == ch(b'\n') {
                        self.sc.mark_lf_at(ptr);
                    } else if c == ch(b'\r') {
                        if ptr >= input_len {
                            ptr -= 1;
                            break;
                        }
                        if self.sc.at(ptr) == ch(b'\n') {
                            ptr += 1;
                        }
                        self.sc.mark_lf_at(ptr);
                    } else if c != ch(b'\t') {
                        self.sc.d.ptr = ptr;
                        self.text
                            .reset_with_shared(self.sc.d.buf, start, ptr - start - 1);
                        let defer = ptr - start > 1;
                        let e = self.sc.invalid_space(i32::from(c));
                        if !defer {
                            return Err(e);
                        }
                        self.pending_exception = Some(e);
                        return Ok(true);
                    }
                } else if c == ch(b'&') {
                    ptr -= 1;
                    break;
                } else if c == ch(b'>')
                    && ptr - start >= 3
                    && self.sc.at(ptr - 3) == ch(b']')
                    && self.sc.at(ptr - 2) == ch(b']')
                {
                    self.sc.d.ptr = ptr;
                    self.text
                        .reset_with_shared(self.sc.d.buf, start, ptr - start - 1);
                    self.pending_exception = Some(self.sc.parse_error(ERR_BRACKET_IN_TEXT));
                    return Ok(true);
                }
            }
            if ptr >= input_len {
                break;
            }
            c = self.sc.at(ptr);
            ptr += 1;
        }
        self.sc.d.ptr = ptr;
        self.text
            .reset_with_shared(self.sc.d.buf, start, ptr - start);
        Ok(false)
    }

    /// Port of `BasicStreamReader#readTextSecondary`: whether the text ended.
    fn read_text_secondary(&mut self, shortest_segment: usize, defer_errors: bool) -> Res<bool> {
        let mut out_ptr = self.current_segment();
        loop {
            if self.sc.d.ptr >= self.sc.d.len && !self.sc.load_more(&mut self.st)? {
                break;
            }
            let mut c = self.sc.take();
            if c < CHAR_FIRST_PURE_TEXT {
                if c < CHAR_SPACE {
                    if c == ch(b'\n') {
                        self.sc.mark_lf();
                    } else if c == ch(b'\r') {
                        if self.sc.skip_crlf(c)? {
                            self.put_after(&mut out_ptr, c);
                            c = ch(b'\n');
                        }
                    } else if c != ch(b'\t') {
                        self.text.set_current_length(out_ptr);
                        let e = self.sc.invalid_space(i32::from(c));
                        if !defer_errors {
                            return Err(e);
                        }
                        self.pending_exception = Some(e);
                        return Ok(true);
                    }
                } else if c == ch(b'<') {
                    self.sc.d.ptr -= 1;
                    break;
                } else if c == ch(b'&') {
                    c = self.sc.resolve_char_only_entity(&mut self.st, true)?;
                    if c == 0 {
                        self.sc.d.ptr -= 1;
                        break;
                    }
                } else if c == ch(b'>') {
                    let p = self.sc.d.ptr;
                    if p > 2 && self.sc.at(p - 3) == ch(b']') && self.sc.at(p - 2) == ch(b']') {
                        self.text.set_current_length(out_ptr);
                        let e = self.sc.parse_error(ERR_BRACKET_IN_TEXT);
                        if !defer_errors {
                            return Err(e);
                        }
                        self.pending_exception = Some(e);
                        return Ok(true);
                    }
                }
            }
            self.text.cur_mut()[out_ptr] = c;
            out_ptr += 1;
            if out_ptr >= self.text.current_len() {
                let len = self.text.current_len();
                self.text.set_current_length(len);
                if self.text.size() >= shortest_segment {
                    return Ok(false);
                }
                self.text.finish_current_segment();
                out_ptr = 0;
            }
        }
        self.text.set_current_length(out_ptr);
        Ok(true)
    }

    /// Port of `BasicStreamReader#readSpacePrimary` (in the tree).
    fn read_space_primary(&mut self, mut c: u16) -> Res<bool> {
        let mut ptr = self.sc.d.ptr;
        let input_len = self.sc.d.len;
        let start = ptr - 1;
        loop {
            if c > CHAR_SPACE {
                ptr -= 1;
                self.sc.d.ptr = ptr;
                self.text
                    .reset_with_shared(self.sc.d.buf, start, ptr - start);
                return Ok(true);
            }
            if c == ch(b'\n') {
                self.sc.mark_lf_at(ptr);
            } else if c == ch(b'\r') {
                if ptr >= self.sc.d.len {
                    ptr -= 1;
                    break;
                }
                if self.sc.at(ptr) == ch(b'\n') {
                    ptr += 1;
                }
                self.sc.mark_lf_at(ptr);
            } else if c != CHAR_SPACE && c != ch(b'\t') {
                return Err(self.sc.invalid_space(i32::from(c)));
            }
            if ptr >= input_len {
                break;
            }
            c = self.sc.at(ptr);
            ptr += 1;
        }
        self.sc.d.ptr = ptr;
        self.text
            .reset_with_shared(self.sc.d.buf, start, ptr - start);
        Ok(false)
    }

    /// Port of `BasicStreamReader#readSpaceSecondary`.
    fn read_space_secondary(&mut self) -> Res<()> {
        let mut out_ptr = self.current_segment();
        loop {
            if self.sc.d.ptr >= self.sc.d.len && !self.sc.load_more(&mut self.st)? {
                break;
            }
            let mut c = self.sc.at(self.sc.d.ptr);
            if c > CHAR_SPACE {
                break;
            }
            self.sc.d.ptr += 1;
            if c == ch(b'\n') {
                self.sc.mark_lf();
            } else if c == ch(b'\r') {
                if self.sc.skip_crlf(c)? {
                    self.put_after(&mut out_ptr, c);
                    c = ch(b'\n');
                }
            } else if c != CHAR_SPACE && c != ch(b'\t') {
                return Err(self.sc.invalid_space(i32::from(c)));
            }
            self.put_after(&mut out_ptr, c);
        }
        self.text.set_current_length(out_ptr);
        Ok(())
    }

    /// Port of `BasicStreamReader#skipWS`.
    fn skip_ws(&mut self, mut c: u16) -> Res<bool> {
        if c > CHAR_SPACE {
            return Ok(false);
        }
        loop {
            if c == ch(b'\n') || c == ch(b'\r') {
                self.sc.skip_crlf(c)?;
            } else if c != CHAR_SPACE && c != ch(b'\t') {
                return Err(self.sc.invalid_space(i32::from(c)));
            }
            if self.sc.d.ptr >= self.sc.d.len && !self.sc.load_more_from_current()? {
                return Ok(true);
            }
            c = self.sc.at(self.sc.d.ptr);
            if c > CHAR_SPACE {
                return Ok(true);
            }
            self.sc.d.ptr += 1;
        }
    }
}
