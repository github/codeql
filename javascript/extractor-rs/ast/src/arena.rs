//! The per-parse arena holding nodes, locations and strings.

use std::borrow::Cow;
use std::num::NonZeroU32;
use std::sync::Arc;

use crate::location::SourceLocation;
use crate::nodes::{NodeData, NodeKind, NodeType};
use crate::string::JavaString;

/// Identifies a node within its [`Ast`].
///
/// Java's identity-keyed maps over AST nodes become maps keyed by `NodeId`. The same id may be
/// referenced from several places, which represents Java's sharing of a node object between several
/// parents. Ids are only meaningful within one `Ast`: separately parsed snippets of a file (for
/// example several `<script>` elements) have separate arenas.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NodeId(NonZeroU32);

impl NodeId {
    /// The position of the node in allocation order, starting at 0.
    pub fn index(self) -> usize {
        self.0.get() as usize - 1
    }
}

/// Identifies a [`SourceLocation`] within its [`Ast`].
///
/// Java nodes refer to mutable `SourceLocation` objects, and several producers give two live nodes
/// the same object and then mutate it (for example jcorn's `finishNode` on an import specifier and its
/// imported name, or the TypeScript converter skipping decorators of a method and its function).
/// Sharing a `LocId` reproduces that exactly.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LocId(u32);

/// A UTF-8 string stored in an [`Ast`]: a byte range of either the parsed source or the arena's
/// buffer of synthetic strings. Resolve it with [`Ast::text`].
///
/// `Text` is a handle, so it does not implement `PartialEq`: compare the resolved strings instead.
#[derive(Clone, Copy, Debug, Default)]
pub struct Text {
    // The top bit of `start` selects the synthetic buffer.
    start: u32,
    end: u32,
}

const SYNTHETIC: u32 = 1 << 31;

impl Text {
    /// The text between the given byte offsets of the parsed source.
    ///
    /// The offsets must be char boundaries of the source; otherwise the text resolves to `""`.
    pub fn in_source(start: usize, end: usize) -> Self {
        debug_assert!(end < SYNTHETIC as usize, "source of 2 GiB or more");
        Text {
            start: start as u32,
            end: end as u32,
        }
    }

    /// The byte range of this text in the parsed source, if it is a slice of it.
    pub fn source_range(self) -> Option<std::ops::Range<usize>> {
        (self.start & SYNTHETIC == 0).then_some(self.start as usize..self.end as usize)
    }
}

/// A Java string value that may contain unpaired surrogates (for example the value of the string
/// literal `"\uD800"`), stored in an [`Ast`]. Resolve it with [`Ast::js_str`].
///
/// Well-formed strings, the normal case, are stored as [`Text`]. `JsStr` is a handle, so it does not
/// implement `PartialEq`: compare the resolved [`JavaString`]s instead.
#[derive(Clone, Copy, Debug)]
pub enum JsStr {
    Text(Text),
    /// Index into the arena's table of strings with unpaired surrogates.
    Utf16(u32),
}

impl From<Text> for JsStr {
    fn from(t: Text) -> Self {
        JsStr::Text(t)
    }
}

/// An AST node: its location and its class-specific data.
#[derive(Clone, Debug)]
pub struct Node {
    pub loc: LocId,
    pub kind: NodeKind,
}

/// The arena of one parse: the nodes, their locations and the strings they refer to.
///
/// One `Ast` is created per parsed text (a file, or a script snippet of an HTML file). Producers
/// allocate nodes bottom-up with [`Ast::alloc`] and can mutate them afterwards, as the Java parser and
/// converter do (for example `finishNode` updating a location).
#[derive(Clone, Debug)]
pub struct Ast {
    source: Arc<str>,
    synthetic: String,
    utf16: Vec<Box<[u16]>>,
    locs: Vec<SourceLocation>,
    nodes: Vec<Node>,
}

impl Ast {
    /// Creates an empty arena for the given parse input.
    ///
    /// The input is shared so that a scanner can keep reading it while nodes are allocated.
    pub fn new(source: Arc<str>) -> Self {
        Ast {
            source,
            synthetic: String::new(),
            utf16: Vec::new(),
            locs: Vec::new(),
            nodes: Vec::new(),
        }
    }

    /// The parse input.
    pub fn source(&self) -> &str {
        &self.source
    }

    pub fn source_arc(&self) -> &Arc<str> {
        &self.source
    }

    /// Resolves a [`Text`]; invalid ranges resolve to `""`.
    pub fn text(&self, t: Text) -> &str {
        let (buf, start) = if t.start & SYNTHETIC == 0 {
            (&*self.source, t.start)
        } else {
            (self.synthetic.as_str(), t.start & !SYNTHETIC)
        };
        buf.get(start as usize..t.end as usize).unwrap_or_default()
    }

    /// Stores a string that is not (necessarily) a slice of the source, such as an identifier name
    /// with escapes or the source text of a synthetic node.
    pub fn alloc_text(&mut self, s: &str) -> Text {
        let start = self.synthetic.len() as u32;
        self.synthetic.push_str(s);
        Text {
            start: start | SYNTHETIC,
            end: self.synthetic.len() as u32,
        }
    }

    /// Stores a string given as UTF-16 code units, keeping unpaired surrogates.
    pub fn alloc_utf16(&mut self, units: &[u16]) -> JsStr {
        self.alloc_java_string(&JavaString::from_utf16(units))
    }

    /// Stores a Java string value.
    pub fn alloc_java_string(&mut self, s: &JavaString<'_>) -> JsStr {
        match s {
            JavaString::Str(s) => JsStr::Text(self.alloc_text(s)),
            JavaString::Utf16(units) => {
                self.utf16.push(units.as_ref().into());
                JsStr::Utf16(self.utf16.len() as u32 - 1)
            }
        }
    }

    /// Resolves a [`JsStr`]; invalid handles resolve to `""`.
    pub fn js_str(&self, s: JsStr) -> JavaString<'_> {
        match s {
            JsStr::Text(t) => JavaString::from(self.text(t)),
            JsStr::Utf16(i) => self.utf16.get(i as usize).map_or_else(
                || JavaString::from(""),
                |units| JavaString::Utf16(Cow::Borrowed(units)),
            ),
        }
    }

    /// Stores a new location object.
    pub fn alloc_loc(&mut self, loc: SourceLocation) -> LocId {
        self.locs.push(loc);
        LocId(self.locs.len() as u32 - 1)
    }

    pub fn loc(&self, id: LocId) -> &SourceLocation {
        &self.locs[id.0 as usize]
    }

    pub fn loc_mut(&mut self, id: LocId) -> &mut SourceLocation {
        &mut self.locs[id.0 as usize]
    }

    /// Stores a new node with the given location object.
    pub fn alloc(&mut self, loc: LocId, kind: NodeKind) -> NodeId {
        self.nodes.push(Node { loc, kind });
        NodeId(NonZeroU32::MIN.saturating_add(self.nodes.len() as u32 - 1))
    }

    /// Stores a new node with a new location object.
    pub fn alloc_at(&mut self, loc: SourceLocation, kind: NodeKind) -> NodeId {
        let loc = self.alloc_loc(loc);
        self.alloc(loc, kind)
    }

    /// The number of nodes allocated so far.
    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// All nodes in allocation order.
    pub fn node_ids(&self) -> impl Iterator<Item = NodeId> + use<> {
        (1..=self.nodes.len() as u32)
            .filter_map(NonZeroU32::new)
            .map(NodeId)
    }

    pub fn node(&self, id: NodeId) -> &Node {
        &self.nodes[id.index()]
    }

    pub fn node_mut(&mut self, id: NodeId) -> &mut Node {
        &mut self.nodes[id.index()]
    }

    pub fn kind(&self, id: NodeId) -> &NodeKind {
        &self.node(id).kind
    }

    pub fn node_type(&self, id: NodeId) -> NodeType {
        self.kind(id).node_type()
    }

    /// The location of a node (Java `getLoc()`).
    pub fn node_loc(&self, id: NodeId) -> &SourceLocation {
        self.loc(self.node(id).loc)
    }

    /// The location of a node, for mutation; this also changes the location of every node sharing it.
    pub fn node_loc_mut(&mut self, id: NodeId) -> &mut SourceLocation {
        let loc = self.node(id).loc;
        self.loc_mut(loc)
    }

    /// The data of a node, if it is of class `T` (or, for data shared by a class family, of one of its
    /// classes; see [`NodeData`]).
    pub fn get<T: NodeData>(&self, id: NodeId) -> Option<&T> {
        T::from_kind(self.kind(id))
    }

    pub fn get_mut<T: NodeData>(&mut self, id: NodeId) -> Option<&mut T> {
        T::from_kind_mut(&mut self.node_mut(id).kind)
    }
}

impl std::ops::Index<NodeId> for Ast {
    type Output = Node;

    fn index(&self, index: NodeId) -> &Node {
        self.node(index)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_resolves_source_and_synthetic_strings() {
        let mut ast = Ast::new("let x = 1;".into());
        let x = Text::in_source(4, 5);
        let ctor = ast.alloc_text("constructor() {}");
        assert_eq!(ast.text(x), "x");
        assert_eq!(ast.text(ctor), "constructor() {}");
        assert_eq!(x.source_range(), Some(4..5));
        assert_eq!(ctor.source_range(), None);
        assert_eq!(ast.text(Text::in_source(4, 50)), "");
    }

    #[test]
    fn utf16_strings_keep_lone_surrogates() {
        let mut ast = Ast::new("".into());
        let ok = ast.alloc_utf16(&[0xD83D, 0xDE00]);
        let lone = ast.alloc_utf16(&[0x61, 0xD800]);
        let other = ast.alloc_utf16(&[0x61, 0xD801]);
        assert!(matches!(ok, JsStr::Text(_)));
        assert_eq!(ast.js_str(ok), "😀");
        assert_eq!(ast.js_str(ok).utf16_len(), 2);
        assert_eq!(ast.js_str(lone).utf16_len(), 2);
        assert_eq!(ast.js_str(lone).to_string_lossy(), "a\u{FFFD}");
        // Distinct lone surrogates stay distinct although both encode to U+FFFD.
        assert_ne!(ast.js_str(lone), ast.js_str(other));
        let again = ast.alloc_utf16(&[0x61, 0xD800]);
        assert_eq!(ast.js_str(lone), ast.js_str(again));
    }
}
