// Derived from Woodstox 3.2.4 (wstx-asl), Copyright (c) 2004- Tatu Saloranta, licensed under the
// Apache License, Version 2.0 (see the crate's NOTICE file): com.ctc.wstx.io.{WstxInputData,
// WstxInputSource, BaseInputSource, ReaderSource, BranchingReaderSource, CharArraySource,
// InputSourceFactory, DefaultInputResolver}.

//! Input sources (the document and expanded entities) and their character buffers.
//!
//! Java shares `char[]` buffers between sources, scanners and text buffers by reference, and
//! compares sources by identity; here buffers and sources live in arenas indexed by [`BufId`] and
//! [`SourceId`]. Ids are never reused, so identity comparisons stay meaningful.

use std::rc::Rc;

use super::error::{Exc, Location, Res};
use super::io::{ByteStream, INPUT_BUFFER_LENGTH, Reader, Recycler, StreamBootstrapper};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BufId(usize);

/// The `char[]` buffers of the current file.
#[derive(Default)]
pub struct Bufs(Vec<Vec<u16>>);

impl Bufs {
    pub fn add(&mut self, buf: Vec<u16>) -> BufId {
        self.0.push(buf);
        BufId(self.0.len() - 1)
    }

    pub fn get(&self, id: BufId) -> &[u16] {
        &self.0[id.0]
    }

    pub fn get_mut(&mut self, id: BufId) -> &mut [u16] {
        &mut self.0[id.0]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SourceId(usize);

/// Port of `WstxInputData`: the buffer state a scanner reads from.
#[derive(Clone, Copy, Debug)]
pub struct InputData {
    pub xml11: bool,
    pub buf: BufId,
    pub ptr: usize,
    pub len: usize,
    pub processed: i64,
    pub row: i32,
    pub row_start: i64,
}

impl InputData {
    pub fn new(buf: BufId) -> Self {
        InputData {
            xml11: false,
            buf,
            ptr: 0,
            len: 0,
            processed: 0,
            row: 1,
            row_start: 0,
        }
    }

    /// Port of `WstxInputData#copyBufferStateFrom` (`mXml11` is not copied).
    pub fn copy_buffer_state_from(&mut self, src: &InputData) {
        self.buf = src.buf;
        self.ptr = src.ptr;
        self.len = src.len;
        self.processed = src.processed;
        self.row = src.row;
        self.row_start = src.row_start;
    }
}

enum Kind {
    /// `ReaderSource` (or `BranchingReaderSource`, whose branching the populator never uses).
    Reader {
        reader: Option<Reader>,
        input_processed: i64,
        input_row: i32,
        input_row_start: i64,
    },
    /// `CharArraySource`: an internal entity's replacement text.
    CharArray {
        offset: usize,
        content_start: Location,
    },
}

/// Port of `WstxInputSource`/`BaseInputSource`.
struct Source {
    parent: Option<SourceId>,
    from_entity: Option<Rc<str>>,
    scope_id: i32,
    /// `mBuffer`, `None` once closed.
    buffer: Option<BufId>,
    input_len: usize,
    saved_processed: i64,
    saved_row: i32,
    saved_row_start: i64,
    saved_ptr: usize,
    kind: Kind,
}

/// The buffers, sources and recycler shared by the document reader and its DTD reader.
#[derive(Default)]
pub struct Inputs {
    pub bufs: Bufs,
    sources: Vec<Source>,
    pub recycler: Recycler,
}

impl Inputs {
    pub fn new(recycler: Recycler) -> Self {
        Inputs {
            bufs: Bufs::default(),
            sources: Vec::new(),
            recycler,
        }
    }

    fn src(&self, id: SourceId) -> &Source {
        &self.sources[id.0]
    }

    fn src_mut(&mut self, id: SourceId) -> &mut Source {
        &mut self.sources[id.0]
    }

    /// Port of `new ReaderSource(...)` plus `setInputOffsets(bs...)`
    /// (`InputSourceFactory#constructDocumentSource`/`#constructEntitySource`).
    pub fn add_reader_source(
        &mut self,
        parent: Option<SourceId>,
        from_entity: Option<Rc<str>>,
        reader: Reader,
        bs: &StreamBootstrapper,
    ) -> SourceId {
        let buf = self.recycler.alloc_full_c(INPUT_BUFFER_LENGTH);
        let buffer = self.bufs.add(buf);
        self.sources.push(Source {
            parent,
            from_entity,
            scope_id: 0,
            buffer: Some(buffer),
            input_len: 0,
            saved_processed: 0,
            saved_row: 1,
            saved_row_start: 0,
            saved_ptr: 0,
            kind: Kind::Reader {
                reader: Some(reader),
                input_processed: bs.input_total(),
                input_row: bs.input_row,
                input_row_start: -bs.input_column(),
            },
        });
        SourceId(self.sources.len() - 1)
    }

    /// Port of `InputSourceFactory#constructCharArraySource`.
    pub fn add_char_array_source(
        &mut self,
        parent: SourceId,
        from_entity: Rc<str>,
        buf: BufId,
        len: usize,
        content_start: Location,
    ) -> SourceId {
        self.sources.push(Source {
            parent: Some(parent),
            from_entity: Some(from_entity),
            scope_id: 0,
            buffer: Some(buf),
            input_len: len,
            saved_processed: 0,
            saved_row: 1,
            saved_row_start: 0,
            saved_ptr: 0,
            kind: Kind::CharArray {
                offset: 0,
                content_start,
            },
        });
        SourceId(self.sources.len() - 1)
    }

    /// Port of `DefaultInputResolver#resolveEntity` with the populator's
    /// `NonResolvingXMLResolver`: every external entity (and the external DTD subset) reads as
    /// an empty stream (`sourceFromIS` of an empty `ByteArrayInputStream`).
    pub fn add_empty_external_source(
        &mut self,
        parent: SourceId,
        entity: Option<Rc<str>>,
        xml_version: i32,
    ) -> Res<SourceId> {
        let mut bs = StreamBootstrapper::new(ByteStream::empty());
        let reader = bs.bootstrap_input(&mut self.recycler, false, xml_version)?;
        Ok(self.add_reader_source(Some(parent), entity, reader, &bs))
    }

    /// The buffer a source reads into (its `mBuffer`).
    pub fn buffer_of(&self, id: SourceId) -> Option<BufId> {
        self.src(id).buffer
    }

    pub fn parent(&self, id: SourceId) -> Option<SourceId> {
        self.src(id).parent
    }

    pub fn scope_id(&self, id: SourceId) -> i32 {
        self.src(id).scope_id
    }

    pub fn entity_id(&self, id: SourceId) -> Option<Rc<str>> {
        self.src(id).from_entity.clone()
    }

    pub fn from_internal_entity(&self, id: SourceId) -> bool {
        matches!(self.src(id).kind, Kind::CharArray { .. })
    }

    /// Port of `WstxInputSource#isOrIsExpandedFrom` (entity names are interned in Java).
    pub fn is_or_is_expanded_from(&self, id: SourceId, entity: &str) -> bool {
        let mut curr = Some(id);
        while let Some(c) = curr {
            if self.src(c).from_entity.as_deref() == Some(entity) {
                return true;
            }
            curr = self.src(c).parent;
        }
        false
    }

    /// Port of `WstxInputSource#initInputLocation`.
    pub fn init_input_location(&mut self, id: SourceId, data: &mut InputData, scope_id: i32) {
        let s = self.src_mut(id);
        s.scope_id = scope_id;
        match &s.kind {
            Kind::Reader {
                input_processed,
                input_row,
                input_row_start,
                ..
            } => {
                data.processed = *input_processed;
                data.row = *input_row;
                data.row_start = *input_row_start;
            }
            Kind::CharArray { content_start, .. } => {
                data.processed = i64::from(content_start.character_offset());
                data.row = content_start.line_number();
                data.row_start = -i64::from(content_start.column_number()) + 1;
            }
        }
    }

    /// Port of `ReaderSource#readInto`/`CharArraySource#readInto`.
    pub fn read_into(&mut self, id: SourceId, data: &mut InputData) -> Res<i32> {
        let Inputs {
            bufs,
            sources,
            recycler,
        } = self;
        let s = &mut sources[id.0];
        let Some(buffer) = s.buffer else {
            return Ok(-1);
        };
        match &mut s.kind {
            Kind::Reader { reader, .. } => {
                let Some(r) = reader.as_mut() else {
                    return Ok(-1);
                };
                let buf = bufs.get_mut(buffer);
                let cap = buf.len();
                let count = r.read(buf, 0, cap);
                if let Some(freed) = r.take_freed() {
                    recycler.free_full_b(freed);
                }
                let count = count?;
                if count < 1 {
                    s.input_len = 0;
                    data.ptr = 0;
                    data.len = 0;
                    if count == 0 {
                        return Err(Exc::io(
                            "IOException",
                            format!(
                                "Reader returned 0 characters, even when asked to read up to {cap}"
                            ),
                        ));
                    }
                    return Ok(-1);
                }
                data.buf = buffer;
                data.ptr = 0;
                s.input_len = count as usize;
                data.len = count as usize;
                Ok(count)
            }
            Kind::CharArray { offset, .. } => {
                let len = s.input_len as i64 - *offset as i64;
                if len < 1 {
                    return Ok(-1);
                }
                data.buf = buffer;
                data.ptr = *offset;
                data.len = s.input_len;
                *offset = s.input_len;
                Ok(len as i32)
            }
        }
    }

    /// Port of `ReaderSource#readMore`/`CharArraySource#readMore`.
    pub fn read_more(
        &mut self,
        id: SourceId,
        data: &mut InputData,
        min_amount: usize,
    ) -> Res<bool> {
        let Inputs {
            bufs,
            sources,
            recycler,
        } = self;
        let s = &mut sources[id.0];
        let Some(buffer) = s.buffer else {
            return Ok(false);
        };
        match &mut s.kind {
            Kind::Reader { reader, .. } => {
                let ptr = data.ptr;
                let mut curr_amount = s.input_len as i64 - ptr as i64;
                data.processed += ptr as i64;
                data.row_start -= ptr as i64;
                let mut min_amount = min_amount as i64;
                let buf = bufs.get_mut(buffer);
                if curr_amount > 0 {
                    buf.copy_within(ptr..ptr + curr_amount as usize, 0);
                    min_amount -= curr_amount;
                }
                data.buf = buffer;
                data.ptr = 0;
                let curr_amount_init = curr_amount.max(0) as usize;
                s.input_len = curr_amount_init;
                curr_amount = curr_amount_init as i64;
                while min_amount > 0 {
                    let cap = buf.len();
                    let amount = cap - curr_amount as usize;
                    let actual = match reader.as_mut() {
                        Some(r) => {
                            let n = r.read(buf, curr_amount as usize, amount);
                            if let Some(freed) = r.take_freed() {
                                recycler.free_full_b(freed);
                            }
                            n?
                        }
                        None => -1,
                    };
                    if actual < 1 {
                        if actual == 0 {
                            return Err(Exc::io(
                                "IOException",
                                format!(
                                    "Reader returned 0 characters, even when asked to read up to {amount}"
                                ),
                            ));
                        }
                        s.input_len = curr_amount as usize;
                        data.len = curr_amount as usize;
                        return Ok(false);
                    }
                    curr_amount += i64::from(actual);
                    min_amount -= i64::from(actual);
                }
                s.input_len = curr_amount as usize;
                data.len = curr_amount as usize;
                Ok(true)
            }
            Kind::CharArray { offset, .. } => {
                if data.ptr >= data.len {
                    let len = s.input_len - *offset;
                    if len >= min_amount && len > 0 {
                        data.buf = buffer;
                        data.ptr = *offset;
                        data.len = s.input_len;
                        *offset = s.input_len;
                        return Ok(true);
                    }
                }
                Ok(false)
            }
        }
    }

    /// Port of `BaseInputSource#saveContext`.
    pub fn save_context(&mut self, id: SourceId, data: &InputData) {
        let s = self.src_mut(id);
        s.saved_ptr = data.ptr;
        s.saved_processed = data.processed;
        s.saved_row = data.row;
        s.saved_row_start = data.row_start;
    }

    /// Port of `BaseInputSource#restoreContext`.
    pub fn restore_context(&self, id: SourceId, data: &mut InputData) {
        let s = self.src(id);
        if let Some(buf) = s.buffer {
            data.buf = buf;
        }
        data.len = s.input_len;
        data.ptr = s.saved_ptr;
        data.processed = s.saved_processed;
        data.row = s.saved_row;
        data.row_start = s.saved_row_start;
    }

    /// Port of `ReaderSource#close`/`CharArraySource#close`.
    pub fn close(&mut self, id: SourceId) {
        let Inputs {
            bufs,
            sources,
            recycler,
        } = self;
        let s = &mut sources[id.0];
        let Some(buffer) = s.buffer.take() else {
            return;
        };
        if let Kind::Reader { reader, .. } = &mut s.kind {
            // `closeAndRecycle`: the char buffer and the reader's byte buffer go back to the
            // recycler (Java keeps sharing the array; a copy keeps this buffer valid).
            recycler.free_full_c(bufs.get(buffer).to_vec());
            if let Some(mut r) = reader.take() {
                r.free_buffers(recycler);
            }
        }
    }

    /// The location of a source's saved context (`BaseInputSource#getLocation()`).
    fn saved_frame(&self, id: SourceId) -> (i64, i32, i64) {
        let s = self.src(id);
        (
            s.saved_processed + s.saved_ptr as i64 - 1,
            s.saved_row,
            s.saved_ptr as i64 - s.saved_row_start + 1,
        )
    }

    /// Port of `BaseInputSource#getLocation(long, int, int)`, which recurses through the
    /// parent inputs: beyond [`MAX_LOCATION_DEPTH`] of them Java overflows its stack.
    pub fn location(&self, id: SourceId, total: i64, row: i32, col: i64) -> Location {
        let mut frames = Vec::new();
        let mut parent = self.src(id).parent;
        while let Some(p) = parent {
            frames.push(self.saved_frame(p));
            parent = self.src(p).parent;
        }
        let mut loc = Location::with_context(total, row, col, &frames);
        loc.overflow = frames.len() > MAX_LOCATION_DEPTH;
        loc
    }
}

/// The deepest chain of expanded entities Java can build a location for.
///
/// With the CLI's default thread stack, `BaseInputSource#getLocation` overflowed for 4,062 nested entities in
/// an attribute value but not for 4,050.
pub const MAX_LOCATION_DEPTH: usize = 4060;
