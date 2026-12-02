// Derived from Woodstox 3.2.4 (wstx-asl), Copyright (c) 2004- Tatu Saloranta, licensed under the
// Apache License, Version 2.0 (see the crate's NOTICE file): com.ctc.wstx.exc.*,
// com.ctc.wstx.io.WstxInputLocation, com.ctc.wstx.cfg.ErrorConsts and ParsingErrorMsgs.

//! Java exceptions and stream locations as seen by the XML populator.

use std::fmt;
use std::rc::Rc;

use codeql_js_java::exception::STACK_OVERFLOW;

/// Port of `com.ctc.wstx.io.WstxInputLocation`.
///
/// Public and system ids are always null for the populator's inputs (the document and the entities its resolver yields have no ids), so
/// locations always describe themselves as `{unknown-source}`. The locations of the inputs an
/// entity was expanded from (`mContext`) are kept as a flat list, outermost last.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Location {
    frame: Frame,
    context: Option<Rc<[Frame]>>,
    /// Building this location took deeper recursion than Java manages (see
    /// `input::MAX_LOCATION_DEPTH`): using it fails like Java's `StackOverflowError`.
    pub overflow: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Frame {
    char_offset: i32,
    row: i32,
    col: i32,
}

impl Frame {
    fn new(char_offset: i64, row: i32, col: i64) -> Self {
        // `(int) total`, then negative offsets become `Integer.MAX_VALUE`.
        let char_offset = char_offset as i32;
        Frame {
            char_offset: if char_offset < 0 {
                i32::MAX
            } else {
                char_offset
            },
            row,
            col: col as i32,
        }
    }
}

impl Location {
    /// Port of `WstxInputLocation(null, null, null, charOffset, row, col)`.
    pub fn new(char_offset: i64, row: i32, col: i64) -> Self {
        Location {
            frame: Frame::new(char_offset, row, col),
            context: None,
            overflow: false,
        }
    }

    /// A location within an expanded entity: `frames` are the locations of the inputs it was
    /// expanded from, innermost first, as `(total, row, col)`.
    pub fn with_context(char_offset: i64, row: i32, col: i64, frames: &[(i64, i32, i64)]) -> Self {
        let context: Rc<[Frame]> = frames
            .iter()
            .map(|&(t, r, c)| Frame::new(t, r, c))
            .collect();
        Location {
            frame: Frame::new(char_offset, row, col),
            context: (!context.is_empty()).then_some(context),
            overflow: false,
        }
    }

    pub fn character_offset(&self) -> i32 {
        self.frame.char_offset
    }

    pub fn line_number(&self) -> i32 {
        self.frame.row
    }

    pub fn column_number(&self) -> i32 {
        self.frame.col
    }

    /// `Err(StackOverflowError)` for a location Java could not have built.
    pub fn checked(self) -> Res<Location> {
        if self.overflow {
            Err(Exc::stack_overflow())
        } else {
            Ok(self)
        }
    }
}

/// Port of `WstxInputLocation#toString`.
impl fmt::Display for Location {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Frame { row, col, .. } = self.frame;
        write!(f, "[row,col {{unknown-source}}]: [{row},{col}]")?;
        for c in self.context.iter().flat_map(|c| c.iter()) {
            write!(
                f,
                "{LF} from [row,col {{unknown-source}}]: [{},{}]",
                c.row, c.col
            )?;
        }
        Ok(())
    }
}

/// `System.getProperty("line.separator")` (`StringUtil#getLF`).
pub const LF: &str = if cfg!(windows) { "\r\n" } else { "\n" };

/// The `javax.xml.stream.XMLStreamException` classes Woodstox throws.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StreamClass {
    /// `javax.xml.stream.XMLStreamException` itself.
    XmlStream,
    Wstx,
    Parsing,
    UnexpectedChar,
    Eof,
    Io,
    Validation,
}

impl StreamClass {
    fn simple_name(self) -> &'static str {
        match self {
            StreamClass::XmlStream => "XMLStreamException",
            StreamClass::Wstx => "WstxException",
            StreamClass::Parsing => "WstxParsingException",
            StreamClass::UnexpectedChar => "WstxUnexpectedCharException",
            StreamClass::Eof => "WstxEOFException",
            StreamClass::Io => "WstxIOException",
            StreamClass::Validation => "WstxValidationException",
        }
    }
}

/// A Java exception: an `XMLStreamException`, an `IOException` or an unchecked exception.
#[derive(Clone, Debug)]
pub enum Exc {
    Stream(Box<StreamExc>),
    Io(Box<IoExc>),
    /// A `RuntimeException` (or `Error`); `class` is the fully qualified class name.
    Runtime(Box<RuntimeExc>),
}

#[derive(Clone, Debug)]
pub struct StreamExc {
    pub class: StreamClass,
    msg: String,
    loc: Option<Location>,
    /// The `IOException` a `WstxIOException` wraps.
    cause: Option<IoExc>,
}

#[derive(Clone, Debug)]
pub struct IoExc {
    /// Simple class name, e.g. `CharConversionException`.
    pub class: &'static str,
    pub msg: String,
}

#[derive(Clone, Debug)]
pub struct RuntimeExc {
    pub class: &'static str,
    pub msg: Option<String>,
    /// Set for `WstxLazyException`, whose cause is an `XMLStreamException`.
    pub cause: Option<StreamExc>,
}

pub type Res<T> = Result<T, Exc>;

impl Exc {
    pub fn stream(class: StreamClass, msg: impl Into<String>, loc: Option<Location>) -> Exc {
        if loc.as_ref().is_some_and(|l| l.overflow) {
            return Exc::stack_overflow();
        }
        Exc::Stream(Box::new(StreamExc {
            class,
            msg: msg.into(),
            loc,
            cause: None,
        }))
    }

    /// `new WstxParsingException(msg, loc)`.
    pub fn parsing(msg: impl Into<String>, loc: Location) -> Exc {
        Exc::stream(StreamClass::Parsing, msg, Some(loc))
    }

    /// `new IOException(msg)` and its subclasses.
    pub fn io(class: &'static str, msg: impl Into<String>) -> Exc {
        Exc::Io(Box::new(IoExc {
            class,
            msg: msg.into(),
        }))
    }

    pub fn runtime(class: &'static str, msg: impl Into<String>) -> Exc {
        Exc::Runtime(Box::new(RuntimeExc {
            class,
            msg: Some(msg.into()),
            cause: None,
        }))
    }

    /// `new ArrayIndexOutOfBoundsException(...)` as thrown by an array access.
    pub fn index_out_of_bounds(index: i64, len: usize) -> Exc {
        Exc::runtime(
            "java.lang.ArrayIndexOutOfBoundsException",
            format!("Index {index} out of bounds for length {len}"),
        )
    }

    /// `java.lang.StackOverflowError`, for the recursion depths Java does not survive.
    pub fn stack_overflow() -> Exc {
        Exc::Runtime(Box::new(RuntimeExc {
            class: STACK_OVERFLOW,
            msg: None,
            cause: None,
        }))
    }

    /// Whether this is a `java.lang.Error`, which nothing in the XML extractor catches: it
    /// ends the extraction.
    pub fn is_fatal(&self) -> bool {
        matches!(self, Exc::Runtime(r) if matches!(r.class, "java.lang.Error" | STACK_OVERFLOW))
    }

    /// `new IllegalStateException(msg)`.
    pub fn illegal_state(msg: impl Into<String>) -> Exc {
        Exc::runtime("java.lang.IllegalStateException", msg)
    }

    /// Port of `ExceptionUtil#throwInternal`.
    pub fn internal(msg: &str) -> Exc {
        Exc::runtime(
            "java.lang.RuntimeException",
            format!("Internal error: {msg}"),
        )
    }

    /// Port of `StreamScanner#throwFromIOE` (`new WstxIOException(IOException)`); other
    /// exceptions pass through.
    #[must_use]
    pub fn wrap_io(self) -> Exc {
        match self {
            Exc::Io(io) => Exc::Stream(Box::new(StreamExc {
                class: StreamClass::Io,
                msg: io.msg.clone(),
                loc: None,
                cause: Some(*io),
            })),
            other => other,
        }
    }

    /// Port of `StreamScanner#throwLazyError`: `XMLStreamException`s become
    /// `WstxLazyException`s; `IOException`s become `RuntimeException("[was class X] msg")`.
    #[must_use]
    pub fn lazy(self) -> Exc {
        match self {
            Exc::Stream(s) => Exc::Runtime(Box::new(RuntimeExc {
                class: "com.ctc.wstx.exc.WstxLazyException",
                msg: Some(format!(
                    "[com.ctc.wstx.exc.WstxLazyException] {}",
                    s.message()
                )),
                cause: Some(*s),
            })),
            Exc::Io(io) => Exc::runtime(
                "java.lang.RuntimeException",
                format!("[was class java.io.{}] {}", io.class, io.msg),
            ),
            other @ Exc::Runtime(_) => other,
        }
    }

    pub fn is_stream(&self) -> bool {
        matches!(self, Exc::Stream(_))
    }

    /// `Throwable#getMessage`.
    pub fn message(&self) -> String {
        match self {
            Exc::Stream(s) => s.message(),
            Exc::Io(io) => io.msg.clone(),
            Exc::Runtime(r) => r.msg.clone().unwrap_or_default(),
        }
    }

    /// The fully qualified class name (`getClass().getName()`).
    pub fn class_name(&self) -> String {
        match self {
            Exc::Stream(s) => match s.class {
                StreamClass::XmlStream => "javax.xml.stream.XMLStreamException".to_owned(),
                c => format!("com.ctc.wstx.exc.{}", c.simple_name()),
            },
            Exc::Io(io) => format!("java.io.{}", io.class),
            Exc::Runtime(r) => r.class.to_owned(),
        }
    }

    /// The simple class name and message of the innermost cause (the exception itself if it
    /// has none), as `NestedError#buildMessage` reports it.
    pub fn eventual_cause(&self) -> (String, Option<String>) {
        match self {
            Exc::Stream(s) => match &s.cause {
                Some(io) => (io.class.to_owned(), Some(io.msg.clone())),
                None => (s.class.simple_name().to_owned(), Some(s.message())),
            },
            Exc::Io(io) => (io.class.to_owned(), Some(io.msg.clone())),
            Exc::Runtime(r) => {
                if let Some(s) = &r.cause {
                    Exc::Stream(Box::new(s.clone())).eventual_cause()
                } else {
                    let simple = r.class.rsplit('.').next().unwrap_or(r.class);
                    (simple.to_owned(), r.msg.clone())
                }
            }
        }
    }
}

impl StreamExc {
    /// Port of `WstxException#getMessage` (and `WstxValidationException#getMessage`).
    pub fn message(&self) -> String {
        match &self.loc {
            Some(loc) => format!("{}{LF} at {loc}", self.msg),
            None => self.msg.clone(),
        }
    }

    pub fn location(&self) -> Option<&Location> {
        self.loc.as_ref()
    }
}

/// `java.text.MessageFormat.format(pattern, args)` for string arguments: `{n}` is replaced by
/// argument `n`, text between single quotes is literal and `''` is a quote.
pub fn message_format(pattern: &str, args: &[&str]) -> String {
    let mut out = String::with_capacity(pattern.len() + 16);
    let mut chars = pattern.chars().peekable();
    let mut quoted = false;
    while let Some(c) = chars.next() {
        if c == '\'' {
            if chars.peek() == Some(&'\'') {
                chars.next();
                out.push('\'');
            } else {
                quoted = !quoted;
            }
        } else if c == '{' && !quoted {
            let mut index = String::new();
            for d in chars.by_ref() {
                if d == '}' {
                    break;
                }
                index.push(d);
            }
            if let Some(arg) = index.trim().parse::<usize>().ok().and_then(|i| args.get(i)) {
                out.push_str(arg);
            } else {
                out.push('{');
                out.push_str(&index);
                out.push('}');
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// A Java `char` in a message; an unpaired surrogate becomes `?`, as Java prints it.
pub fn jchar(c: u16) -> char {
    char::from_u32(u32::from(c)).unwrap_or('?')
}

/// A Java `String` in a log message; unpaired surrogates become `?`, as Java prints them (TRAP
/// strings have U+FFFD instead).
pub fn jstring(units: &[u16]) -> String {
    char::decode_utf16(units.iter().copied())
        .map(|c| c.unwrap_or('?'))
        .collect()
}

/// Port of `Character#isISOControl`.
pub fn is_iso_control(c: u32) -> bool {
    c <= 0x1F || (0x7F..=0x9F).contains(&c)
}

/// Port of `WstxInputData#getCharDesc`.
pub fn char_desc(c: u16) -> String {
    let i = u32::from(c);
    if is_iso_control(i) {
        format!("(CTRL-CHAR, code {i})")
    } else if i > 255 {
        format!("'{}' (code {i} / 0x{i:x})", jchar(c))
    } else {
        format!("'{}' (code {i})", jchar(c))
    }
}

// Port of com.ctc.wstx.cfg.ParsingErrorMsgs.
pub const SUFFIX_IN_ATTR_VALUE: &str = " in attribute value";
pub const SUFFIX_IN_DEF_ATTR_VALUE: &str = " in attribute default value";
pub const SUFFIX_IN_CDATA: &str = " in CDATA section";
pub const SUFFIX_IN_CLOSE_ELEMENT: &str = " in end tag";
pub const SUFFIX_IN_COMMENT: &str = " in comment";
pub const SUFFIX_IN_DTD: &str = " in DOCTYPE declaration";
pub const SUFFIX_IN_DTD_EXTERNAL: &str = " in external DTD subset";
pub const SUFFIX_IN_DTD_INTERNAL: &str = " in internal DTD subset";
pub const SUFFIX_IN_DOC: &str = " in main document content";
pub const SUFFIX_IN_ELEMENT: &str = " in start tag";
pub const SUFFIX_IN_ENTITY_REF: &str = " in entity reference";
pub const SUFFIX_IN_EPILOG: &str = " in epilog";
pub const SUFFIX_IN_PROC_INSTR: &str = " in processing instruction";
pub const SUFFIX_IN_PROLOG: &str = " in prolog";
pub const SUFFIX_IN_XML_DECL: &str = " in xml declaration";
pub const SUFFIX_EOF_EXP_NAME: &str = "; expected an identifier";

// Port of the com.ctc.wstx.cfg.ErrorConsts messages the reader uses.
pub const ERR_DTD_DUP: &str = "Duplicate DOCTYPE declaration";
pub const ERR_DTD_IN_EPILOG: &str = "Can not have DOCTYPE declaration in epilog";
pub const ERR_CDATA_IN_EPILOG: &str = " (CDATA not allowed in prolog/epilog)";
pub const ERR_HYPHENS_IN_COMMENT: &str = "String '--' not allowed in comment (missing '>'?)";
pub const ERR_BRACKET_IN_TEXT: &str =
    "String ']]>' not allowed in textual content, except as the end marker of CDATA section";
pub const ERR_WF_PI_MISSING_TARGET: &str = "Missing processing instruction target";
pub const ERR_WF_PI_XML_TARGET: &str = "Illegal processing instruction target (\"{0}\"); 'xml' (case insensitive) is reserved by the specs.";
pub const ERR_WF_PI_XML_MISSING_SPACE: &str = "excepted either space or \"?>\" after PI target";
pub const ERR_WF_ENTITY_EXT_DECLARED: &str = "Entity \"{0}\" declared externally, but referenced from a document declared 'standalone=\"yes\"'";
pub const ERR_NS_UNDECLARED: &str = "Undeclared namespace prefix \"{0}\"";
pub const ERR_NS_UNDECLARED_FOR_ATTR: &str =
    "Undeclared namespace prefix \"{0}\" (for attribute \"{1}\")";
pub const ERR_NS_REDECL_XML: &str = "Trying to redeclare prefix 'xml' from its default URI 'http://www.w3.org/XML/1998/namespace' to \"{0}\"";
pub const ERR_NS_REDECL_XMLNS: &str = "Trying to declare prefix 'xmlns' (illegal as per NS 1.1 #4)";
pub const ERR_NS_REDECL_XML_URI: &str = "Trying to bind URI 'http://www.w3.org/XML/1998/namespace to prefix \"{0}\" (can only bind to 'xml')";
pub const ERR_NS_REDECL_XMLNS_URI: &str = "Trying to bind URI 'http://www.w3.org/2000/xmlns/ to prefix \"{0}\" (can not be explicitly bound)";
pub const ERR_NS_EMPTY: &str = "Non-default namespace can not map to empty URI (as per Namespace 1.0 # 2) in XML 1.0 documents";
pub const ERR_DTD_MAINLEVEL_KEYWORD: &str =
    "; expected a keyword (ATTLIST, ELEMENT, ENTITY, NOTATION), comment, or conditional section";
pub const ERR_DTD_ATTR_TYPE: &str = "; expected one of type (CDATA, ID, IDREF, IDREFS, ENTITY, ENTITIES NOTATION, NMTOKEN or NMTOKENS)";
pub const ERR_DTD_DEFAULT_TYPE: &str = "; expected #REQUIRED, #IMPLIED or #FIXED";
pub const ERR_DTD_ELEM_REDEFD: &str =
    "Trying to redefine element \"{0}\" (originally defined at {1})";
pub const ERR_DTD_NOTATION_REDEFD: &str =
    "Trying to redefine notation \"{0}\" (originally defined at {1})";
pub const ERR_DTD_UNDECLARED_ENTITY: &str = "Undeclared {0} entity \"{1}\"";
pub const ERR_INTERNAL: &str = "Internal error";

/// Port of `ErrorConsts#tokenTypeDesc`.
pub fn token_type_desc(t: i32) -> String {
    use super::events::{
        CDATA, CHARACTERS, COMMENT, DTD, END_DOCUMENT, END_ELEMENT, ENTITY_REFERENCE,
        PROCESSING_INSTRUCTION, SPACE, START_DOCUMENT, START_ELEMENT,
    };
    match t {
        START_ELEMENT => "START_ELEMENT".into(),
        END_ELEMENT => "END_ELEMENT".into(),
        START_DOCUMENT => "START_DOCUMENT".into(),
        END_DOCUMENT => "END_DOCUMENT".into(),
        CHARACTERS => "CHARACTERS".into(),
        CDATA => "CDATA".into(),
        SPACE => "SPACE".into(),
        COMMENT => "COMMENT".into(),
        PROCESSING_INSTRUCTION => "PROCESSING_INSTRUCTION".into(),
        DTD => "DTD".into(),
        ENTITY_REFERENCE => "ENTITY_REFERENCE".into(),
        _ => format!("[{t}]"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn message_format_quotes() {
        assert_eq!(
            message_format(ERR_WF_PI_XML_TARGET, &["XmL"]),
            "Illegal processing instruction target (\"XmL\"); xml (case insensitive) is reserved by the specs."
        );
        assert_eq!(
            message_format(ERR_NS_REDECL_XML_URI, &["p"]),
            "Trying to bind URI http://www.w3.org/XML/1998/namespace to prefix \"{0}\" (can only bind to xml)"
        );
    }

    #[test]
    fn location_text() {
        let inner = Location::with_context(-1, 2, 6, &[(3, 1, 4)]);
        assert_eq!(inner.character_offset(), i32::MAX);
        assert_eq!(
            inner.to_string(),
            format!(
                "[row,col {{unknown-source}}]: [2,6]{LF} from [row,col {{unknown-source}}]: [1,4]"
            )
        );
    }
}
