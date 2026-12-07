//! Table-driven decoding of the multi-byte and stateful charsets.
//!
//! Each decoder state has a trie over the next input bytes (see `N` and `S`); a leaf says how
//! many bytes the JVM's decoder consumes, what it outputs and which state it continues in. The
//! tries are derived from the JVM by `gen/GenCharsets.java`.

use std::sync::OnceLock;

use super::{Kind, N, NO_ROW, S, Sink, State, T, tables};

/// Row cells at or above this code point are escapes to specials.
pub(super) const ESCAPE_BASE: u32 = 0xF0000;

/// `S::Leaf` next state meaning "stay in the current state".
pub(super) const STAY: u16 = 0xFFFF;

/// Pool code point `REPEAT + n` repeats the previous code point n more times.
const REPEAT: u32 = 0x10_0000;

/// Pool code point `INCREMENT + n` continues with the n code points after the previous one.
const INCREMENT: u32 = 0x10_8000;

/// Rows of next states encode `STAY` as this code point and state `s` as one plus `s`.
const NEXT_BASE: u32 = 0x100;

/// The expanded `tables::POOL`, with `tables::COPIES` inserted.
fn pool() -> &'static [char] {
    static POOL: OnceLock<Vec<char>> = OnceLock::new();
    POOL.get_or_init(|| {
        let mut pool: Vec<char> = Vec::with_capacity(tables::POOL.len());
        let mut copies = tables::COPIES.iter().peekable();
        let mut chars = tables::POOL.chars();
        loop {
            while let Some(&(_, from, len)) = copies.next_if(|copy| copy.0 as usize == pool.len()) {
                pool.extend_from_within(from as usize..(from + len) as usize);
            }
            let Some(c) = chars.next() else {
                break pool;
            };
            let (run, step) = match u32::from(c) {
                m @ INCREMENT.. => (m - INCREMENT, 1),
                m @ REPEAT.. => (m - REPEAT, 0),
                _ => {
                    pool.push(c);
                    continue;
                }
            };
            let mut prev = pool.last().copied().map_or(0, u32::from);
            for _ in 0..run {
                prev += step;
                pool.push(char::from_u32(prev).unwrap_or(char::REPLACEMENT_CHARACTER));
            }
        }
    })
}

fn push_text(pool: &[char], T(start, len): T, out: &mut impl Sink) {
    let start = start as usize;
    for &c in &pool[start..start + len as usize] {
        out.push_char(c);
    }
}

enum Step<'a> {
    Cell(char),
    Special(&'a S),
}

fn step<'a>(pool: &[char], node: &N, b: u8) -> Step<'a> {
    let &N(lo, hi, _, _, _, row, sbase, _) = node;
    let sbase = sbase as usize;
    if (lo..=hi).contains(&b) {
        let c = pool[row as usize + usize::from(b - lo)];
        match u32::from(c).checked_sub(ESCAPE_BASE) {
            Some(k) => Step::Special(&tables::SPECIALS[sbase + k as usize]),
            None => Step::Cell(c),
        }
    } else {
        Step::Special(&tables::SPECIALS[sbase])
    }
}

/// The state after the cell for byte `b` of `node`.
fn next_state(pool: &[char], node: &N, b: u8) -> u16 {
    if node.4 == NO_ROW {
        return node.3;
    }
    match u32::from(pool[node.4 as usize + usize::from(b - node.0)]) - NEXT_BASE {
        0 => STAY,
        s => (s - 1) as u16,
    }
}

/// Decodes `bytes` with the decoder whose states are `states` (state 0 is the initial state).
pub(super) fn decode(states: &[State], bytes: &[u8], out: &mut impl Sink) {
    run(states, bytes, out, true);
}

/// How far a decoder got without the end of input; see `run`.
struct Trial {
    consumed: usize,
    malformed: bool,
}

/// Decodes `bytes`. Without `eof`, decoding stops (like `CharsetDecoder#decode` with
/// `CodingErrorAction.REPORT` and `endOfInput` false) at malformed or unmappable input, or before
/// an incomplete sequence at the end.
fn run(states: &[State], bytes: &[u8], out: &mut impl Sink, eof: bool) -> Trial {
    let pool = pool();
    let replacement =
        |text: &T| text.1 == 1 && pool[text.0 as usize] == char::REPLACEMENT_CHARACTER;
    let stop = |consumed, malformed| Trial {
        consumed,
        malformed,
    };
    let mut state = 0;
    let mut i = 0;
    'outer: loop {
        let State(root, flush) = &states[state];
        if i == bytes.len() {
            if eof {
                push_text(pool, *flush, out);
            }
            return stop(i, false);
        }
        let mut node = &tables::NODES[*root as usize];
        let mut j = i;
        loop {
            let Some(&b) = bytes.get(j) else {
                if eof {
                    push_text(pool, node.7, out);
                }
                return stop(i, false);
            };
            match step(pool, node, b) {
                Step::Cell(c) => {
                    if !eof && c == char::REPLACEMENT_CHARACTER {
                        return stop(i, true);
                    }
                    out.push_char(c);
                    i += usize::from(node.2);
                    let next = next_state(pool, node, b);
                    if next != STAY {
                        state = usize::from(next);
                    }
                    continue 'outer;
                }
                Step::Special(S::Child(k)) => {
                    node = &tables::NODES[*k as usize];
                    j += 1;
                }
                Step::Special(S::Leaf(consume, next, text)) => {
                    if !eof && replacement(text) {
                        return stop(i, true);
                    }
                    push_text(pool, *text, out);
                    i += usize::from(*consume);
                    if *next != STAY {
                        state = usize::from(*next);
                    }
                    continue 'outer;
                }
                Step::Special(S::Gb4) => {
                    let Some((c, len)) = gb18030_four_byte(&bytes[i..]) else {
                        out.push_char(char::REPLACEMENT_CHARACTER);
                        return stop(bytes.len(), false);
                    };
                    out.push_char(c);
                    i += len;
                    continue 'outer;
                }
            }
        }
    }
}

/// Counts the characters x-JISAutoDetect's heuristic looks at.
#[derive(Default)]
struct KanaCount {
    hiragana: usize,
    half_width_katakana: usize,
}

impl Sink for KanaCount {
    fn push_char(&mut self, c: char) {
        match c {
            '\u{3040}'..='\u{309F}' => self.hiragana += 1,
            '\u{FF65}'..='\u{FF9F}' => self.half_width_katakana += 1,
            _ => {}
        }
    }
}

fn machine_of(id: u8) -> &'static [State] {
    match tables::CHARSETS[usize::from(id)].1 {
        Kind::Machine(m) => tables::MACHINES[m],
        _ => &[],
    }
}

/// Decodes x-JISAutoDetect: leading plain ASCII, then the rest as ISO-2022-JP, EUC-JP or
/// `Shift_JIS` (windows-31j on Windows, like the JVM), whichever the rest looks like.
///
/// Reimplements the observable behaviour of the JVM's `x-JISAutoDetect` decoder (characterised
/// black-box on Linux by decoding random and structured inputs with it).
pub(super) fn decode_jis_auto_detect(bytes: &[u8], out: &mut impl Sink) {
    let lead = bytes
        .iter()
        .position(|&b| b >= 0x80 || b == 0x1B)
        .unwrap_or(bytes.len());
    for &b in &bytes[..lead] {
        out.push_char(char::from(b));
    }
    let rest = &bytes[lead..];
    if rest.is_empty() {
        return;
    }
    let (iso2022jp, euc_jp, shift_jis) = (
        machine_of(tables::ISO_2022_JP),
        machine_of(tables::EUC_JP),
        machine_of(if cfg!(windows) {
            tables::WINDOWS_31J
        } else {
            tables::SHIFT_JIS
        }),
    );
    let chosen = if !run(iso2022jp, rest, &mut KanaCount::default(), false).malformed {
        iso2022jp
    } else {
        let mut kana = KanaCount::default();
        let euc = run(euc_jp, rest, &mut kana, false);
        let sjis = run(shift_jis, rest, &mut KanaCount::default(), false);
        if euc.malformed {
            shift_jis
        } else if sjis.malformed || euc.consumed > sjis.consumed {
            euc_jp
        } else if euc.consumed < sjis.consumed {
            shift_jis
        } else {
            // Japanese text in EUC-JP has hiragana or half-width katakana.
            if kana.hiragana >= 2 || kana.half_width_katakana >= 2 {
                euc_jp
            } else {
                shift_jis
            }
        }
    };
    decode(chosen, rest, out);
}

/// Decodes a GB18030 four-byte sequence `b1 b2 b3 b4` (`b1` and `b2` are known to start one):
/// returns the output and the number of bytes consumed, or `None` if the input ends early (one
/// U+FFFD for the rest of the input).
fn gb18030_four_byte(rest: &[u8]) -> Option<(char, usize)> {
    let &[b1, b2, b3, b4, ..] = rest else {
        return None;
    };
    if !(0x81..=0xFE).contains(&b3) {
        return Some((char::REPLACEMENT_CHARACTER, 3));
    }
    if !(0x30..=0x39).contains(&b4) {
        return Some((char::REPLACEMENT_CHARACTER, 4));
    }
    let index = (((u32::from(b1) - 0x81) * 10 + (u32::from(b2) - 0x30)) * 126
        + (u32::from(b3) - 0x81))
        * 10
        + (u32::from(b4) - 0x30);
    let ranges = &tables::GB18030_RANGES;
    let c = ranges
        .partition_point(|&(start, _, _)| start <= index)
        .checked_sub(1)
        .map(|k| ranges[k])
        .filter(|&(start, _, len)| index < start + len)
        .and_then(|(start, cp, _)| char::from_u32(cp + (index - start)))
        .unwrap_or(char::REPLACEMENT_CHARACTER);
    Some((c, 4))
}
