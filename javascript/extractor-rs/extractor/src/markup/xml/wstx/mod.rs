// Derived from Woodstox 3.2.4 (wstx-asl), Copyright (c) 2004- Tatu Saloranta, licensed under the
// Apache License, Version 2.0 (see the crate's NOTICE file).

//! A port of the parts of the Woodstox 3.2.4 `StAX` parser (`com.ctc.wstx`, Apache License 2.0)
//! that the CodeQL XML extractor's `StAXXmlPopulator` uses, with its configuration.
//!
//! The port keeps Woodstox's buffering (8000-character input buffers, text segments) and its
//! error behaviour, since the populator's error recovery depends on both.

pub mod chars;
pub mod dtd;
pub mod elem_stack;
pub mod error;
pub mod input;
pub mod io;
pub mod reader;
pub mod scanner;
pub mod text;
pub mod url;

pub use error::{Exc, Location};
pub use io::Recycler;
pub use reader::StreamReader;

/// `javax.xml.stream.XMLStreamConstants`.
pub mod events {
    pub const START_ELEMENT: i32 = 1;
    pub const END_ELEMENT: i32 = 2;
    pub const PROCESSING_INSTRUCTION: i32 = 3;
    pub const CHARACTERS: i32 = 4;
    pub const COMMENT: i32 = 5;
    pub const SPACE: i32 = 6;
    pub const START_DOCUMENT: i32 = 7;
    pub const END_DOCUMENT: i32 = 8;
    pub const ENTITY_REFERENCE: i32 = 9;
    pub const DTD: i32 = 11;
    pub const CDATA: i32 = 12;
}
