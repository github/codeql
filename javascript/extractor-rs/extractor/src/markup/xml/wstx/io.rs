// Derived from Woodstox 3.2.4 (wstx-asl), Copyright (c) 2004- Tatu Saloranta, licensed under the
// Apache License, Version 2.0 (see the crate's NOTICE file): com.ctc.wstx.io.{InputBootstrapper,
// StreamBootstrapper, BaseReader, UTF8Reader, ISOLatinReader, AsciiReader, UTF32Reader,
// MergedStream, CharsetNames, BufferRecycler, EBCDICCodec}, com.ctc.wstx.util.StringUtil.

//! Decoding the input bytes: encoding detection, the XML declaration and Woodstox's readers.

use codeql_js_java::chars::{is_digit, is_letter, to_lower_case, to_upper_case};

use crate::text::charset::Charset;

use super::error::{Exc, Location, Res, StreamClass};

pub const XML_V_UNKNOWN: i32 = 0x0000;
pub const XML_V_10: i32 = 0x0100;
pub const XML_V_11: i32 = 0x0110;

/// The input buffer length set by `ReaderConfig#configureForSpeed`.
pub const INPUT_BUFFER_LENGTH: usize = 8000;

/// Port of `com.ctc.wstx.io.BufferRecycler` as `ReaderConfig` uses it: one thread-local
/// recycler, so buffers (and their stale contents) pass from one file to the next.
#[derive(Default)]
pub struct Recycler {
    full_b: Option<Vec<u8>>,
    full_c: Option<Vec<u16>>,
    medium_c: Option<Vec<u16>>,
}

impl Recycler {
    /// Port of `ReaderConfig#allocFullBBuffer`.
    pub fn alloc_full_b(&mut self, min: usize) -> Vec<u8> {
        match self.full_b.take() {
            Some(b) if b.len() >= min => b,
            other => {
                self.full_b = other;
                vec![0; min]
            }
        }
    }

    pub fn free_full_b(&mut self, b: Vec<u8>) {
        self.full_b = Some(b);
    }

    /// Port of `ReaderConfig#allocFullCBuffer`.
    pub fn alloc_full_c(&mut self, min: usize) -> Vec<u16> {
        match self.full_c.take() {
            Some(b) if b.len() >= min => b,
            other => {
                self.full_c = other;
                vec![0; min]
            }
        }
    }

    pub fn free_full_c(&mut self, b: Vec<u16>) {
        self.full_c = Some(b);
    }

    /// Port of `ReaderConfig#allocMediumCBuffer`.
    pub fn alloc_medium_c(&mut self, min: usize) -> Vec<u16> {
        match self.medium_c.take() {
            Some(b) if b.len() >= min => b,
            other => {
                self.medium_c = other;
                vec![0; min]
            }
        }
    }

    pub fn free_medium_c(&mut self, b: Vec<u16>) {
        self.medium_c = Some(b);
    }
}

/// A `FileInputStream` (or the resolver's empty `ByteArrayInputStream`): reads return as many
/// bytes as asked for until the end of the data.
pub struct ByteStream {
    data: std::rc::Rc<[u8]>,
    pos: usize,
}

impl ByteStream {
    pub fn new(data: std::rc::Rc<[u8]>) -> Self {
        ByteStream { data, pos: 0 }
    }

    pub fn empty() -> Self {
        ByteStream::new(std::rc::Rc::from(Vec::new()))
    }

    /// `InputStream#read(byte[], int, int)`: -1 at the end.
    fn read(&mut self, buf: &mut [u8], off: usize, len: usize) -> i32 {
        let rest = &self.data[self.pos..];
        if rest.is_empty() {
            return if len == 0 { 0 } else { -1 };
        }
        let n = len.min(rest.len());
        buf[off..off + n].copy_from_slice(&rest[..n]);
        self.pos += n;
        n as i32
    }

    fn remaining(&self) -> &[u8] {
        &self.data[self.pos..]
    }
}

/// A `java.io.Reader` over the input bytes.
pub enum Reader {
    Utf8(Utf8Reader),
    Latin1(Latin1Reader),
    Ascii(AsciiReader),
    Utf32(Utf32Reader),
    /// `java.io.InputStreamReader`: decodes with a JVM charset, replacing malformed input, and
    /// fills each read as far as the input allows without splitting a surrogate pair.
    Decoded {
        chars: Vec<u16>,
        pos: usize,
    },
}

impl Reader {
    /// `Reader#read(char[], int, int)`.
    pub fn read(&mut self, cbuf: &mut [u16], start: usize, len: usize) -> Res<i32> {
        match self {
            Reader::Utf8(r) => r.read(cbuf, start, len),
            Reader::Latin1(r) => r.read(cbuf, start, len),
            Reader::Ascii(r) => r.read(cbuf, start, len),
            Reader::Utf32(r) => r.read(cbuf, start, len),
            Reader::Decoded { chars, pos } => {
                if len == 0 {
                    return Ok(0);
                }
                let rest = &chars[*pos..];
                if rest.is_empty() {
                    return Ok(-1);
                }
                let mut n = len.min(rest.len());
                // The decoder does not split a surrogate pair between reads (unless asked for
                // a single character).
                if n >= 2
                    && n < rest.len()
                    && (0xD800..0xDC00).contains(&rest[n - 1])
                    && (0xDC00..0xE000).contains(&rest[n])
                {
                    n -= 1;
                }
                cbuf[start..start + n].copy_from_slice(&rest[..n]);
                *pos += n;
                Ok(n as i32)
            }
        }
    }

    /// Port of `BaseReader#freeBuffers` (and closing an `InputStreamReader`).
    pub fn free_buffers(&mut self, recycler: &mut Recycler) {
        let base = match self {
            Reader::Utf8(r) => &mut r.base,
            Reader::Latin1(r) => &mut r.base,
            Reader::Ascii(r) => &mut r.base,
            Reader::Utf32(r) => &mut r.base,
            Reader::Decoded { .. } => return,
        };
        base.free_buffers(recycler);
    }

    /// Byte buffers a reader released at the end of its input, to hand to the recycler.
    pub fn take_freed(&mut self) -> Option<Vec<u8>> {
        match self {
            Reader::Utf8(r) => r.base.freed.take(),
            Reader::Latin1(r) => r.base.freed.take(),
            Reader::Ascii(r) => r.base.freed.take(),
            Reader::Utf32(r) => r.base.freed.take(),
            Reader::Decoded { .. } => None,
        }
    }
}

/// Port of `com.ctc.wstx.io.BaseReader`'s state.
pub struct BaseReader {
    input: ByteStream,
    /// `mBuffer`; `None` once freed.
    buffer: Option<Vec<u8>>,
    ptr: usize,
    length: usize,
    /// A buffer freed while reading (Java returns it to the recycler right away).
    freed: Option<Vec<u8>>,
}

impl BaseReader {
    fn new(input: ByteStream, buffer: Vec<u8>, ptr: usize, length: usize) -> Self {
        BaseReader {
            input,
            buffer: Some(buffer),
            ptr,
            length,
            freed: None,
        }
    }

    fn free_buffers(&mut self, recycler: &mut Recycler) {
        if let Some(b) = self.buffer.take() {
            recycler.free_full_b(b);
        }
        if let Some(b) = self.freed.take() {
            recycler.free_full_b(b);
        }
    }

    /// `freeBuffers()` while reading: the buffer goes to the recycler at the next opportunity.
    fn release(&mut self) {
        if let Some(b) = self.buffer.take() {
            self.freed = Some(b);
        }
    }

    fn buf(&self) -> &[u8] {
        self.buffer.as_deref().unwrap_or(&[])
    }
}

fn char_conversion(msg: String) -> Exc {
    Exc::io("CharConversionException", msg)
}

fn strange_stream() -> Exc {
    Exc::io(
        "IOException",
        "Strange I/O stream, returned 0 bytes on read",
    )
}

/// Port of `BaseReader#reportInvalidXml11`.
fn invalid_xml11(value: u32, byte_pos: i64, char_pos: i64) -> Exc {
    char_conversion(format!(
        "Invalid character 0x{value:x}, can only be included in xml 1.1 using character entities (at char #{char_pos}, byte #{byte_pos})"
    ))
}

/// Port of `com.ctc.wstx.io.UTF8Reader`.
pub struct Utf8Reader {
    base: BaseReader,
    xml11: bool,
    surrogate: u16,
    char_count: i64,
    byte_count: i64,
}

impl Utf8Reader {
    #[allow(clippy::too_many_lines)] // a port of one Java method
    fn read(&mut self, cbuf: &mut [u16], start: usize, len: usize) -> Res<i32> {
        if self.base.buffer.is_none() {
            return Ok(-1);
        }
        if len < 1 {
            return Ok(len as i32);
        }
        let len = len + start;
        let mut out_ptr = start;
        if self.surrogate != 0 {
            cbuf[out_ptr] = self.surrogate;
            out_ptr += 1;
            self.surrogate = 0;
        } else {
            let left = self.base.length - self.base.ptr;
            if left < 4
                && (left < 1 || (self.base.buf()[self.base.ptr] as i8) < 0)
                && !self.load_more(left)?
            {
                return Ok(-1);
            }
        }
        let in_buf_len = self.base.length;
        let mut in_ptr = self.base.ptr;
        'main: while out_ptr < len {
            let buf = self.base.buf();
            let mut c = i32::from(buf[in_ptr] as i8);
            in_ptr += 1;
            if c >= 0 {
                if c == 0x7F && self.xml11 {
                    let byte_pos = self.byte_count + in_ptr as i64 - 1;
                    let char_pos = self.char_count + (out_ptr - start) as i64;
                    return Err(invalid_xml11(c as u32, byte_pos, char_pos));
                }
                cbuf[out_ptr] = c as u16;
                out_ptr += 1;
                let out_max = len - out_ptr;
                let in_max = in_buf_len - in_ptr;
                let in_end = in_ptr + in_max.min(out_max);
                loop {
                    if in_ptr >= in_end {
                        break 'main;
                    }
                    c = i32::from(buf[in_ptr]);
                    in_ptr += 1;
                    if c >= 0x7F {
                        break;
                    }
                    cbuf[out_ptr] = c as u16;
                    out_ptr += 1;
                }
                if c == 0x7F {
                    if self.xml11 {
                        let byte_pos = self.byte_count + in_ptr as i64 - 1;
                        let char_pos = self.char_count + (out_ptr - start) as i64;
                        return Err(invalid_xml11(c as u32, byte_pos, char_pos));
                    }
                    cbuf[out_ptr] = c as u16;
                    out_ptr += 1;
                    if in_ptr >= in_end {
                        break 'main;
                    }
                    continue 'main;
                }
            }

            let needed = if (c & 0xE0) == 0xC0 {
                c &= 0x1F;
                1
            } else if (c & 0xF0) == 0xE0 {
                c &= 0x0F;
                2
            } else if (c & 0xF8) == 0xF0 {
                c &= 0x0F;
                3
            } else {
                return Err(self.invalid_initial(c & 0xFF, out_ptr - start));
            };
            if in_buf_len - in_ptr < needed {
                in_ptr -= 1;
                break 'main;
            }
            let mut d = i32::from(buf[in_ptr] as i8);
            in_ptr += 1;
            if (d & 0xC0) != 0x080 {
                return Err(self.invalid_other(d & 0xFF, out_ptr - start));
            }
            c = (c << 6) | (d & 0x3F);
            if needed > 1 {
                d = i32::from(buf[in_ptr] as i8);
                in_ptr += 1;
                if (d & 0xC0) != 0x080 {
                    return Err(self.invalid_other(d & 0xFF, out_ptr - start));
                }
                c = (c << 6) | (d & 0x3F);
                if needed > 2 {
                    d = i32::from(buf[in_ptr] as i8);
                    in_ptr += 1;
                    if (d & 0xC0) != 0x080 {
                        return Err(self.invalid_other(d & 0xFF, out_ptr - start));
                    }
                    c = (c << 6) | (d & 0x3F);
                    if c > 0x0010_FFFF {
                        return Err(self.invalid(c, out_ptr - start, "(above 10ffff) "));
                    }
                    c -= 0x10000;
                    cbuf[out_ptr] = (0xD800 + (c >> 10)) as u16;
                    out_ptr += 1;
                    c = 0xDC00 | (c & 0x03FF);
                    if out_ptr >= len {
                        self.surrogate = c as u16;
                        break 'main;
                    }
                } else if c >= 0xD800 {
                    if c < 0xE000 {
                        return Err(self.invalid(c, out_ptr - start, "(a surrogate character) "));
                    } else if c >= 0xFFFE {
                        return Err(self.invalid(c, out_ptr - start, ""));
                    }
                } else if self.xml11 && c == 0x2028 {
                    if out_ptr > start && cbuf[out_ptr - 1] == u16::from(b'\r') {
                        cbuf[out_ptr - 1] = u16::from(b'\n');
                    }
                    c = i32::from(b'\n');
                }
            } else if self.xml11 && c <= 0x9F {
                if c == 0x85 {
                    c = i32::from(b'\n');
                } else if c >= 0x7F {
                    let byte_pos = self.byte_count + in_ptr as i64 - 1;
                    let char_pos = self.char_count + (out_ptr - start) as i64;
                    return Err(invalid_xml11(c as u32, byte_pos, char_pos));
                }
            }
            cbuf[out_ptr] = c as u16;
            out_ptr += 1;
            if in_ptr >= in_buf_len {
                break 'main;
            }
        }
        self.base.ptr = in_ptr;
        let n = out_ptr - start;
        self.char_count += n as i64;
        Ok(n as i32)
    }

    // The error positions use the (unadvanced) `mPtr`, as in Java.
    fn invalid_initial(&self, mask: i32, offset: usize) -> Exc {
        let byte_pos = self.byte_count + self.base.ptr as i64 - 1;
        let char_pos = self.char_count + offset as i64 + 1;
        char_conversion(format!(
            "Invalid UTF-8 start byte 0x{mask:x} (at char #{char_pos}, byte #{byte_pos})"
        ))
    }

    fn invalid_other(&self, mask: i32, offset: usize) -> Exc {
        let byte_pos = self.byte_count + self.base.ptr as i64 - 1;
        let char_pos = self.char_count + offset as i64;
        char_conversion(format!(
            "Invalid UTF-8 middle byte 0x{mask:x} (at char #{char_pos}, byte #{byte_pos})"
        ))
    }

    fn invalid(&self, value: i32, offset: usize, msg: &str) -> Exc {
        let byte_pos = self.byte_count + self.base.ptr as i64 - 1;
        let char_pos = self.char_count + offset as i64;
        char_conversion(format!(
            "Invalid UTF-8 character 0x{value:x}{msg} at char #{char_pos}, byte #{byte_pos})"
        ))
    }

    fn load_more(&mut self, available: usize) -> Res<bool> {
        let b = &mut self.base;
        self.byte_count += (b.length - available) as i64;
        if available > 0 {
            if b.ptr > 0 {
                let ptr = b.ptr;
                if let Some(buf) = b.buffer.as_mut() {
                    buf.copy_within(ptr..ptr + available, 0);
                }
                b.ptr = 0;
            }
            b.length = available;
        } else {
            b.ptr = 0;
            let Some(mut buf) = b.buffer.take() else {
                return Ok(false);
            };
            let cap = buf.len();
            let count = b.input.read(&mut buf, 0, cap);
            b.buffer = Some(buf);
            if count < 1 {
                b.length = 0;
                if count < 0 {
                    b.release();
                    return Ok(false);
                }
                return Err(strange_stream());
            }
            b.length = count as usize;
        }
        let c = i32::from(b.buf()[0] as i8);
        if c >= 0 {
            return Ok(true);
        }
        let needed = if (c & 0xE0) == 0xC0 {
            2
        } else if (c & 0xF0) == 0xE0 {
            3
        } else if (c & 0xF8) == 0xF0 {
            4
        } else {
            return Err(self.invalid_initial(c & 0xFF, 0));
        };
        let b = &mut self.base;
        while b.length < needed {
            let Some(mut buf) = b.buffer.take() else {
                return Ok(false);
            };
            let cap = buf.len();
            let length = b.length;
            let count = b.input.read(&mut buf, length, cap - length);
            b.buffer = Some(buf);
            if count < 1 {
                if count < 0 {
                    b.release();
                    let byte_pos = self.byte_count + b.length as i64;
                    return Err(char_conversion(format!(
                        "Unexpected EOF in the middle of a multi-byte char: got {}, needed {needed}, at char #{}, byte #{byte_pos})",
                        b.length, self.char_count
                    )));
                }
                return Err(strange_stream());
            }
            b.length += count as usize;
        }
        Ok(true)
    }
}

/// Port of `com.ctc.wstx.io.ISOLatinReader`.
pub struct Latin1Reader {
    base: BaseReader,
    xml11: bool,
    byte_count: i64,
}

impl Latin1Reader {
    fn read(&mut self, cbuf: &mut [u16], start: usize, len: usize) -> Res<i32> {
        if self.base.buffer.is_none() {
            return Ok(-1);
        }
        let mut avail = self.base.length as i64 - self.base.ptr as i64;
        if avail <= 0 {
            self.byte_count += self.base.length as i64;
            let mut buf = self.base.buffer.take().unwrap_or_default();
            let cap = buf.len();
            let count = self.base.input.read(&mut buf, 0, cap);
            self.base.buffer = Some(buf);
            if count <= 0 {
                if count == 0 {
                    return Err(strange_stream());
                }
                self.base.release();
                return Ok(-1);
            }
            self.base.length = count as usize;
            avail = i64::from(count);
            self.base.ptr = 0;
        }
        let len = len.min(avail as usize);
        let first = self.base.ptr;
        let last = first + len;
        let buf = self.base.buf();
        for (out, &b) in (start..).zip(&buf[first..last]) {
            let mut c = u16::from(b);
            if self.xml11 && (0x7F..=0x9F).contains(&c) {
                if c == 0x85 {
                    c = u16::from(b'\n');
                } else {
                    let pos = self.byte_count + self.base.ptr as i64;
                    return Err(invalid_xml11(u32::from(c), pos, pos));
                }
            }
            cbuf[out] = c;
        }
        self.base.ptr = last;
        Ok(len as i32)
    }
}

/// Port of `com.ctc.wstx.io.AsciiReader`.
pub struct AsciiReader {
    base: BaseReader,
    xml11: bool,
    char_count: i64,
}

impl AsciiReader {
    fn read(&mut self, cbuf: &mut [u16], start: usize, len: usize) -> Res<i32> {
        if self.base.buffer.is_none() {
            return Ok(-1);
        }
        let mut avail = self.base.length as i64 - self.base.ptr as i64;
        if avail <= 0 {
            let mut buf = self.base.buffer.take().unwrap_or_default();
            let cap = buf.len();
            let count = self.base.input.read(&mut buf, 0, cap);
            self.base.buffer = Some(buf);
            if count <= 0 {
                if count == 0 {
                    return Err(strange_stream());
                }
                self.base.release();
                return Ok(-1);
            }
            self.base.length = count as usize;
            avail = i64::from(count);
            self.char_count += i64::from(count);
            self.base.ptr = 0;
        }
        let len = len.min(avail as usize);
        let first = self.base.ptr;
        let buf = self.base.buf();
        for (out, &b) in (start..).zip(&buf[first..first + len]) {
            // `(char) byte` sign-extends.
            let c = (b as i8) as u16;
            if c >= 0x7F {
                if c > 0x7F {
                    return Err(char_conversion(format!(
                        "Invalid ascii byte; value above 7-bit ascii range ({c}; at pos #{})",
                        self.char_count + self.base.ptr as i64
                    )));
                } else if self.xml11 {
                    let pos = self.char_count + self.base.ptr as i64;
                    return Err(invalid_xml11(u32::from(c), pos, pos));
                }
            }
            cbuf[out] = c;
        }
        self.base.ptr = first + len;
        Ok(len as i32)
    }
}

/// Port of `com.ctc.wstx.io.UTF32Reader`.
pub struct Utf32Reader {
    base: BaseReader,
    big_endian: bool,
    xml11: bool,
    surrogate: u16,
    char_count: i64,
    byte_count: i64,
}

impl Utf32Reader {
    fn read(&mut self, cbuf: &mut [u16], start: usize, len: usize) -> Res<i32> {
        if self.base.buffer.is_none() {
            return Ok(-1);
        }
        if len < 1 {
            return Ok(len as i32);
        }
        let len = len + start;
        let mut out_ptr = start;
        if self.surrogate != 0 {
            cbuf[out_ptr] = self.surrogate;
            out_ptr += 1;
            self.surrogate = 0;
        } else {
            let left = self.base.length - self.base.ptr;
            if left < 4 && !self.load_more(left)? {
                return Ok(-1);
            }
        }
        while out_ptr < len {
            let ptr = self.base.ptr;
            let b = self.base.buf();
            // Java reads a whole unit even when fewer than 4 bytes are left (stale bytes).
            if ptr + 3 >= b.len() {
                return Err(Exc::index_out_of_bounds(b.len() as i64, b.len()));
            }
            let (b0, b1, b2, b3) = (b[ptr], b[ptr + 1], b[ptr + 2], b[ptr + 3]);
            let mut ch = if self.big_endian {
                i32::from_be_bytes([b0, b1, b2, b3])
            } else {
                i32::from_le_bytes([b0, b1, b2, b3])
            };
            self.base.ptr += 4;
            if ch >= 0x7F {
                if ch <= 0x9F {
                    if self.xml11 {
                        if ch != 0x85 {
                            return Err(self.invalid(
                                ch,
                                out_ptr - start,
                                "(can only be included via entity in xml 1.1)",
                            ));
                        }
                        ch = i32::from(b'\n');
                    }
                } else if ch >= 0xD800 {
                    if ch > 0x0010_FFFF {
                        return Err(self.invalid(ch, out_ptr - start, "(above 10ffff) "));
                    }
                    if ch > 0xFFFF {
                        ch -= 0x10000;
                        cbuf[out_ptr] = (0xD800 + (ch >> 10)) as u16;
                        out_ptr += 1;
                        ch = 0xDC00 | (ch & 0x03FF);
                        if out_ptr >= len {
                            self.surrogate = ch as u16;
                            break;
                        }
                    } else if ch < 0xE000 {
                        return Err(self.invalid(ch, out_ptr - start, "(a surrogate char) "));
                    } else if ch >= 0xFFFE {
                        return Err(self.invalid(ch, out_ptr - start, ""));
                    }
                } else if ch == 0x2028 && self.xml11 {
                    ch = i32::from(b'\n');
                }
            }
            cbuf[out_ptr] = ch as u16;
            out_ptr += 1;
            if self.base.ptr >= self.base.length {
                break;
            }
        }
        let n = out_ptr - start;
        self.char_count += n as i64;
        Ok(n as i32)
    }

    fn invalid(&self, value: i32, offset: usize, msg: &str) -> Exc {
        let byte_pos = self.byte_count + self.base.ptr as i64 - 1;
        let char_pos = self.char_count + offset as i64;
        char_conversion(format!(
            "Invalid UTF-32 character 0x{value:x}{msg} at char #{char_pos}, byte #{byte_pos})"
        ))
    }

    fn load_more(&mut self, available: usize) -> Res<bool> {
        let b = &mut self.base;
        self.byte_count += (b.length - available) as i64;
        if available > 0 {
            if b.ptr > 0 {
                let ptr = b.ptr;
                if let Some(buf) = b.buffer.as_mut() {
                    buf.copy_within(ptr..ptr + available, 0);
                }
                b.ptr = 0;
            }
            b.length = available;
        } else {
            b.ptr = 0;
            let mut buf = b.buffer.take().unwrap_or_default();
            let cap = buf.len();
            let count = b.input.read(&mut buf, 0, cap);
            b.buffer = Some(buf);
            if count < 1 {
                b.length = 0;
                if count < 0 {
                    b.release();
                    return Ok(false);
                }
                return Err(strange_stream());
            }
            b.length = count as usize;
        }
        while b.length < 4 {
            let mut buf = b.buffer.take().unwrap_or_default();
            let cap = buf.len();
            let length = b.length;
            let count = b.input.read(&mut buf, length, cap - length);
            b.buffer = Some(buf);
            if count < 1 {
                if count < 0 {
                    b.release();
                    let byte_pos = self.byte_count + b.length as i64;
                    return Err(char_conversion(format!(
                        "Unexpected EOF in the middle of a 4-byte UTF-32 char: got {}, needed 4, at char #{}, byte #{byte_pos})",
                        b.length, self.char_count
                    )));
                }
                return Err(strange_stream());
            }
            b.length += count as usize;
        }
        Ok(true)
    }
}

/// A charset name as `CharsetNames#normalize` returns it: one of its constants (which callers
/// compare by identity) or another string.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CsName {
    UsAscii,
    Utf8,
    Utf16,
    Utf16Be,
    Utf16Le,
    Utf32,
    Utf32Be,
    Utf32Le,
    IsoLatin1,
    ShiftJis,
    EbcdicSubset,
    Other(String),
}

impl CsName {
    pub fn as_str(&self) -> &str {
        match self {
            CsName::UsAscii => "US-ASCII",
            CsName::Utf8 => "UTF-8",
            CsName::Utf16 => "UTF-16",
            CsName::Utf16Be => "UTF-16BE",
            CsName::Utf16Le => "UTF-16LE",
            CsName::Utf32 => "UTF-32",
            CsName::Utf32Be => "UTF-32BE",
            CsName::Utf32Le => "UTF-32LE",
            CsName::IsoLatin1 => "ISO-8859-1",
            CsName::ShiftJis => "Shift_JIS",
            CsName::EbcdicSubset => "IBM037",
            CsName::Other(s) => s,
        }
    }
}

const EOS: i32 = 0x10000;

fn chars_of(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

/// `Character#toLowerCase(char)` of a UTF-16 unit.
fn java_lower(c: i32) -> i32 {
    u16::try_from(c).map_or(c, |u| i32::from(to_lower_case(u)))
}

/// Port of `StringUtil#equalEncodings`.
fn equal_encodings(str1: &str, str2: &str) -> bool {
    let (s1, s2) = (chars_of(str1), chars_of(str2));
    let next = |s: &[u16], i: &mut usize| -> i32 {
        if *i >= s.len() {
            EOS
        } else {
            *i += 1;
            i32::from(s[*i - 1])
        }
    };
    let (mut i1, mut i2) = (0, 0);
    while i1 < s1.len() || i2 < s2.len() {
        let mut c1 = next(&s1, &mut i1);
        let mut c2 = next(&s2, &mut i2);
        if c1 == c2 {
            continue;
        }
        while c1 <= 0x20 || c1 == i32::from(b'_') || c1 == i32::from(b'-') {
            c1 = next(&s1, &mut i1);
        }
        while c2 <= 0x20 || c2 == i32::from(b'_') || c2 == i32::from(b'-') {
            c2 = next(&s2, &mut i2);
        }
        if c1 != c2 {
            if c1 == EOS || c2 == EOS {
                return false;
            }
            let lower = |c: i32| {
                if c < 127 {
                    if (i32::from(b'A')..=i32::from(b'Z')).contains(&c) {
                        c + 32
                    } else {
                        c
                    }
                } else {
                    java_lower(c)
                }
            };
            if lower(c1) != lower(c2) {
                return false;
            }
        }
    }
    true
}

/// Port of `StringUtil#encodingStartsWith`.
fn encoding_starts_with(enc: &str, prefix: &str) -> bool {
    let (s1, s2) = (chars_of(enc), chars_of(prefix));
    let next = |s: &[u16], i: &mut usize| -> i32 {
        if *i >= s.len() {
            EOS
        } else {
            *i += 1;
            i32::from(s[*i - 1])
        }
    };
    let (mut i1, mut i2) = (0, 0);
    while i1 < s1.len() || i2 < s2.len() {
        let mut c1 = next(&s1, &mut i1);
        let mut c2 = next(&s2, &mut i2);
        if c1 == c2 {
            continue;
        }
        while c1 <= 0x20 || c1 == i32::from(b'_') || c1 == i32::from(b'-') {
            c1 = next(&s1, &mut i1);
        }
        while c2 <= 0x20 || c2 == i32::from(b'_') || c2 == i32::from(b'-') {
            c2 = next(&s2, &mut i2);
        }
        if c1 != c2 {
            if c2 == EOS {
                return true;
            }
            if c1 == EOS {
                return false;
            }
            if java_lower(c1) != java_lower(c2) {
                return false;
            }
        }
    }
    true
}

/// `Character#isLetterOrDigit(char)` (letters and `Nd` digits). Java sees a supplementary
/// character as two surrogates, neither of which is a letter or digit.
fn is_letter_or_digit(c: char) -> bool {
    u16::try_from(c).is_ok_and(|u| is_letter(u) || is_digit(u.into()))
}

/// Port of `StringUtil#trimEncoding(str, true)`.
fn trim_encoding_upper(s: &str) -> String {
    let i = s
        .char_indices()
        .find(|&(_, c)| c <= ' ' || !is_letter_or_digit(c))
        .map(|(i, _)| i);
    let Some(i) = i else {
        return s.to_owned();
    };
    let mut sb = String::from(&s[..i]);
    for c in s[i..].chars() {
        if c > ' ' && is_letter_or_digit(c) {
            // `Character#toUpperCase(char)`: `ß` stays `ß` (it is not `SS`).
            let upper = u16::try_from(c)
                .map_or(c, |u| char::from_u32(to_upper_case(u).into()).unwrap_or(c));
            sb.push(upper);
        }
    }
    sb
}

/// `String#substring(n)` on UTF-16 units, for the ASCII prefixes `normalize` strips.
fn substring_units(s: &str, n: usize) -> String {
    let units = chars_of(s);
    String::from_utf16_lossy(units.get(n..).unwrap_or(&[]))
}

/// Port of `CharsetNames#normalize`.
#[allow(clippy::too_many_lines)] // a port of one Java method
pub fn normalize(cs_name: &str) -> CsName {
    let units = chars_of(cs_name);
    if units.len() < 3 {
        return CsName::Other(cs_name.to_owned());
    }
    let mut name = cs_name.to_owned();
    let mut got_cs_prefix = false;
    let mut c = units[0];
    if c == u16::from(b'c') || c == u16::from(b'C') {
        let d = units[1];
        if d == u16::from(b's') || d == u16::from(b'S') {
            name = substring_units(cs_name, 2);
            c = units[2];
            got_cs_prefix = true;
        }
    }
    let other = |name: String| CsName::Other(name);
    match c as u8 {
        b'a' | b'A' if c < 0x80 => {
            if equal_encodings(&name, "ASCII") {
                return CsName::UsAscii;
            }
        }
        b'c' | b'C' if c < 0x80 => {
            if encoding_starts_with(&name, "cp") {
                return other(format!(
                    "IBM{}",
                    substring_units(&trim_encoding_upper(&name), 2)
                ));
            }
            if encoding_starts_with(&name, "cs") && encoding_starts_with(&name, "csIBM") {
                return other(substring_units(&trim_encoding_upper(&name), 2));
            }
        }
        b'e' | b'E' if c < 0x80 => {
            if name.starts_with("EBCDIC-CP-") || name.starts_with("ebcdic-cp-") {
                let t = substring_units(&trim_encoding_upper(&name), 8);
                let ibm = match t.as_str() {
                    "US" | "CA" | "WT" | "NL" => return CsName::EbcdicSubset,
                    "DK" | "NO" => "IBM277",
                    "FI" | "SE" => "IBM278",
                    "ROECE" | "YU" => "IBM870",
                    "IT" => "IBM280",
                    "ES" => "IBM284",
                    "GB" => "IBM285",
                    "FR" => "IBM297",
                    "AR1" => "IBM420",
                    "AR2" => "IBM918",
                    "HE" => "IBM424",
                    "CH" => "IBM500",
                    "IS" => "IBM871",
                    _ => return CsName::EbcdicSubset,
                };
                return other(ibm.to_owned());
            }
        }
        b'i' | b'I' if c < 0x80 => {
            if equal_encodings(&name, "ISO-8859-1") || equal_encodings(&name, "ISO-Latin1") {
                return CsName::IsoLatin1;
            }
            if encoding_starts_with(&name, "ISO-10646") {
                // `indexOf("10646")` is -1 when separators split the digits: `substring(4)`.
                let ix = name
                    .find("10646")
                    .map_or(-1, |i| chars_of(&name[..i]).len() as i64);
                let suffix = substring_units(&name, (ix + 5) as usize);
                for (s, r) in [
                    ("UCS-Basic", CsName::UsAscii),
                    ("Unicode-Latin1", CsName::IsoLatin1),
                    ("UCS-2", CsName::Utf16),
                    ("UCS-4", CsName::Utf32),
                    ("UTF-1", CsName::UsAscii),
                    ("J-1", CsName::UsAscii),
                    ("US-ASCII", CsName::UsAscii),
                ] {
                    if equal_encodings(&suffix, s) {
                        return r;
                    }
                }
            } else if encoding_starts_with(&name, "IBM") {
                return other(name);
            }
        }
        b'j' | b'J' if c < 0x80 => {
            if equal_encodings(&name, "JIS_Encoding") {
                return CsName::ShiftJis;
            }
        }
        b's' | b'S' if c < 0x80 => {
            if equal_encodings(&name, "Shift_JIS") {
                return CsName::ShiftJis;
            }
        }
        b'u' | b'U' if c < 0x80 => {
            let second = chars_of(&name).get(1).copied().unwrap_or(0);
            match second as u8 {
                b'c' | b'C' if second < 0x80 => {
                    if equal_encodings(&name, "UCS-2") {
                        return CsName::Utf16;
                    }
                    if equal_encodings(&name, "UCS-4") {
                        return CsName::Utf32;
                    }
                }
                b'n' | b'N' if second < 0x80 => {
                    if got_cs_prefix {
                        if equal_encodings(&name, "Unicode") {
                            return CsName::Utf16;
                        }
                        if equal_encodings(&name, "UnicodeAscii") {
                            return CsName::IsoLatin1;
                        }
                    }
                }
                b's' | b'S' if second < 0x80 => {
                    if equal_encodings(&name, "US-ASCII") {
                        return CsName::UsAscii;
                    }
                }
                b't' | b'T' if second < 0x80 => {
                    for (s, r) in [
                        ("UTF-8", CsName::Utf8),
                        ("UTF-16BE", CsName::Utf16Be),
                        ("UTF-16LE", CsName::Utf16Le),
                        ("UTF-16", CsName::Utf16),
                        ("UTF-32BE", CsName::Utf32Be),
                        ("UTF-32LE", CsName::Utf32Le),
                        ("UTF-32", CsName::Utf32),
                        ("UTF", CsName::Utf16),
                    ] {
                        if equal_encodings(&name, s) {
                            return r;
                        }
                    }
                }
                _ => {}
            }
        }
        _ => {}
    }
    other(name)
}

/// Code page 037 as `StreamBootstrapper#nextTranslated` sees `EBCDICCodec.getCp037Mapping()`
/// (NEL is mapped to `\n`). Only the XML declaration is read with it; the document itself is
/// decoded with the JVM charset the declaration names.
#[rustfmt::skip]
const CP037: [u16; 256] = [
    0x0000, 0x0001, 0x0002, 0x0003, 0x009C, 0x0009, 0x0086, 0x007F, 0x0097, 0x008D, 0x008E, 0x000B,
    0x000C, 0x000D, 0x000E, 0x000F, 0x0010, 0x0011, 0x0012, 0x0013, 0x009D, 0x000A, 0x0008, 0x0087,
    0x0018, 0x0019, 0x0092, 0x008F, 0x001C, 0x001D, 0x001E, 0x001F, 0x0080, 0x0081, 0x0082, 0x0083,
    0x0084, 0x000A, 0x0017, 0x001B, 0x0088, 0x0089, 0x008A, 0x008B, 0x008C, 0x0005, 0x0006, 0x0007,
    0x0090, 0x0091, 0x0016, 0x0093, 0x0094, 0x0095, 0x0096, 0x0004, 0x0098, 0x0099, 0x009A, 0x009B,
    0x0014, 0x0015, 0x009E, 0x001A, 0x0020, 0x00A0, 0x00E2, 0x00E4, 0x00E0, 0x00E1, 0x00E3, 0x00E5,
    0x00E7, 0x00F1, 0x00A2, 0x002E, 0x003C, 0x0028, 0x002B, 0x007C, 0x0026, 0x00E9, 0x00EA, 0x00EB,
    0x00E8, 0x00ED, 0x00EE, 0x00EF, 0x00EC, 0x00DF, 0x0021, 0x0024, 0x002A, 0x0029, 0x003B, 0x00AC,
    0x002D, 0x002F, 0x00C2, 0x00C4, 0x00C0, 0x00C1, 0x00C3, 0x00C5, 0x00C7, 0x00D1, 0x00A6, 0x002C,
    0x0025, 0x005F, 0x003E, 0x003F, 0x00F8, 0x00C9, 0x00CA, 0x00CB, 0x00C8, 0x00CD, 0x00CE, 0x00CF,
    0x00CC, 0x0060, 0x003A, 0x0023, 0x0040, 0x0027, 0x003D, 0x0022, 0x00D8, 0x0061, 0x0062, 0x0063,
    0x0064, 0x0065, 0x0066, 0x0067, 0x0068, 0x0069, 0x00AB, 0x00BB, 0x00F0, 0x00FD, 0x00FE, 0x00B1,
    0x00B0, 0x006A, 0x006B, 0x006C, 0x006D, 0x006E, 0x006F, 0x0070, 0x0071, 0x0072, 0x00AA, 0x00BA,
    0x00E6, 0x00B8, 0x00C6, 0x00A4, 0x00B5, 0x007E, 0x0073, 0x0074, 0x0075, 0x0076, 0x0077, 0x0078,
    0x0079, 0x007A, 0x00A1, 0x00BF, 0x00D0, 0x00DD, 0x00DE, 0x00AE, 0x005E, 0x00A3, 0x00A5, 0x00B7,
    0x00A9, 0x00A7, 0x00B6, 0x00BC, 0x00BD, 0x00BE, 0x005B, 0x005D, 0x00AF, 0x00A8, 0x00B4, 0x00D7,
    0x007B, 0x0041, 0x0042, 0x0043, 0x0044, 0x0045, 0x0046, 0x0047, 0x0048, 0x0049, 0x00AD, 0x00F4,
    0x00F6, 0x00F2, 0x00F3, 0x00F5, 0x007D, 0x004A, 0x004B, 0x004C, 0x004D, 0x004E, 0x004F, 0x0050,
    0x0051, 0x0052, 0x00B9, 0x00FB, 0x00FC, 0x00F9, 0x00FA, 0x00FF, 0x005C, 0x00F7, 0x0053, 0x0054,
    0x0055, 0x0056, 0x0057, 0x0058, 0x0059, 0x005A, 0x00B2, 0x00D4, 0x00D6, 0x00D2, 0x00D3, 0x00D5,
    0x0030, 0x0031, 0x0032, 0x0033, 0x0034, 0x0035, 0x0036, 0x0037, 0x0038, 0x0039, 0x00B3, 0x00DB,
    0x00DC, 0x00D9, 0x00DA, 0x009F,
];

fn cp037(b: u8) -> i32 {
    i32::from(CP037[usize::from(b)])
}

/// Port of `com.ctc.wstx.io.StreamBootstrapper` (with `InputBootstrapper`).
pub struct StreamBootstrapper {
    input: ByteStream,
    buf: Vec<u8>,
    input_ptr: usize,
    input_len: usize,
    big_endian: bool,
    byte_size_found: bool,
    bytes_per_char: i32,
    ebcdic: bool,
    input_processed: i64,
    pub input_row: i32,
    input_row_start: i64,
    pub declared_version: i32,
    pub found_encoding: Option<String>,
    pub standalone: Option<String>,
    xml11_handling: bool,
    pub input_encoding: Option<String>,
}

const ERR_XMLDECL_KW_VERSION: &str = "; expected keyword 'version'";
const ERR_XMLDECL_KW_ENCODING: &str = "; expected keyword 'encoding'";
const ERR_XMLDECL_END_MARKER: &str = "; expected \"?>\" end marker";
const ERR_XMLDECL_EXP_SPACE: &str = "; expected a white space";
const ERR_XMLDECL_EXP_EQ: &str = "; expected '=' after ";
const ERR_XMLDECL_EXP_ATTRVAL: &str = "; expected a quote character enclosing value for ";

impl StreamBootstrapper {
    pub fn new(input: ByteStream) -> Self {
        StreamBootstrapper {
            input,
            buf: Vec::new(),
            input_ptr: 0,
            input_len: 0,
            big_endian: true,
            byte_size_found: false,
            bytes_per_char: 0,
            ebcdic: false,
            input_processed: 0,
            input_row: 1,
            input_row_start: 0,
            declared_version: XML_V_UNKNOWN,
            found_encoding: None,
            standalone: None,
            xml11_handling: false,
            input_encoding: None,
        }
    }

    pub fn declared_xml11(&self) -> bool {
        self.declared_version == XML_V_11
    }

    /// Port of `StreamBootstrapper#getInputTotal`.
    pub fn input_total(&self) -> i64 {
        let mut total = self.input_processed + self.input_ptr as i64;
        if self.bytes_per_char > 1 {
            total /= i64::from(self.bytes_per_char);
        }
        total
    }

    /// Port of `StreamBootstrapper#getInputColumn`.
    pub fn input_column(&self) -> i64 {
        let mut col = self.input_ptr as i64 - self.input_row_start;
        if self.bytes_per_char > 1 {
            col /= i64::from(self.bytes_per_char);
        }
        col
    }

    /// Port of `StreamBootstrapper#bootstrapInput`.
    #[allow(clippy::too_many_lines)] // a port of one Java method
    pub fn bootstrap_input(
        &mut self,
        recycler: &mut Recycler,
        main_doc: bool,
        xml_version: i32,
    ) -> Res<Reader> {
        self.buf = recycler.alloc_full_b(INPUT_BUFFER_LENGTH.max(128));
        self.resolve_stream_encoding()?;
        let mut norm_enc = None;
        if self.has_xml_decl()? {
            self.read_xml_decl(main_doc, xml_version)?;
            if let Some(enc) = self.found_encoding.clone() {
                norm_enc = Some(self.verify_xml_encoding(&enc)?);
            }
        } else {
            self.xml11_handling = xml_version == XML_V_11;
        }
        let norm_enc = if let Some(e) = norm_enc {
            e
        } else {
            if self.ebcdic && self.found_encoding.as_deref().is_none_or(str::is_empty) {
                return Err(self.xml_problem("Missing encoding declaration: underlying encoding looks like an EBCDIC variant, but no xml encoding declaration found"));
            }
            match self.bytes_per_char {
                2 if self.big_endian => CsName::Utf16Be,
                2 => CsName::Utf16Le,
                4 if self.big_endian => CsName::Utf32Be,
                4 => CsName::Utf32Le,
                _ => CsName::Utf8,
            }
        };
        self.input_encoding = Some(norm_enc.as_str().to_owned());
        let input = std::mem::replace(&mut self.input, ByteStream::empty());
        let buf = std::mem::take(&mut self.buf);
        let (ptr, len) = (self.input_ptr, self.input_len);
        let xml11 = self.xml11_handling;
        let reader = match &norm_enc {
            CsName::Utf8 => Reader::Utf8(Utf8Reader {
                base: BaseReader::new(input, buf, ptr, len),
                xml11,
                surrogate: 0,
                char_count: 0,
                byte_count: 0,
            }),
            CsName::IsoLatin1 => Reader::Latin1(Latin1Reader {
                base: BaseReader::new(input, buf, ptr, len),
                xml11,
                byte_count: 0,
            }),
            CsName::UsAscii => Reader::Ascii(AsciiReader {
                base: BaseReader::new(input, buf, ptr, len),
                xml11,
                char_count: 0,
            }),
            name if name.as_str().starts_with("UTF-32") => {
                if *name == CsName::Utf32 {
                    self.input_encoding = Some(
                        if self.big_endian {
                            "UTF-32BE"
                        } else {
                            "UTF-32LE"
                        }
                        .to_owned(),
                    );
                }
                Reader::Utf32(Utf32Reader {
                    base: BaseReader::new(input, buf, ptr, len),
                    big_endian: self.big_endian,
                    xml11,
                    surrogate: 0,
                    char_count: 0,
                    byte_count: 0,
                })
            }
            name => {
                // `new InputStreamReader(new MergedStream(...), normEnc)`.
                let mut bytes = buf[ptr.min(len)..len].to_vec();
                bytes.extend_from_slice(input.remaining());
                if len > ptr {
                    // MergedStream frees the bootstrap buffer once it has been read.
                    recycler.free_full_b(buf);
                }
                let enc = match name {
                    CsName::Utf16 => {
                        let e = if self.big_endian {
                            "UTF-16BE"
                        } else {
                            "UTF-16LE"
                        };
                        self.input_encoding = Some(e.to_owned());
                        e.to_owned()
                    }
                    other => other.as_str().to_owned(),
                };
                let charset = Charset::for_name(&enc).map_err(|e| {
                    Exc::stream(
                        StreamClass::Io,
                        format!("Unsupported encoding: {}", e.0),
                        None,
                    )
                })?;
                return Ok(Reader::Decoded {
                    chars: charset.decode_utf16(&bytes),
                    pos: 0,
                });
            }
        };
        Ok(reader)
    }

    fn resolve_stream_encoding(&mut self) -> Res<()> {
        self.bytes_per_char = 0;
        self.big_endian = true;
        if self.ensure_loaded(4) {
            let b = &self.buf;
            let quartet = u32::from_be_bytes([b[0], b[1], b[2], b[3]]);
            'bom: {
                match quartet {
                    0x0000_FEFF => {
                        self.big_endian = true;
                        self.input_ptr = 4;
                        self.bytes_per_char = 4;
                        break 'bom;
                    }
                    0xFFFE_0000 => {
                        self.input_ptr = 4;
                        self.bytes_per_char = 4;
                        self.big_endian = false;
                        break 'bom;
                    }
                    0x0000_FFFE => return Err(weird_ucs4("2143")),
                    0xFEFF_0000 => return Err(weird_ucs4("3412")),
                    _ => {}
                }
                let msw = quartet >> 16;
                if msw == 0xFEFF {
                    self.input_ptr = 2;
                    self.bytes_per_char = 2;
                    self.big_endian = true;
                    break 'bom;
                }
                if msw == 0xFFFE {
                    self.input_ptr = 2;
                    self.bytes_per_char = 2;
                    self.big_endian = false;
                    break 'bom;
                }
                if quartet >> 8 == 0xEF_BBBF {
                    self.input_ptr = 3;
                    self.bytes_per_char = 1;
                    self.big_endian = true;
                    break 'bom;
                }
                match quartet {
                    0x0000_003C => {
                        self.big_endian = true;
                        self.bytes_per_char = 4;
                    }
                    0x3C00_0000 => {
                        self.bytes_per_char = 4;
                        self.big_endian = false;
                    }
                    0x0000_3C00 => return Err(weird_ucs4("2143")),
                    0x003C_0000 => return Err(weird_ucs4("3412")),
                    0x003C_003F => {
                        self.bytes_per_char = 2;
                        self.big_endian = true;
                    }
                    0x3C00_3F00 => {
                        self.bytes_per_char = 2;
                        self.big_endian = false;
                    }
                    0x3C3F_786D => {
                        self.bytes_per_char = 1;
                        self.big_endian = true;
                    }
                    0x4C6F_A794 => {
                        self.bytes_per_char = -1;
                        self.ebcdic = true;
                    }
                    _ => {}
                }
            }
            self.input_processed = -(self.input_ptr as i64);
            self.input_row_start = self.input_ptr as i64;
        }
        self.byte_size_found = self.bytes_per_char != 0;
        if !self.byte_size_found {
            self.bytes_per_char = 1;
            self.big_endian = true;
        }
        Ok(())
    }

    fn verify_xml_encoding(&self, enc: &str) -> Res<CsName> {
        let norm = normalize(enc);
        match norm {
            CsName::Utf8 | CsName::IsoLatin1 | CsName::UsAscii => self.verify_encoding(&norm, 1)?,
            CsName::Utf16 => self.verify_encoding(&norm, 2)?,
            CsName::Utf16Le => self.verify_endian(&norm, 2, false)?,
            CsName::Utf16Be => self.verify_endian(&norm, 2, true)?,
            CsName::Utf32 => self.verify_encoding(&norm, 4)?,
            CsName::Utf32Le => self.verify_endian(&norm, 4, false)?,
            CsName::Utf32Be => self.verify_endian(&norm, 4, true)?,
            _ => {}
        }
        Ok(norm)
    }

    fn verify_encoding(&self, id: &CsName, bpc: i32) -> Res<()> {
        if self.byte_size_found && bpc != self.bytes_per_char {
            if self.ebcdic {
                return Err(self.xml_problem(&format!("Declared encoding '{}' incompatible with auto-detected physical encoding (EBCDIC variant), can not decode input since actual code page not known", id.as_str())));
            }
            return Err(self.xml_problem(&format!(
                "Declared encoding '{}' uses {bpc} bytes per character; but physical encoding appeared to use {}; cannot decode",
                id.as_str(),
                self.bytes_per_char
            )));
        }
        Ok(())
    }

    fn verify_endian(&self, id: &CsName, bpc: i32, big_endian: bool) -> Res<()> {
        if self.byte_size_found {
            self.verify_encoding(id, bpc)?;
            if big_endian != self.big_endian {
                let s = if big_endian { "big" } else { "little" };
                return Err(self.xml_problem(&format!("Declared encoding '{}' has different endianness ({s} endian) than what physical ordering appeared to be; cannot decode", id.as_str())));
            }
        }
        Ok(())
    }

    fn ensure_loaded(&mut self, minimum: usize) -> bool {
        let mut gotten = self.input_len - self.input_ptr;
        while gotten < minimum {
            let len = self.input_len;
            let cap = self.buf.len();
            let count = self.input.read(&mut self.buf, len, cap - len);
            if count < 1 {
                return false;
            }
            self.input_len += count as usize;
            gotten += count as usize;
        }
        true
    }

    fn load_more(&mut self) -> Res<()> {
        self.input_processed += self.input_len as i64;
        self.input_row_start -= self.input_len as i64;
        self.input_ptr = 0;
        let cap = self.buf.len();
        let n = self.input.read(&mut self.buf, 0, cap);
        self.input_len = n.max(0) as usize;
        if n < 1 {
            return Err(Exc::stream(
                StreamClass::Eof,
                super::error::SUFFIX_IN_XML_DECL,
                Some(self.location()),
            ));
        }
        Ok(())
    }

    fn location(&self) -> Location {
        let mut total = self.input_processed + self.input_ptr as i64;
        let mut col = self.input_ptr as i64 - self.input_row_start;
        if self.bytes_per_char > 1 {
            total /= i64::from(self.bytes_per_char);
            col /= i64::from(self.bytes_per_char);
        }
        Location::new(total - 1, self.input_row, col)
    }

    fn xml_problem(&self, msg: &str) -> Exc {
        Exc::parsing(msg, self.location())
    }

    fn report_null(&self) -> Exc {
        Exc::stream(
            StreamClass::Wstx,
            "Illegal null byte in input stream",
            Some(self.location()),
        )
    }

    /// Port of `InputBootstrapper#reportUnexpectedChar`.
    fn unexpected_char(&self, i: i32, msg: &str) -> Exc {
        let c = i as u16;
        let text = if super::error::is_iso_control(u32::from(c)) {
            format!("Unexpected character (CTRL-CHAR, code {i}){msg}")
        } else {
            format!(
                "Unexpected character '{}' (code {i}){msg}",
                super::error::jchar(c)
            )
        };
        Exc::stream(StreamClass::UnexpectedChar, text, Some(self.location()))
    }

    fn next_byte(&mut self) -> Res<u8> {
        if self.input_ptr >= self.input_len {
            self.load_more()?;
        }
        self.input_ptr += 1;
        Ok(self.buf[self.input_ptr - 1])
    }

    fn pushback(&mut self) {
        if self.bytes_per_char < 0 {
            self.input_ptr = (self.input_ptr as i64 + i64::from(self.bytes_per_char)) as usize;
        } else {
            self.input_ptr -= self.bytes_per_char as usize;
        }
    }

    fn get_next(&mut self) -> Res<i32> {
        if self.bytes_per_char != 1 {
            if self.bytes_per_char == -1 {
                return self.next_translated();
            }
            return self.next_multi_byte();
        }
        Ok(i32::from(self.next_byte()?))
    }

    fn get_next_after_ws(&mut self, req_ws: bool) -> Res<i32> {
        let count = match self.bytes_per_char {
            1 => self.skip_sb_ws()?,
            -1 => self.skip_translated_ws()?,
            _ => self.skip_mb_ws()?,
        };
        if req_ws && count == 0 {
            let c = self.get_next()?;
            return Err(self.unexpected_char(c, ERR_XMLDECL_EXP_SPACE));
        }
        self.get_next()
    }

    fn check_keyword(&mut self, exp: &str) -> Res<i32> {
        let exp = exp.as_bytes();
        for &e in &exp[1..] {
            let c = match self.bytes_per_char {
                1 => {
                    let b = self.next_byte()?;
                    if b == 0 {
                        return Err(self.report_null());
                    }
                    i32::from(b)
                }
                -1 => {
                    let c = self.next_translated()?;
                    if c == 0 {
                        return Err(self.report_null());
                    }
                    c
                }
                _ => {
                    let c = self.next_multi_byte()?;
                    if c == 0 {
                        return Err(self.report_null());
                    }
                    c
                }
            };
            if c != i32::from(e) {
                return Ok(c);
            }
        }
        Ok(0)
    }

    /// Port of `StreamBootstrapper#readQuotedValue` into a 60-char keyword buffer.
    fn read_quoted_value(&mut self, kw: &mut [u16; 60], quote: i32) -> Res<i32> {
        let mut i = 0;
        let len = kw.len();
        while i < len {
            let c = match self.bytes_per_char {
                1 => {
                    let mut b = self.next_byte()?;
                    if b == 0 {
                        return Err(self.report_null());
                    }
                    if b == b'\r' || b == b'\n' {
                        self.skip_sb_lf(b)?;
                        b = b'\n';
                    }
                    i32::from(b)
                }
                n if n > 1 => {
                    let mut c = self.next_multi_byte()?;
                    if c == 13 || c == 10 {
                        self.skip_mb_lf(c)?;
                        c = 10;
                    }
                    c
                }
                _ => {
                    let mut c = self.next_translated()?;
                    if c == 13 || c == 10 {
                        self.skip_translated_lf(c)?;
                        c = 10;
                    }
                    c
                }
            };
            if c == quote {
                return Ok(i as i32);
            }
            kw[i] = c as u16;
            i += 1;
        }
        Ok(-1)
    }

    fn has_xml_decl(&mut self) -> Res<bool> {
        if self.bytes_per_char == 1 {
            if self.ensure_loaded(6) {
                let p = self.input_ptr;
                let b = &self.buf;
                if &b[p..p + 5] == b"<?xml" && b[p + 5] <= 0x20 {
                    self.input_ptr += 6;
                    return Ok(true);
                }
            }
        } else if self.bytes_per_char == -1 {
            if self.ensure_loaded(6) {
                let start = self.input_ptr;
                if self.next_translated()? == 0x3C
                    && self.next_translated()? == 0x3F
                    && self.next_translated()? == 0x78
                    && self.next_translated()? == 0x6D
                    && self.next_translated()? == 0x6C
                    && self.next_translated()? <= 0x20
                {
                    return Ok(true);
                }
                self.input_ptr = start;
            }
        } else if self.ensure_loaded(6 * self.bytes_per_char as usize) {
            let start = self.input_ptr;
            if self.next_multi_byte()? == 0x3C
                && self.next_multi_byte()? == 0x3F
                && self.next_multi_byte()? == 0x78
                && self.next_multi_byte()? == 0x6D
                && self.next_multi_byte()? == 0x6C
                && self.next_multi_byte()? <= 0x20
            {
                return Ok(true);
            }
            self.input_ptr = start;
        }
        Ok(false)
    }

    fn skip_sb_ws(&mut self) -> Res<i32> {
        let mut count = 0;
        loop {
            let b = self.next_byte()?;
            if b > 0x20 {
                self.input_ptr -= 1;
                break;
            }
            if b == b'\r' || b == b'\n' {
                self.skip_sb_lf(b)?;
            } else if b == 0 {
                return Err(self.report_null());
            }
            count += 1;
        }
        Ok(count)
    }

    fn skip_sb_lf(&mut self, lf: u8) -> Res<()> {
        if lf == b'\r' {
            let b = self.next_byte()?;
            if b != b'\n' {
                self.input_ptr -= 1;
            }
        }
        self.input_row += 1;
        self.input_row_start = self.input_ptr as i64;
        Ok(())
    }

    fn next_multi_byte(&mut self) -> Res<i32> {
        let b = self.next_byte()?;
        let b2 = self.next_byte()?;
        let c = if self.bytes_per_char == 2 {
            if self.big_endian {
                (i32::from(b) << 8) | i32::from(b2)
            } else {
                i32::from(b) | (i32::from(b2) << 8)
            }
        } else {
            let b3 = self.next_byte()?;
            let b4 = self.next_byte()?;
            if self.big_endian {
                i32::from_be_bytes([b, b2, b3, b4])
            } else {
                i32::from_be_bytes([b4, b3, b2, b])
            }
        };
        if c == 0 {
            return Err(self.report_null());
        }
        Ok(c)
    }

    fn next_translated(&mut self) -> Res<i32> {
        let b = self.next_byte()?;
        Ok(cp037(b))
    }

    fn skip_mb_ws(&mut self) -> Res<i32> {
        let mut count = 0;
        loop {
            let c = self.next_multi_byte()?;
            if c > 0x20 {
                self.input_ptr -= self.bytes_per_char as usize;
                break;
            }
            if c == 13 || c == 10 {
                self.skip_mb_lf(c)?;
            } else if c == 0 {
                return Err(self.report_null());
            }
            count += 1;
        }
        Ok(count)
    }

    fn skip_translated_ws(&mut self) -> Res<i32> {
        let mut count = 0;
        loop {
            let c = self.next_translated()?;
            if c > 0x20 && c != 0x85 {
                self.input_ptr -= 1;
                break;
            }
            if c == 13 || c == 10 {
                self.skip_translated_lf(c)?;
            } else if c == 0 {
                return Err(self.report_null());
            }
            count += 1;
        }
        Ok(count)
    }

    fn skip_mb_lf(&mut self, lf: i32) -> Res<()> {
        if lf == 13 {
            let c = self.next_multi_byte()?;
            if c != 10 {
                self.input_ptr -= self.bytes_per_char as usize;
            }
        }
        self.input_row += 1;
        self.input_row_start = self.input_ptr as i64;
        Ok(())
    }

    fn skip_translated_lf(&mut self, lf: i32) -> Res<()> {
        if lf == 13 {
            let c = self.next_translated()?;
            if c != 10 {
                self.input_ptr -= 1;
            }
        }
        self.input_row += 1;
        self.input_row_start = self.input_ptr as i64;
        Ok(())
    }

    /// Port of `InputBootstrapper#readXmlDecl`.
    fn read_xml_decl(&mut self, is_main_doc: bool, xml_version: i32) -> Res<()> {
        let mut c = self.get_next_after_ws(false)?;
        if c != i32::from(b'v') {
            if is_main_doc {
                return Err(self.unexpected_char(c, ERR_XMLDECL_KW_VERSION));
            }
        } else {
            self.declared_version = self.read_xml_version()?;
            c = self.get_ws_or_char(i32::from(b'?'))?;
        }
        let this_is_11 = self.declared_version == XML_V_11;
        if xml_version != XML_V_UNKNOWN {
            self.xml11_handling = xml_version == XML_V_11;
            if this_is_11 && !self.xml11_handling {
                return Err(self.xml_problem(
                    "XML 1.0 document can not refer to XML 1.1 parsed external entities",
                ));
            }
        } else {
            self.xml11_handling = this_is_11;
        }
        if c != i32::from(b'e') {
            if !is_main_doc {
                return Err(self.unexpected_char(c, ERR_XMLDECL_KW_ENCODING));
            }
        } else {
            self.found_encoding = Some(self.read_xml_encoding()?);
            c = self.get_ws_or_char(i32::from(b'?'))?;
        }
        if is_main_doc && c == i32::from(b's') {
            self.standalone = Some(self.read_xml_standalone()?);
            c = self.get_ws_or_char(i32::from(b'?'))?;
        }
        if c != i32::from(b'?') {
            return Err(self.unexpected_char(c, ERR_XMLDECL_END_MARKER));
        }
        c = self.get_next()?;
        if c != i32::from(b'>') {
            return Err(self.unexpected_char(c, ERR_XMLDECL_END_MARKER));
        }
        Ok(())
    }

    fn read_keyword_value(&mut self, keyword: &str) -> Res<([u16; 60], i32)> {
        let c = self.check_keyword(keyword)?;
        if c != 0 {
            return Err(self.unexpected_char(c, keyword));
        }
        let c = self.handle_eq(keyword)?;
        let mut kw = [0u16; 60];
        let len = self.read_quoted_value(&mut kw, c)?;
        Ok((kw, len))
    }

    fn got_desc(kw: &[u16; 60], len: i32) -> String {
        match usize::try_from(len) {
            Err(_) => format!("'{}[..]'", String::from_utf16_lossy(kw)),
            Ok(0) => "<empty>".to_owned(),
            Ok(len) => format!("'{}'", String::from_utf16_lossy(&kw[..len])),
        }
    }

    fn read_xml_version(&mut self) -> Res<i32> {
        let (kw, len) = self.read_keyword_value("version")?;
        if len == 3 && kw[0] == u16::from(b'1') && kw[1] == u16::from(b'.') {
            if kw[2] == u16::from(b'0') {
                return Ok(XML_V_10);
            }
            if kw[2] == u16::from(b'1') {
                return Ok(XML_V_11);
            }
        }
        let got = Self::got_desc(&kw, len);
        Err(self.pseudo_attr_problem("version", Some(&got), Some(("1.0", "1.1"))))
    }

    fn read_xml_encoding(&mut self) -> Res<String> {
        let (kw, len) = self.read_keyword_value("encoding")?;
        if len == 0 {
            return Err(self.pseudo_attr_problem("encoding", None, None));
        }
        if len < 0 {
            return Ok(String::from_utf16_lossy(&kw));
        }
        Ok(String::from_utf16_lossy(&kw[..len as usize]))
    }

    fn read_xml_standalone(&mut self) -> Res<String> {
        let (kw, len) = self.read_keyword_value("standalone")?;
        if len == 2 && kw[0] == u16::from(b'n') && kw[1] == u16::from(b'o') {
            return Ok("no".to_owned());
        }
        if len == 3
            && kw[0] == u16::from(b'y')
            && kw[1] == u16::from(b'e')
            && kw[2] == u16::from(b's')
        {
            return Ok("yes".to_owned());
        }
        let got = Self::got_desc(&kw, len);
        Err(self.pseudo_attr_problem("standalone", Some(&got), Some(("yes", "no"))))
    }

    fn handle_eq(&mut self, attr: &str) -> Res<i32> {
        let mut c = self.get_next_after_ws(false)?;
        if c != i32::from(b'=') {
            return Err(self.unexpected_char(c, &format!("{ERR_XMLDECL_EXP_EQ}'{attr}'")));
        }
        c = self.get_next_after_ws(false)?;
        if c != i32::from(b'"') && c != i32::from(b'\'') {
            return Err(self.unexpected_char(c, &format!("{ERR_XMLDECL_EXP_ATTRVAL}'{attr}'")));
        }
        Ok(c)
    }

    fn get_ws_or_char(&mut self, ok: i32) -> Res<i32> {
        let c = self.get_next()?;
        if c == ok {
            return Ok(c);
        }
        if c > 0x20 {
            return Err(self.unexpected_char(
                c,
                &format!("; expected either '{}' or white space", ok as u8 as char),
            ));
        }
        if c == 10 || c == 13 {
            self.pushback();
        }
        self.get_next_after_ws(false)
    }

    fn pseudo_attr_problem(&self, attr: &str, got: Option<&str>, exp: Option<(&str, &str)>) -> Exc {
        let exp = exp.map_or(String::new(), |(a, b)| {
            format!("; expected \"{a}\" or \"{b}\"")
        });
        match got {
            None | Some("") => {
                self.xml_problem(&format!("Missing XML pseudo-attribute '{attr}' value{exp}"))
            }
            Some(got) => self.xml_problem(&format!(
                "Invalid XML pseudo-attribute '{attr}' value {got}{exp}"
            )),
        }
    }
}

fn weird_ucs4(kind: &str) -> Exc {
    char_conversion(format!("Unsupported UCS-4 endianness ({kind}) detected"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn charset_names() {
        assert_eq!(normalize("utf8"), CsName::Utf8);
        assert_eq!(normalize("UTF_16"), CsName::Utf16);
        assert_eq!(normalize("cp1252"), CsName::Other("IBM1252".into()));
        assert_eq!(
            normalize("windows-1252"),
            CsName::Other("windows-1252".into())
        );
        assert_eq!(normalize("iso-latin1"), CsName::IsoLatin1);
        assert_eq!(normalize("csUnicode"), CsName::Utf16);
        assert_eq!(normalize("ISO-10646-UCS-2"), CsName::Utf16);
        // Only letters and `Nd` digits of the BMP are kept, as by Java's `isLetterOrDigit`.
        assert_eq!(
            normalize("cp1\u{2082}2\u{BD}"),
            CsName::Other("IBM12".into())
        );
        assert_eq!(
            normalize("cp\u{966}\u{1D7D8}"),
            CsName::Other("IBM\u{966}".into())
        );
        // Compared per character, as by Java's `Character#toLowerCase(char)`: `İ` is `i`.
        assert_eq!(normalize("asc\u{130}i"), CsName::UsAscii);
        // Upper-cased per character, as by Java's `Character#toUpperCase(char)`: `ß` stays.
        assert_eq!(
            normalize("cp-a\u{DF}b"),
            CsName::Other("IBMA\u{DF}B".into())
        );
    }

    fn read_all(bytes: &[u8]) -> Res<(Vec<u16>, StreamBootstrapper)> {
        let mut recycler = Recycler::default();
        let mut bs = StreamBootstrapper::new(ByteStream::new(std::rc::Rc::from(bytes)));
        let mut reader = bs.bootstrap_input(&mut recycler, true, XML_V_UNKNOWN)?;
        let mut out = Vec::new();
        let mut buf = vec![0u16; INPUT_BUFFER_LENGTH];
        loop {
            let n = reader.read(&mut buf, 0, INPUT_BUFFER_LENGTH)?;
            if n < 0 {
                return Ok((out, bs));
            }
            out.extend_from_slice(&buf[..n as usize]);
        }
    }

    #[test]
    fn declarations_and_boms() {
        let (text, bs) =
            read_all(b"<?xml version='1.1' encoding=\"ISO-8859-1\"?><a>\xe9</a>").unwrap();
        assert_eq!(String::from_utf16_lossy(&text), "<a>\u{e9}</a>");
        assert!(bs.declared_xml11());
        assert_eq!(bs.input_encoding.as_deref(), Some("ISO-8859-1"));

        let utf16: Vec<u8> = [0xFE, 0xFF]
            .into_iter()
            .chain("<a>\u{1F600}</a>".encode_utf16().flat_map(u16::to_be_bytes))
            .collect();
        let (text, bs) = read_all(&utf16).unwrap();
        assert_eq!(String::from_utf16_lossy(&text), "<a>\u{1F600}</a>");
        assert_eq!(bs.input_encoding.as_deref(), Some("UTF-16BE"));

        let (text, _) = read_all("\u{FEFF}<a>\u{20AC}</a>".as_bytes()).unwrap();
        assert_eq!(String::from_utf16_lossy(&text), "<a>\u{20AC}</a>");
    }

    #[test]
    fn invalid_utf8() {
        let err = read_all(b"<a>\xff</a>").err().unwrap();
        assert_eq!(
            err.message(),
            "Invalid UTF-8 start byte 0xff (at char #4, byte #-1)"
        );
        assert!(read_all(b"<?xml version='2.0'?><a/>").is_err());
        assert!(read_all(b"<?xml version='1.0' encoding='no-such-charset'?><a/>").is_err());
    }
}
