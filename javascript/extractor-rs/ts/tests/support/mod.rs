//! Reading TypeScript inputs the way the Java extractor's parser wrapper did.

use std::path::Path;

/// Reads a source file like TypeScript's `ts.sys.readFile`, as the Java extractor's parser wrapper
/// did.
///
/// A UTF-16 (LE or BE) or UTF-8 byte order mark selects and is stripped from the decoding,
/// otherwise the file is UTF-8. Invalid sequences become U+FFFD.
// Port of `ts.sys.readFile` (TypeScript 5.9 `sys.ts#readFileWorker`), as used by
// javascript/extractor/lib/typescript/src/main.ts#parseSingleFile.
pub fn read_source(path: &Path) -> std::io::Result<String> {
    let bytes = std::fs::read(path)?;
    Ok(decode_source(&bytes))
}

pub fn decode_source(bytes: &[u8]) -> String {
    let utf16 = |rest: &[u8], from: fn([u8; 2]) -> u16| {
        let units: Vec<u16> = rest.as_chunks::<2>().0.iter().map(|&c| from(c)).collect();
        String::from_utf16_lossy(&units)
    };
    match bytes {
        [0xfe, 0xff, rest @ ..] => utf16(rest, u16::from_be_bytes),
        [0xff, 0xfe, rest @ ..] => utf16(rest, u16::from_le_bytes),
        [0xef, 0xbb, 0xbf, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        _ => String::from_utf8_lossy(bytes).into_owned(),
    }
}
