//! Shared helpers of the differential tests against JSON fixtures.

/// Reads the JSON string at the start of `s` as UTF-16 code units (which may include unpaired
/// surrogates) and returns them with the rest of `s`.
pub fn read_str(s: &str) -> Option<(Vec<u16>, &str)> {
    let mut chars = s.strip_prefix('"')?.char_indices();
    let mut res = Vec::new();
    while let Some((i, c)) = chars.next() {
        match c {
            '"' => return Some((res, &s[i + 2..])),
            '\\' => {
                let unit = match chars.next()?.1 {
                    'u' => {
                        let hex: String = chars.by_ref().take(4).map(|(_, c)| c).collect();
                        u16::from_str_radix(&hex, 16).ok()?
                    }
                    'n' => 0xA,
                    'r' => 0xD,
                    't' => 0x9,
                    'b' => 0x8,
                    'f' => 0xC,
                    c => u16::try_from(u32::from(c)).ok()?,
                };
                res.push(unit);
            }
            c => res.extend_from_slice(c.encode_utf16(&mut [0; 2])),
        }
    }
    None
}
