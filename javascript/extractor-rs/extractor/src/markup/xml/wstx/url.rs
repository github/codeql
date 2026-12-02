// Derived from Woodstox 3.2.4 (wstx-asl), Copyright (c) 2004- Tatu Saloranta, licensed under the
// Apache License, Version 2.0 (see the crate's NOTICE file): com.ctc.wstx.util.URLUtil.

//! The `java.net.MalformedURLException`s of `new URL(spec)` that `URLUtil#urlFromSystemId`
//! can run into.
//!
//! Woodstox turns a DOCTYPE's system id into a URL; only the failure matters, which is rethrown
//! as an `IOException`. Characterised black-box against the bundled JDK.

use codeql_js_java::string::trim;

use super::error::{Exc, Res};

/// The protocols the JDK has URL stream handlers for.
const KNOWN_PROTOCOLS: &[&str] = &[
    "file", "ftp", "http", "https", "jar", "jmod", "jrt", "mailto",
];

/// Port of `URLUtil#urlFromSystemId(String)` without a context URL: a system id whose first
/// colon is at index 3 to 8 is parsed as a URL, anything else is a file path.
pub fn url_from_system_id(sys_id: &str) -> Res<()> {
    let colon = sys_id.find(':').map(|i| sys_id[..i].encode_utf16().count());
    if !colon.is_some_and(|ix| (3..=8).contains(&ix)) {
        return Ok(());
    }
    parse_url(sys_id).map_err(|detail| {
        Exc::io(
            "IOException",
            format!("[resolving systemId '{sys_id}']: java.net.MalformedURLException: {detail}"),
        )
    })
}

/// `new URL(spec)`: the exception message, if it fails. A `jar:` URL contains another URL,
/// which is parsed in turn.
fn parse_url(spec: &str) -> Result<(), String> {
    let mut spec = spec;
    let mut nested = false;
    loop {
        let result = parse_one(spec);
        match result {
            Ok(Some(inner)) => {
                spec = inner;
                nested = true;
            }
            Ok(None) => return Ok(()),
            Err(_) if nested => return Err("invalid url:".to_owned()),
            Err(e) => return Err(e),
        }
    }
}

/// Parses one URL; a `jar:` URL yields the URL it contains.
fn parse_one(spec: &str) -> Result<Option<&str>, String> {
    let s = trim(spec);
    let s = match s.get(..4) {
        Some(p) if p.eq_ignore_ascii_case("url:") => &s[4..],
        _ => s,
    };
    let mut protocol = None;
    if !s.starts_with('#') {
        for (i, c) in s.char_indices() {
            if c == '/' {
                break;
            }
            if c == ':' {
                let p = s[..i].to_ascii_lowercase();
                let valid = p.starts_with(|c: char| c.is_ascii_alphabetic())
                    && p.chars()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '+' | '-'));
                if valid {
                    protocol = Some((p, &s[i + 1..]));
                }
                break;
            }
        }
    }
    let Some((protocol, rest)) = protocol else {
        return Err(format!("no protocol: {spec}"));
    };
    if !KNOWN_PROTOCOLS.contains(&protocol.as_str()) {
        return Err(format!("unknown protocol: {protocol}"));
    }
    // The fragment is not part of what the handler parses.
    let rest = rest.split('#').next().unwrap_or("");
    match protocol.as_str() {
        "jar" => match rest.find("!/") {
            Some(bang) => Ok(Some(&rest[..bang])),
            None => Err("no !/ in spec".to_owned()),
        },
        "mailto" => Ok(None),
        _ => match rest.strip_prefix("//") {
            Some(after) => {
                let end = after.find(['/', '?']).unwrap_or(after.len());
                check_authority(&after[..end]).map(|()| None)
            }
            None => Ok(None),
        },
    }
}

/// How the JDK names an illegal character.
fn char_name(c: char) -> String {
    match c {
        '\n' => "LF".to_owned(),
        '\r' => "CR".to_owned(),
        c if (c as u32) < 0x20 || c == '\x7f' => format!("control char (code={})", c as u32),
        c => format!("'{c}'"),
    }
}

/// The authority checks of `URLStreamHandler#parseURL`: port, host, then user info.
fn check_authority(authority: &str) -> Result<(), String> {
    let (user_info, host_port) = match authority.find('@') {
        // Several `@`s: not a server-based authority, nothing is checked.
        Some(i) if authority.rfind('@') != Some(i) => return Ok(()),
        Some(i) => (Some(&authority[..i]), &authority[i + 1..]),
        None => (None, authority),
    };
    let (host, port) = if host_port.starts_with('[') {
        let Some(close) = host_port.find(']') else {
            return Err(format!("Invalid authority field: {authority}"));
        };
        let host = &host_port[..=close];
        let after = &host_port[close + 1..];
        let port = match after.strip_prefix(':') {
            Some(p) => Some(p),
            None if after.is_empty() => None,
            None => return Err(format!("Invalid authority field: {authority}")),
        };
        if !is_ipv6_literal(&host[1..host.len() - 1]) {
            return Err(format!("Invalid host: {host}"));
        }
        (None, port)
    } else {
        match host_port.find(':') {
            Some(i) => (Some(&host_port[..i]), Some(&host_port[i + 1..])),
            None => (Some(host_port), None),
        }
    };
    if let Some(port) = port.filter(|p| !p.is_empty()) {
        check_port(port)?;
    }
    if let Some(host) = host
        && let Some(c) = host
            .chars()
            .find(|&c| (c as u32) < 0x20 || c == '\x7f' || " \"<>[\\]^`{|}".contains(c))
    {
        return Err(format!("Illegal character found in host: {}", char_name(c)));
    }
    if let Some(c) = user_info.and_then(|u| u.chars().find(|&c| (c as u32) < 0x20 || c == '\x7f')) {
        return Err(format!(
            "Illegal character found in user-info: {}",
            char_name(c)
        ));
    }
    Ok(())
}

/// The port parse: an optional sign and decimal digits fitting an `int`, at least -1.
fn check_port(port: &str) -> Result<(), String> {
    let chars: Vec<char> = port.chars().collect();
    let err = |i: usize| format!("Error at index {i} in: \"{port}\"");
    let (negative, start) = match chars[0] {
        '-' => (true, 1),
        '+' => (false, 1),
        _ => (false, 0),
    };
    if start == chars.len() {
        return Err(err(start));
    }
    let mut value: i64 = 0;
    for (i, c) in chars.iter().enumerate().skip(start) {
        let Some(d) = c.to_digit(10) else {
            return Err(err(i));
        };
        value = value * 10 + i64::from(d);
        if value > i64::from(i32::MAX) + i64::from(negative) {
            return Err(err(i));
        }
    }
    let value = if negative { -value } else { value };
    if value < -1 {
        return Err(format!("Invalid port number :{value}"));
    }
    Ok(())
}

/// Whether `s` is an IPv6 address (with an optional trailing IPv4 part and zone id).
fn is_ipv6_literal(s: &str) -> bool {
    let addr = s.split('%').next().unwrap_or("");
    let (head, tail) = match addr.find("::") {
        Some(i) => (&addr[..i], Some(&addr[i + 2..])),
        None => (addr, None),
    };
    if tail.is_some_and(|t| t.contains("::")) {
        return false;
    }
    let mut groups = 0;
    let parts: Vec<&str> = [head, tail.unwrap_or("")]
        .iter()
        .flat_map(|p| {
            if p.is_empty() {
                vec![]
            } else {
                p.split(':').collect()
            }
        })
        .collect();
    for (i, part) in parts.iter().enumerate() {
        if part.contains('.') {
            // An IPv4 suffix, only at the very end.
            let ok = i == parts.len() - 1
                && part.split('.').count() == 4
                && part
                    .split('.')
                    .all(|o| !o.is_empty() && o.len() <= 3 && o.parse::<u8>().is_ok());
            if !ok {
                return false;
            }
            groups += 2;
        } else if part.is_empty() || part.len() > 4 || !part.chars().all(|c| c.is_ascii_hexdigit())
        {
            return false;
        } else {
            groups += 1;
        }
    }
    if tail.is_some() {
        groups < 8
    } else {
        groups == 8
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jdk_url_errors() {
        let cases = [
            ("http://www.w3.org/x.dtd", None),
            (
                "http://www.a b.org/x",
                Some("Illegal character found in host: ' '"),
            ),
            (
                "http://www.a\rb.org/x",
                Some("Illegal character found in host: CR"),
            ),
            ("http://host:abc/x", Some("Error at index 0 in: \"abc\"")),
            (
                "http://h:2147483648/x",
                Some("Error at index 9 in: \"2147483648\""),
            ),
            ("http://h:-2/x", Some("Invalid port number :-2")),
            ("http://h:-1/x", None),
            ("http://[::1/x", Some("Invalid authority field: [::1")),
            ("http://[1.2.3.4]/x", Some("Invalid host: [1.2.3.4]")),
            ("http://[::ffff:1.2.3.4]/x", None),
            (
                "http://a\nb@h/x",
                Some("Illegal character found in user-info: LF"),
            ),
            ("http://a@h@[::1/x", None),
            ("urn:x", Some("unknown protocol: urn")),
            ("abc/d:ef", Some("no protocol: abc/d:ef")),
            ("1ab:x", Some("no protocol: 1ab:x")),
            ("jar:x", Some("no !/ in spec")),
            ("mailto:a<b", None),
            ("http://h#a<b", None),
        ];
        for (spec, expected) in cases {
            assert_eq!(parse_url(spec).err().as_deref(), expected, "{spec}");
        }
    }
}
