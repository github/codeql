//! Location tuples for one source file.
//!
//! Port of `com.semmle.js.extractor.LocationManager`, minus the parts that need the AST or a
//! `SourceMap` (callers pass line and column numbers instead).

use std::collections::HashSet;
use std::hash::BuildHasherDefault;
use std::path::{Path, PathBuf};

use crate::lru::FxHasher;
use crate::writer::{Label, TrapWriter, Value};

/// Translates positions relative to a snippet into absolute file positions and emits
/// `locations_default` and `hasLocation` tuples.
///
/// The `locations_default` tuple for a location label is emitted once per `LocationManager`;
/// managers derived with [`LocationManager::starting_at`] start afresh, as in Java.
#[derive(Debug)]
pub struct LocationManager {
    source_file: PathBuf,
    file_label: Label,
    start_line: i32,
    start_column: i32,
    emitted: HashSet<Label, BuildHasherDefault<FxHasher>>,
    has_location: &'static str,
}

impl LocationManager {
    pub fn new(source_file: PathBuf, file_label: Label) -> Self {
        LocationManager {
            source_file,
            file_label,
            start_line: 1,
            start_column: 1,
            emitted: HashSet::default(),
            has_location: "hasLocation",
        }
    }

    /// A manager for the same file whose locations are relative to the given 1-based position
    /// (itself relative to this manager's start). Port of `LocationManager#startingAt`.
    #[must_use]
    pub fn starting_at(&self, line: i32, column: i32) -> Self {
        let mut copy = LocationManager::new(self.source_file.clone(), self.file_label);
        copy.start_line = self.start_line;
        copy.start_column = self.start_column;
        if line == 1 {
            copy.start_column += column - 1;
        } else {
            copy.start_line += line - 1;
            copy.start_column = column;
        }
        copy
    }

    pub fn source_file(&self) -> &Path {
        &self.source_file
    }

    pub fn file_label(&self) -> Label {
        self.file_label
    }

    pub fn start_line(&self) -> i32 {
        self.start_line
    }

    pub fn start_column(&self) -> i32 {
        self.start_column
    }

    pub fn set_start(&mut self, line: i32, column: i32) {
        self.start_line = line;
        self.start_column = column;
    }

    /// Uses `table` instead of `hasLocation` for location associations (e.g. `json_locations`).
    pub fn set_has_location_table(&mut self, table: &'static str) {
        self.has_location = table;
    }

    /// Emits the location of a node given in parser coordinates: 1-based lines, 0-based start
    /// column and exclusive 0-based end column. Empty ranges are standardised to end one column
    /// before they start. Port of `LocationManager#emitNodeLocation`.
    pub fn emit_node_location(
        &mut self,
        tw: &mut TrapWriter,
        label: Label,
        start: (i32, i32),
        end: (i32, i32),
    ) {
        let (sl, sc) = (start.0, start.1 + 1);
        let (mut el, mut ec) = end;
        if el < sl || el == sl && ec < sc {
            el = sl;
            ec = sc - 1;
        }
        self.emit_snippet_location(tw, label, sl, sc, el, ec);
    }

    /// Emits a location relative to the snippet (1-based, inclusive end column).
    /// Port of `LocationManager#emitSnippetLocation`.
    pub fn emit_snippet_location(
        &mut self,
        tw: &mut TrapWriter,
        label: Label,
        sl: i32,
        sc: i32,
        el: i32,
        ec: i32,
    ) {
        let (sl, sc) = self.translate_position(sl, sc);
        let (el, ec) = self.translate_position(el, ec);
        self.emit_file_location(tw, label, sl, sc, el, ec);
    }

    /// Emits an absolute location in the file. Port of `LocationManager#emitFileLocation`.
    pub fn emit_file_location(
        &mut self,
        tw: &mut TrapWriter,
        label: Label,
        sl: i32,
        sc: i32,
        el: i32,
        ec: i32,
    ) {
        let location = self.emit_locations_default(tw, sl, sc, el, ec);
        tw.add_tuple(self.has_location, &[label.into(), location.into()]);
    }

    /// Emits a `locations_default` tuple (once per label) and returns the location's label.
    /// Port of `LocationManager#emitLocationsDefault`.
    pub fn emit_locations_default(
        &mut self,
        tw: &mut TrapWriter,
        sl: i32,
        sc: i32,
        el: i32,
        ec: i32,
    ) -> Label {
        let location = tw.location(self.file_label, sl, sc, el, ec);
        if self.emitted.insert(location) {
            let values: [Value<'_>; 6] = [
                location.into(),
                self.file_label.into(),
                sl.into(),
                sc.into(),
                el.into(),
                ec.into(),
            ];
            tw.add_tuple("locations_default", &values);
        }
        location
    }

    /// Emits the location of a parse error at a 1-based line and 0-based column, clamping the
    /// line to `1..=num_lines` since errors may be reported one past the last line.
    /// Port of `LocationManager#emitErrorLocation`.
    pub fn emit_error_location(
        &mut self,
        tw: &mut TrapWriter,
        label: Label,
        line: i32,
        column: i32,
        num_lines: i32,
    ) {
        let line = line.min(num_lines).max(1);
        let column = (column + 1).max(1);
        self.emit_snippet_location(tw, label, line, column, line, column);
    }

    /// Translates a snippet-relative position into an absolute one.
    /// Port of `LocationManager#translatePosition`.
    pub fn translate_position(&self, line: i32, column: i32) -> (i32, i32) {
        let column = if line == 1 {
            column + self.start_column - 1
        } else {
            column
        };
        (line + self.start_line - 1, column)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn emits_translated_locations_once() {
        let mut tw = TrapWriter::in_memory(Arc::default());
        let file = tw.fresh_label();
        let mut lm = LocationManager::new(PathBuf::from("/a.html"), file);
        lm.emit_file_location(&mut tw, file, 0, 0, 0, 0);
        let node = tw.fresh_label();
        let mut snippet = lm.starting_at(3, 5);
        // Line 1 of the snippet starts at column 5 of line 3.
        snippet.emit_node_location(&mut tw, node, (1, 0), (2, 3));
        snippet.emit_node_location(&mut tw, node, (1, 0), (2, 3));
        // Empty range.
        snippet.emit_node_location(&mut tw, node, (2, 4), (2, 4));
        snippet.emit_error_location(&mut tw, node, 9, -1, 2);
        assert_eq!(
            String::from_utf8(tw.finish().unwrap()).unwrap(),
            "#10000=*\n\
             #10001=@\"loc,{#10000},0,0,0,0\"\n\
             locations_default(#10001,#10000,0,0,0,0)\n\
             hasLocation(#10000,#10001)\n\
             #10002=*\n\
             #10003=@\"loc,{#10000},3,5,4,3\"\n\
             locations_default(#10003,#10000,3,5,4,3)\n\
             hasLocation(#10002,#10003)\n\
             hasLocation(#10002,#10003)\n\
             #10004=@\"loc,{#10000},4,5,4,4\"\n\
             locations_default(#10004,#10000,4,5,4,4)\n\
             hasLocation(#10002,#10004)\n\
             #10005=@\"loc,{#10000},4,1,4,1\"\n\
             locations_default(#10005,#10000,4,1,4,1)\n\
             hasLocation(#10002,#10005)\n"
        );
    }
}
