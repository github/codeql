//! Port of `com.semmle.extractor.xml.StAXXmlPopulator` (semmle-code) with the parts of
//! `XmlTrapWriter` it uses: walks the Woodstox event stream and writes the XML facts.

use std::fmt::Write as _;
use std::path::Path;
use std::rc::Rc;

use codeql_js_trap::writer::escape_key;
use codeql_js_trap::{Label, TrapWriter};

use super::wstx::error::{Exc, jstring};
use super::wstx::events::{
    CDATA, CHARACTERS, COMMENT, DTD, END_DOCUMENT, END_ELEMENT, SPACE, START_DOCUMENT,
    START_ELEMENT,
};
use super::wstx::{Location, Recycler, StreamReader};

/// A warning the populator logs (`logger.warn("Parsing error in file {}: {}", ...)`).
pub type WarnSink<'a> = &'a mut dyn FnMut(String);

/// How extracting a file failed (the exception `StAXXmlPopulator#doit` throws).
#[derive(Debug)]
pub enum PopulateError {
    /// `ResourceError("Error reading file <path>", cause)`.
    Resource { message: String, cause: Exc },
    /// An unchecked exception from the parser (e.g. `WstxLazyException`).
    Runtime(Exc),
}

impl PopulateError {
    /// `e.getClass().toString() + ": " + e.getMessage()` as `SimpleExtractor` logs it.
    pub fn describe(&self) -> String {
        match self {
            PopulateError::Resource { message, cause } => {
                format!(
                    "class com.semmle.util.exception.ResourceError: {}",
                    nested_error_message(message, cause)
                )
            }
            PopulateError::Runtime(e) => format!("class {}: {}", e.class_name(), e.message()),
        }
    }
}

/// Port of `NestedError#buildMessage`.
pub(super) fn nested_error_message(message: &str, cause: &Exc) -> String {
    let (class, root_msg) = cause.eventual_cause();
    let mut banner = format!("eventual cause: {class}");
    if let Some(mut root) = root_msg {
        if let Some(p) = root.find('\n') {
            root = format!("{}...", &root[..p]);
        }
        let units: Vec<u16> = root.encode_utf16().collect();
        if units.len() > 100 {
            root = format!("{}...", jstring(&units[..80]));
        }
        let _ = write!(banner, " \"{root}\"");
    }
    if message.contains(&banner) {
        message.to_owned()
    } else {
        format!("{message}\n({banner})")
    }
}

/// Port of `StAXXmlPopulator.XMLCharacterSet`.
#[derive(Default)]
struct CharSet {
    start: Option<Location>,
    end: Option<Location>,
    /// `StringBuffer`: UTF-16, since consecutive events can split a surrogate pair.
    buf: Vec<u16>,
    is_cdata: bool,
}

/// Port of `StAXXmlPopulator.XMLCharacterSets`.
struct CharSets {
    sets: Vec<CharSet>,
    is_new: bool,
}

impl CharSets {
    fn new() -> Self {
        let mut sets = CharSets {
            sets: Vec::new(),
            is_new: false,
        };
        sets.start_new();
        sets
    }

    fn start_new(&mut self) {
        if !self.is_new {
            self.sets.push(CharSet::default());
            self.is_new = true;
        }
    }

    fn current(&mut self) -> &mut CharSet {
        let last = self.sets.len() - 1;
        &mut self.sets[last]
    }

    fn append(&mut self, s: &[u16], start: Location, end: Location, is_cdata: bool) {
        let cur = self.current();
        cur.buf.extend_from_slice(s);
        if cur.start.is_none() {
            cur.start = Some(start);
        }
        cur.end = Some(end);
        cur.is_cdata = is_cdata;
        self.is_new = false;
    }
}

/// Port of `StAXXmlPopulator.XMLElement`.
struct XmlElement {
    element_id: Label,
    attributes: Option<Vec<Label>>,
    start: Location,
    end: Option<Location>,
    name: Option<Rc<str>>,
    element_index: i32,
    characters: CharSets,
}

impl XmlElement {
    fn new(
        element_id: Label,
        attributes: Option<Vec<Label>>,
        start: Location,
        name: Option<Rc<str>>,
    ) -> Self {
        XmlElement {
            element_id,
            attributes,
            start,
            end: None,
            name,
            element_index: 0,
            characters: CharSets::new(),
        }
    }
}

/// Fast-forwards `parse`'s retries of a failing read.
///
/// Java retries `next()` while the reader's location moves. A decoding error after the first
/// input chunk moves it by the previous chunk's length on every attempt (`loadMore` counts the
/// chunk as processed before the read fails) until the `int` character offset overflows: about
/// 2^31 / 8000 attempts for a full chunk, but hours for short chunks. Once the same error has
/// shifted the location by the same amount `STREAK` times, the remaining attempts before the
/// overflow are applied at once, leaving the reader where Java's retries leave it.
#[derive(Default)]
struct RetryShift {
    msg: String,
    delta: i32,
    streak: u32,
}

impl RetryShift {
    const STREAK: u32 = 16;

    fn observe(&mut self, parser: &mut StreamReader, msg: &str, last: i32, new: i32) {
        let delta = new.wrapping_sub(last);
        if delta <= 0 || delta != self.delta || msg != self.msg {
            *self = RetryShift {
                msg: msg.to_owned(),
                delta,
                streak: 0,
            };
            return;
        }
        self.streak += 1;
        if self.streak == Self::STREAK {
            // Stop two attempts short of the overflow and let the loop finish as Java does.
            let attempts = (i32::MAX - new) / delta - 2;
            if attempts > 0 {
                parser.skip_failed_loads(i64::from(attempts) * i64::from(delta));
            }
        }
    }
}

/// Port of `StAXXmlPopulator`.
pub struct Populator<'a> {
    /// The canonical file (`inputPath`).
    file: &'a Path,
    tw: &'a mut TrapWriter,
    warn: WarnSink<'a>,
    file_id: Label,
    stack: Vec<XmlElement>,
    deferred_end_elems: i32,
    last_parsed_event: i32,
}

/// Port of `XmlTrapWriter#insertXMLFile`.
fn insert_xml_file(tw: &mut TrapWriter, file: &Path) -> Label {
    let file_id = tw.populate_file(file);
    let loc = tw.global_id(&format!("loc,{{{file_id}}},0,0"));
    tw.add_tuple(
        "locations_default",
        &[
            loc.into(),
            file_id.into(),
            0.into(),
            0.into(),
            0.into(),
            0.into(),
        ],
    );
    tw.add_tuple("xmllocations", &[file_id.into(), loc.into()]);
    file_id
}

/// `\s*` in a Java regex: only ASCII white space.
fn is_java_ws(s: &[u16]) -> bool {
    s.iter()
        .all(|&c| matches!(c, 0x20 | 0x09 | 0x0A | 0x0B | 0x0C | 0x0D))
}

fn lines_between(start: &Location, end: &Location) -> i32 {
    end.line_number() - start.line_number() + 1
}

fn pop_or_zero(stack: &mut Vec<i32>) -> i32 {
    stack.pop().unwrap_or(0)
}

impl<'a> Populator<'a> {
    /// Writes the file's facts (Java does that at `START_DOCUMENT`, the first event, after
    /// creating the reader; if that fails, the TRAP file is deleted either way).
    pub fn new(file: &'a Path, tw: &'a mut TrapWriter, warn: WarnSink<'a>) -> Self {
        let file_id = insert_xml_file(tw, file);
        Populator {
            file,
            tw,
            warn,
            file_id,
            stack: Vec::new(),
            deferred_end_elems: 0,
            last_parsed_event: END_DOCUMENT,
        }
    }

    fn resource_error(&self, cause: Exc) -> PopulateError {
        PopulateError::Resource {
            message: format!("Error reading file {}", self.file.display()),
            cause,
        }
    }

    /// Port of `StAXXmlPopulator#doit`. Returns the buffer recycler for the next file.
    pub fn doit(
        &mut self,
        bytes: Rc<[u8]>,
        recycler: Recycler,
    ) -> (Result<(), PopulateError>, Recycler) {
        let mut parser = match StreamReader::new(bytes, recycler) {
            Ok(p) => p,
            Err((e, recycler)) => return (Err(self.resource_error(e)), recycler),
        };
        let result = self.run(&mut parser);
        (result, parser.into_recycler())
    }

    fn file_id(&self) -> Label {
        self.file_id
    }

    #[allow(clippy::too_many_lines)] // a port of one Java method
    fn run(&mut self, parser: &mut StreamReader) -> Result<(), PopulateError> {
        let mut event = parser.event_type();
        let mut start_location = parser.location().map_err(PopulateError::Runtime)?;
        let mut last_line = 0;
        let mut comment_lines: Vec<i32> = Vec::new();
        loop {
            let next_event;
            let end_location;
            let mut stop = false;
            match event {
                DTD => {
                    let root = parser.dtd_root_name().unwrap_or_default();
                    let public_id = parser.dtd_public_id().unwrap_or("").to_owned();
                    let system_id = parser.dtd_system_id().unwrap_or("").to_owned();
                    let file = self.file_id();
                    let dtd_id = self.tw.fresh_label();
                    self.tw.add_tuple(
                        "xmlDTDs",
                        &[
                            dtd_id.into(),
                            (&root).into(),
                            (&public_id).into(),
                            (&system_id).into(),
                            file.into(),
                        ],
                    );
                    next_event = self.parse(parser)?;
                    end_location = parser.location().map_err(PopulateError::Runtime)?;
                    self.insert_location(dtd_id, &start_location, &end_location);
                    let lines = lines_between(&start_location, &end_location);
                    self.insert_numlines(dtd_id, lines, lines, 0);
                }
                START_DOCUMENT => {
                    comment_lines.push(0);
                    let file_id = self.file_id;
                    self.stack.clear();
                    self.stack
                        .push(XmlElement::new(file_id, None, start_location.clone(), None));
                    next_event = self.parse(parser)?;
                    end_location = parser.location().map_err(PopulateError::Runtime)?;
                    // `element` is the document entry pushed above.
                    if let Some(doc) = self.stack.first_mut() {
                        doc.end = Some(end_location.clone());
                    }
                }
                END_DOCUMENT => {
                    let encoding = parser.encoding().unwrap_or("").to_owned();
                    let element = self.stack.pop();
                    next_event = event;
                    end_location = start_location.clone();
                    stop = true;
                    if let Some(element) = element {
                        self.populate_characters(&element);
                    }
                    let file = self.file_id();
                    self.tw
                        .add_tuple("xmlEncoding", &[file.into(), (&encoding).into()]);
                    let comments = pop_or_zero(&mut comment_lines);
                    self.insert_numlines(file, last_line, last_line, comments);
                }
                START_ELEMENT => {
                    comment_lines.push(0);
                    let file = self.file_id();
                    let mut attributes = Vec::new();
                    let ns_count = parser.namespace_count().map_err(PopulateError::Runtime)?;
                    for i in 0..ns_count {
                        let (prefix, uri) = parser.namespace(i).map_err(PopulateError::Runtime)?;
                        let prefix = prefix.map_or_default(|p| p.to_string());
                        let ns_id = self.namespace_id(&uri);
                        self.tw.add_tuple(
                            "xmlNs",
                            &[ns_id.into(), (&prefix).into(), (&uri).into(), file.into()],
                        );
                        attributes.push(ns_id);
                    }
                    let name = parser.local_name().map_err(PopulateError::Runtime)?;
                    let element_id = self.tw.fresh_label();
                    let Some(parent) = self.stack.last_mut() else {
                        return Err(PopulateError::Runtime(Exc::runtime(
                            "java.util.EmptyStackException",
                            "",
                        )));
                    };
                    parent.characters.start_new();
                    let (parent_id, parent_index) = (parent.element_id, parent.element_index);
                    self.tw.add_tuple(
                        "xmlElements",
                        &[
                            element_id.into(),
                            (&*name).into(),
                            parent_id.into(),
                            parent_index.into(),
                            file.into(),
                        ],
                    );
                    let ns_uri = parser
                        .name_namespace_uri()
                        .map_err(PopulateError::Runtime)?;
                    if !ns_uri.is_empty() {
                        let ns_id = self.namespace_id(&ns_uri);
                        self.tw
                            .add_tuple("xmlHasNs", &[element_id.into(), ns_id.into(), file.into()]);
                    }
                    if let Some(parent) = self.stack.last_mut() {
                        parent.element_index += 1;
                    }
                    let attr_count = parser.attribute_count().map_err(PopulateError::Runtime)?;
                    for i in 0..attr_count {
                        let (local, value, ns) =
                            parser.attribute(i).map_err(PopulateError::Runtime)?;
                        let attr_id = self.tw.fresh_label();
                        self.tw.add_tuple(
                            "xmlAttrs",
                            &[
                                attr_id.into(),
                                element_id.into(),
                                (&*local).into(),
                                (&value).into(),
                                i.into(),
                                file.into(),
                            ],
                        );
                        attributes.push(attr_id);
                        if !ns.is_empty() {
                            let ns_id = self.namespace_id(&ns);
                            self.tw.add_tuple(
                                "xmlHasNs",
                                &[attr_id.into(), ns_id.into(), file.into()],
                            );
                        }
                    }
                    self.stack.push(XmlElement::new(
                        element_id,
                        Some(attributes),
                        start_location.clone(),
                        Some(name),
                    ));
                    next_event = self.parse(parser)?;
                    end_location = parser.location().map_err(PopulateError::Runtime)?;
                    if let Some(elem) = self.stack.last_mut() {
                        elem.end = Some(end_location.clone());
                    }
                }
                END_ELEMENT => {
                    let Some(element) = self.stack.pop() else {
                        return Err(PopulateError::Runtime(Exc::runtime(
                            "java.util.EmptyStackException",
                            "",
                        )));
                    };
                    self.populate_characters(&element);
                    next_event = self.parse(parser)?;
                    let mut end = parser.location().map_err(PopulateError::Runtime)?;
                    start_location = element.start.clone();
                    self.insert_location(element.element_id, &start_location, &end);
                    let child_comment_lines = pop_or_zero(&mut comment_lines);
                    let parent_comment_lines = pop_or_zero(&mut comment_lines);
                    let total = child_comment_lines + parent_comment_lines;
                    let code_lines = lines_between(&element.start, &end);
                    self.insert_numlines(element.element_id, code_lines, code_lines, total);
                    comment_lines.push(total);
                    if let Some(attributes) = &element.attributes {
                        if let Some(elem_end) = &element.end
                            && element.start.character_offset() != elem_end.character_offset()
                        {
                            end = elem_end.clone();
                        }
                        for &attr in attributes {
                            self.insert_location(attr, &start_location, &end);
                        }
                    }
                    end_location = end;
                }
                CDATA | CHARACTERS | SPACE => {
                    let is_cdata = event == CDATA;
                    let Some(element) = self.stack.last_mut() else {
                        return Err(PopulateError::Runtime(Exc::runtime(
                            "java.util.EmptyStackException",
                            "",
                        )));
                    };
                    if is_cdata ^ element.characters.current().is_cdata {
                        element.characters.start_new();
                    }
                    let characters = parser.text().map_err(PopulateError::Runtime)?;
                    start_location = parser.location().map_err(PopulateError::Runtime)?;
                    next_event = self.parse(parser)?;
                    end_location = parser.location().map_err(PopulateError::Runtime)?;
                    if let Some(element) = self.stack.last_mut() {
                        element.characters.append(
                            &characters,
                            start_location.clone(),
                            end_location.clone(),
                            is_cdata,
                        );
                    }
                }
                COMMENT => {
                    let Some(element) = self.stack.last_mut() else {
                        return Err(PopulateError::Runtime(Exc::runtime(
                            "java.util.EmptyStackException",
                            "",
                        )));
                    };
                    element.characters.start_new();
                    let element_id = element.element_id;
                    let text =
                        String::from_utf16_lossy(&parser.text().map_err(PopulateError::Runtime)?);
                    let file = self.file_id();
                    let comment_id = self.tw.fresh_label();
                    self.tw.add_tuple(
                        "xmlComments",
                        &[
                            comment_id.into(),
                            (&text).into(),
                            element_id.into(),
                            file.into(),
                        ],
                    );
                    start_location = parser.location().map_err(PopulateError::Runtime)?;
                    next_event = self.parse(parser)?;
                    end_location = parser.location().map_err(PopulateError::Runtime)?;
                    let lines = lines_between(&start_location, &end_location);
                    let prev = pop_or_zero(&mut comment_lines);
                    comment_lines.push(prev + lines);
                    self.insert_location(comment_id, &start_location, &end_location);
                    self.insert_numlines(comment_id, lines, 0, lines);
                }
                _ => {
                    next_event = self.parse(parser)?;
                    end_location = parser.location().map_err(PopulateError::Runtime)?;
                }
            }
            last_line = last_line.max(end_location.line_number());
            start_location = end_location;
            event = next_event;
            if stop {
                break;
            }
        }
        parser.close();
        Ok(())
    }

    /// Port of `XmlTrapWriter#getNamespaceID`.
    fn namespace_id(&mut self, uri: &str) -> Label {
        self.tw
            .global_id(&format!("{};xmlnamespace", escape_key(uri)))
    }

    fn insert_location(&mut self, node: Label, start: &Location, end: &Location) {
        let file = self.file_id();
        crate::markup::xml_trap::insert_location(
            self.tw,
            node,
            file,
            start.line_number(),
            start.column_number(),
            end.line_number(),
            end.column_number(),
        );
    }

    fn insert_numlines(&mut self, node: Label, lines: i32, code: i32, comment: i32) {
        self.tw.add_tuple(
            "numlines",
            &[node.into(), lines.into(), code.into(), comment.into()],
        );
    }

    /// Port of `StAXXmlPopulator#populateCharacters`.
    fn populate_characters(&mut self, element: &XmlElement) {
        let file = self.file_id();
        let mut i = 0;
        for set in &element.characters.sets {
            if is_java_ws(&set.buf) {
                continue;
            }
            let id = crate::markup::xml_trap::insert_characters(
                self.tw,
                &String::from_utf16_lossy(&set.buf),
                element.element_id,
                i,
                set.is_cdata,
                file,
            );
            if let (Some(start), Some(end)) = (&set.start, &set.end) {
                self.insert_location(id, start, end);
            }
            i += 1;
        }
    }

    /// Port of `StAXXmlPopulator#handleUnexpectedCloseTag`.
    fn handle_unexpected_close_tag(
        &mut self,
        parser: &mut StreamReader,
        msg: &str,
    ) -> Result<bool, PopulateError> {
        let Some(tag) = unexpected_close_tag(msg) else {
            return Ok(false);
        };
        for i in (0..self.stack.len()).rev() {
            if self.stack[i].name.as_deref() == Some(tag) {
                let mut pops = (self.stack.len() - i) as i32;
                self.deferred_end_elems = pops;
                if self.last_parsed_event == END_ELEMENT {
                    pops -= 1;
                }
                while pops > 0 && !parser.elem_stack_is_empty() {
                    let name = parser
                        .elem_stack_local_name()
                        .map_err(PopulateError::Runtime)?;
                    match parser.elem_stack_pop() {
                        Ok(_) => {}
                        // Java ignores the `XMLStreamException`s of this recovery.
                        Err(e) if e.is_stream() => break,
                        Err(e) => return Err(PopulateError::Runtime(e)),
                    }
                    if *name == *tag {
                        break;
                    }
                    pops -= 1;
                }
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Port of `StAXXmlPopulator#parse`.
    fn parse(&mut self, parser: &mut StreamReader) -> Result<i32, PopulateError> {
        if self.deferred_end_elems > 0 {
            self.deferred_end_elems -= 1;
            return Ok(END_ELEMENT);
        }
        let mut next_event = END_DOCUMENT;
        let mut recovering = false;
        let mut retry = RetryShift::default();
        loop {
            let last_location = parser.location().map_err(PopulateError::Runtime)?;
            if recovering && self.last_parsed_event == END_ELEMENT {
                parser.elem_stack_push_dummy();
            }
            match parser.next() {
                Ok(e) => {
                    next_event = e;
                    break;
                }
                Err(Exc::Stream(e)) => {
                    if e.class == super::wstx::error::StreamClass::Eof {
                        next_event = END_DOCUMENT;
                        break;
                    }
                    let msg = e.message();
                    if !recovering {
                        (self.warn)(format!(
                            "Parsing error in file {}: {msg}",
                            self.file.display()
                        ));
                    }
                    if self.handle_unexpected_close_tag(parser, &msg)? {
                        self.deferred_end_elems -= 1;
                        return Ok(END_ELEMENT);
                    }
                    recovering = true;
                    let new_location = parser.location().map_err(PopulateError::Runtime)?;
                    let (last, new) = (
                        last_location.character_offset(),
                        new_location.character_offset(),
                    );
                    if new == last {
                        break;
                    }
                    if self.last_parsed_event != END_ELEMENT {
                        retry.observe(parser, &msg, last, new);
                    }
                }
                Err(e) => return Err(PopulateError::Runtime(e)),
            }
        }
        self.last_parsed_event = next_event;
        Ok(next_event)
    }
}

/// The tag name of `Unexpected close tag </(.*)>; expected </` (`Matcher#find`, greedy).
fn unexpected_close_tag(msg: &str) -> Option<&str> {
    const START: &str = "Unexpected close tag </";
    const END: &str = ">; expected </";
    let start = msg.find(START)? + START.len();
    // `.` does not match line terminators, so the match stays on the first line.
    let line_end = msg[start..]
        .find(['\n', '\r', '\u{85}', '\u{2028}', '\u{2029}'])
        .map_or(msg.len(), |i| start + i);
    let end = msg[start..line_end].rfind(END)? + start;
    Some(&msg[start..end])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn close_tag_regex() {
        assert_eq!(
            unexpected_close_tag(
                "Unexpected close tag </y>; expected </x>.\n at [row,col {unknown-source}]: [2,6]"
            ),
            Some("y")
        );
        assert_eq!(unexpected_close_tag("Unbalanced close tag </y>"), None);
    }

    #[test]
    fn nested_messages() {
        let cause = Exc::io(
            "CharConversionException",
            "Invalid UTF-8 start byte 0xff (at char #4, byte #-1)",
        )
        .wrap_io();
        assert_eq!(
            nested_error_message("Error reading file /a.xml", &cause),
            "Error reading file /a.xml\n(eventual cause: CharConversionException \"Invalid UTF-8 start byte 0xff (at char #4, byte #-1)\")"
        );
    }
}
