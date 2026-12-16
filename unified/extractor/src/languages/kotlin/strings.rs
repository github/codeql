use super::Context;
use codeql_extractor::extractor::desugaring;
use extractor_common::trap;

pub(super) fn write_values(
    context: &Context,
    labels: &desugaring::OutputLabels,
    writer: &mut trap::Writer,
) -> Result<(), String> {
    for (node, value) in context.strings.borrow().iter() {
        let labels = labels
            .get(node)
            .ok_or_else(|| format!("Kotlin string literal {} was not emitted", node.0))?;
        for label in labels {
            writer.add_tuple(
                "unified_string_literal_interpreted",
                [(*label).into(), value.clone().into()],
            );
        }
    }
    Ok(())
}

// Kotlin unicode escapes denote UTF-16 code units, not Unicode scalar values.
// Adjacent escapes may together encode a single non-BMP character.
pub(super) fn interpret<'a>(parts: impl Iterator<Item = (bool, &'a str)>) -> Option<String> {
    let mut units = Vec::new();
    for (escaped, text) in parts {
        if !escaped {
            units.extend(text.encode_utf16());
            continue;
        }
        units.push(match text.strip_prefix('\\')? {
            "n" => 10,
            "r" => 13,
            "t" => 9,
            "b" => 8,
            "\"" => 34,
            "'" => 39,
            "\\" => 92,
            "$" => 36,
            hex if hex.len() == 5 && hex.starts_with('u') => {
                u16::from_str_radix(&hex[1..], 16).ok()?
            }
            _ => return None,
        });
    }
    String::from_utf16(&units).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interprets_only_escape_entries() {
        let parts = [
            (false, r"\n"),
            (true, r"\n"),
            (true, r"\uD83D"),
            (true, r"\uDE80"),
        ];
        assert_eq!(interpret(parts.into_iter()).as_deref(), Some("\\n\n🚀"));
        assert!(interpret([(true, r"\q")].into_iter()).is_none());
    }
}
