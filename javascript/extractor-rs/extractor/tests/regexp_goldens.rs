//! The regular expression facts of the JSX text in the `ts/tsx.tsx` golden TRAP, which the
//! extractor does not produce (see `trap_goldens.rs`). JSX text is a string literal with an empty
//! raw text, which `ASTExtractor` still parses speculatively as a regular expression, using the
//! source map of the raw text from the literal's start.

use std::path::PathBuf;
use std::sync::Arc;

use codeql_js_extractor::extract::regexp::extract;
use codeql_js_extractor::extract::source_map::{Position, SourceMap, make_string_literal_offsets};
use codeql_js_trap::{LocationManager, TrapWriter};

#[test]
fn jsx_text() {
    for (value, (line, column), location) in [
        ("\n  ", (2, 3), "2,4,2,6"),
        ("\n  ", (3, 3), "3,4,3,6"),
        ("\n", (4, 1), "4,2,4,2"),
    ] {
        let mut tw = TrapWriter::in_memory(Arc::default());
        let file = tw.fresh_label();
        let mut lm = LocationManager::new(PathBuf::from("tsx.tsx"), file);
        let parent = tw.fresh_label();
        let source_map = SourceMap::from_text(&[])
            .offset_by(0, make_string_literal_offsets(&[]))
            .with_start_pos(Position::new(line, column, 0));
        let pattern: Vec<u16> = value.encode_utf16().collect();
        extract(&mut tw, &mut lm, &pattern, &source_map, parent, true, "").unwrap();
        assert_eq!(
            String::from_utf8(tw.finish().unwrap()).unwrap(),
            format!(
                "#10000=*\n#10001=*\n#10002=*\nregexpterm(#10002,14,#10001,0,\"{value}\")\n\
                 #10003=@\"loc,{{#10000}},{location}\"\nlocations_default(#10003,#10000,{location})\n\
                 hasLocation(#10002,#10003)\nregexp_const_value(#10002,\"{value}\")\n"
            )
        );
    }
}
