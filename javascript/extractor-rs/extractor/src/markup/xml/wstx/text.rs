// Derived from Woodstox 3.2.4 (wstx-asl), Copyright (c) 2004- Tatu Saloranta, licensed under the
// Apache License, Version 2.0 (see the crate's NOTICE file): com.ctc.wstx.util.TextBuffer and
// com.ctc.wstx.util.TextBuilder.

//! Buffers for token text and attribute values.

use super::input::{BufId, Bufs};
use super::io::Recycler;

const DEF_INITIAL_BUFFER_SIZE: usize = 500;

/// Port of `com.ctc.wstx.util.TextBuffer`. The segment sizes are Java's, since the reader
/// returns partial text events when a segment fills up.
pub struct TextBuffer {
    /// Recyclable buffers come from the reader's recycler; temporary ones (DTD reader) do not.
    recyclable: bool,
    initial_size: usize,
    /// Shared mode (`mInputStart >= 0`): a range of an input buffer.
    shared: Option<(BufId, usize, usize)>,
    segments: Vec<Vec<u16>>,
    segment_size: usize,
    /// `mCurrentSegment`, whose length is its Java array length.
    current: Option<Vec<u16>>,
    current_size: usize,
}

impl TextBuffer {
    /// `TextBuffer.createRecyclableBuffer(cfg)`.
    pub fn recyclable() -> Self {
        Self::new(true, DEF_INITIAL_BUFFER_SIZE)
    }

    /// `TextBuffer.createTemporaryBuffer(size)`.
    pub fn temporary(initial_size: usize) -> Self {
        Self::new(false, initial_size)
    }

    fn new(recyclable: bool, initial_size: usize) -> Self {
        TextBuffer {
            recyclable,
            initial_size,
            shared: None,
            segments: Vec::new(),
            segment_size: 0,
            current: None,
            current_size: 0,
        }
    }

    fn alloc(&self, needed: usize, recycler: &mut Recycler) -> Vec<u16> {
        if self.recyclable {
            recycler.alloc_medium_c(needed)
        } else {
            vec![0; needed]
        }
    }

    /// Port of `TextBuffer#recycle`.
    pub fn recycle(&mut self, force: bool, recycler: &mut Recycler) {
        if self.recyclable && self.current.is_some() {
            if force {
                self.reset_with_empty();
            } else {
                if self.shared.is_none() && self.segment_size + self.current_size > 0 {
                    return;
                }
                if !self.segments.is_empty() {
                    self.segments.clear();
                    self.segment_size = 0;
                }
            }
            if let Some(buf) = self.current.take() {
                recycler.free_medium_c(buf);
            }
        }
    }

    /// Reuses the last (largest) segment as the current one, as Java does when resetting.
    fn reuse_last_segment(&mut self) {
        if let Some(last) = self.segments.pop() {
            self.current = Some(last);
            self.segments.clear();
        }
    }

    pub fn reset_with_empty(&mut self) {
        self.shared = None;
        if !self.segments.is_empty() {
            self.reuse_last_segment();
            self.segment_size = 0;
        }
        self.current_size = 0;
    }

    pub fn reset_with_shared(&mut self, buf: BufId, start: usize, len: usize) {
        self.shared = Some((buf, start, len));
        if !self.segments.is_empty() {
            self.reuse_last_segment();
            self.current_size = 0;
            self.segment_size = 0;
        }
    }

    pub fn reset_with_copy(&mut self, chars: &[u16], recycler: &mut Recycler) {
        self.shared = None;
        if !self.segments.is_empty() {
            self.reuse_last_segment();
        } else if self.current.is_none() {
            self.current = Some(self.alloc(self.initial_size, recycler));
        }
        self.current_size = 0;
        self.segment_size = 0;
        self.append_slice(chars, recycler);
    }

    pub fn reset_initialized(&mut self, recycler: &mut Recycler) {
        self.reset_with_empty();
        if self.current.is_none() {
            self.current = Some(self.alloc(self.initial_size, recycler));
        }
    }

    pub fn size(&self) -> usize {
        match self.shared {
            Some((_, _, len)) => len,
            None => self.segment_size + self.current_size,
        }
    }

    /// The text as UTF-16 units (`contentsAsArray`).
    pub fn contents(&self, bufs: &Bufs) -> Vec<u16> {
        if let Some((id, start, len)) = self.shared {
            return bufs.get(id)[start..start + len].to_vec();
        }
        let mut out = Vec::with_capacity(self.size());
        for s in &self.segments {
            out.extend_from_slice(s);
        }
        if let Some(cur) = &self.current {
            out.extend_from_slice(&cur[..self.current_size]);
        }
        out
    }

    /// Port of `TextBuffer#contentsAsString`.
    pub fn contents_as_string(&self, bufs: &Bufs) -> String {
        String::from_utf16_lossy(&self.contents(bufs))
    }

    /// Port of `TextBuffer#equalsString`.
    pub fn equals_str(&self, bufs: &Bufs, s: &str) -> bool {
        self.contents(bufs).iter().copied().eq(s.encode_utf16())
    }

    /// Port of `TextBuffer#append(char)`.
    pub fn append_char(&mut self, c: u16, bufs: &Bufs, recycler: &mut Recycler) {
        if self.shared.is_some() {
            self.unshare(16, bufs, recycler);
        }
        if self.current_size >= self.current_len() {
            self.expand(1);
        }
        let size = self.current_size;
        self.cur_mut()[size] = c;
        self.current_size += 1;
    }

    /// Port of `TextBuffer#append(char[], int, int)` (not in shared mode).
    pub fn append_slice(&mut self, chars: &[u16], recycler: &mut Recycler) {
        debug_assert!(self.shared.is_none());
        let _ = recycler;
        let len = chars.len();
        let max = self.current_len() - self.current_size;
        if max >= len {
            let size = self.current_size;
            self.cur_mut()[size..size + len].copy_from_slice(chars);
            self.current_size += len;
        } else {
            let size = self.current_size;
            if max > 0 {
                self.cur_mut()[size..].copy_from_slice(&chars[..max]);
            }
            let rest = &chars[max..];
            self.expand(rest.len());
            self.cur_mut()[..rest.len()].copy_from_slice(rest);
            self.current_size = rest.len();
        }
    }

    /// Appends units from another buffer of the arena (Java appends from the shared array).
    pub fn append_from(
        &mut self,
        bufs: &Bufs,
        id: BufId,
        start: usize,
        len: usize,
        recycler: &mut Recycler,
    ) {
        if self.shared.is_some() {
            self.unshare(len, bufs, recycler);
        }
        let chars = bufs.get(id)[start..start + len].to_vec();
        self.append_slice(&chars, recycler);
    }

    /// Port of `TextBuffer#getCurrentSegment`: makes the current segment writable and returns
    /// nothing; callers write through [`TextBuffer::cur_mut`].
    pub fn get_current_segment(&mut self, bufs: &Bufs, recycler: &mut Recycler) {
        if self.shared.is_some() {
            self.unshare(1, bufs, recycler);
        } else if self.current.is_none() {
            self.current = Some(self.alloc(self.initial_size, recycler));
        } else if self.current_size >= self.current_len() {
            self.expand(1);
        }
    }

    pub fn current_len(&self) -> usize {
        self.current.as_ref().map_or(0, Vec::len)
    }

    pub fn cur_mut(&mut self) -> &mut Vec<u16> {
        self.current.get_or_insert_with(Vec::new)
    }

    pub fn current_segment_size(&self) -> usize {
        self.current_size
    }

    pub fn set_current_length(&mut self, len: usize) {
        self.current_size = len;
    }

    /// Port of `TextBuffer#finishCurrentSegment`.
    pub fn finish_current_segment(&mut self) {
        let cur = self.current.take().unwrap_or_default();
        let old_len = cur.len();
        self.segment_size += old_len;
        self.segments.push(cur);
        self.current = Some(vec![0; old_len + (old_len >> 1)]);
        self.current_size = 0;
    }

    /// Port of `TextBuffer#ensureNotShared`.
    pub fn ensure_not_shared(&mut self, bufs: &Bufs, recycler: &mut Recycler) {
        if self.shared.is_some() {
            self.unshare(16, bufs, recycler);
        }
    }

    fn unshare(&mut self, need_extra: usize, bufs: &Bufs, recycler: &mut Recycler) {
        let Some((id, start, len)) = self.shared.take() else {
            return;
        };
        let needed = len + need_extra;
        if self.current.as_ref().is_none_or(|c| needed > c.len()) {
            let size = needed.max(self.initial_size);
            self.current = Some(self.alloc(size, recycler));
        }
        if len > 0 {
            let src = &bufs.get(id)[start..start + len];
            self.cur_mut()[..len].copy_from_slice(src);
        }
        self.segment_size = 0;
        self.current_size = len;
    }

    fn expand(&mut self, min_new_segment_size: usize) {
        let cur = self.current.take().unwrap_or_default();
        let old_len = cur.len();
        self.segment_size += old_len;
        self.segments.push(cur);
        let addition = (old_len >> 1).max(min_new_segment_size);
        self.current = Some(vec![0; old_len + addition]);
        self.current_size = 0;
    }
}

/// Port of `com.ctc.wstx.util.TextBuilder`: attribute values or namespace URIs, one entry each.
#[derive(Default)]
pub struct TextBuilder {
    buf: Vec<u16>,
    offsets: Vec<usize>,
}

impl TextBuilder {
    pub fn reset(&mut self) {
        self.buf.clear();
        self.offsets.clear();
    }

    pub fn size(&self) -> usize {
        self.offsets.len()
    }

    /// Port of `TextBuilder#getEntry`.
    pub fn entry(&self, index: usize) -> &[u16] {
        let start = self.offsets[index];
        let end = self
            .offsets
            .get(index + 1)
            .copied()
            .unwrap_or(self.buf.len());
        &self.buf[start..end]
    }

    /// Port of `TextBuilder#getOffset`.
    pub fn offset(&self, index: usize) -> usize {
        self.offsets.get(index).copied().unwrap_or(self.buf.len())
    }

    pub fn chars(&self) -> &[u16] {
        &self.buf
    }

    pub fn char_size(&self) -> usize {
        self.buf.len()
    }

    pub fn start_new_entry(&mut self) {
        self.offsets.push(self.buf.len());
    }

    pub fn push(&mut self, c: u16) {
        self.buf.push(c);
    }
}
