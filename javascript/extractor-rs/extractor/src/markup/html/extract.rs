//! HTML facts (`xmlElements`, `xmlAttrs`, `xmlComments`, `xmlChars`, locations), template tags,
//! and the discovery of the JavaScript snippets embedded in HTML.
//!
//! Port of `com.semmle.js.extractor.HTMLExtractor` and of `com.semmle.extractor.html.HtmlPopulator`
//! (semmle-code), driving the clean-room HTML parser in [`super::parser`]. The JavaScript and
//! TypeScript extraction of the snippets themselves is delegated to a [`SnippetExtractor`].

use std::collections::HashMap;
use std::sync::Arc;

use codeql_js_trap::{Label, LocationManager, TrapWriter};

use super::parser::{AttributeValue, Document, Element, TagKind, parse};
use super::template::{find_template_tags, is_expression_tag, make_location};
use crate::extract::source_map::{LineTable, Position, SourceMap};
use crate::markup::xml_trap;

/// What to extract from HTML. Port of `com.semmle.extractor.html.HtmlPopulator.Config`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HtmlHandling {
    /// Elements and attributes, but not comments.
    None,
    /// Elements, attributes and comments (the default).
    #[default]
    Elements,
    /// Elements, attributes, comments and text.
    All,
}

/// Options of one HTML extraction.
#[derive(Debug, Clone, Copy, Default)]
pub struct HtmlOptions {
    pub handling: HtmlHandling,
    /// HTML embedded in a JavaScript string (`template: '...'`): no template tags and no
    /// TypeScript snippets. Port of `HTMLExtractor#isEmbedded`.
    pub embedded: bool,
    /// The extracted file's name ends in `.vue`: scripts default to modules.
    pub vue_file: bool,
}

/// The kind of toplevel a snippet becomes. Port of the HTML members of
/// `com.semmle.js.extractor.TopLevelKind`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SnippetKind {
    /// The content of a `<script>` element.
    InlineScript,
    /// An event handler attribute such as `onclick`.
    EventHandler,
    /// A `javascript:` URL in an attribute value.
    JavascriptUrl,
    /// An Angular-style template expression: an attribute such as `[x]`, `(x)` or `*ngIf`, or the
    /// body of a template tag such as `{{ x }}`.
    AngularStyleTemplate,
}

impl SnippetKind {
    /// The `toplevels` kind. Port of `TopLevelKind#getValue`.
    pub fn toplevel_kind(self) -> i32 {
        match self {
            SnippetKind::InlineScript => 1,
            SnippetKind::EventHandler => 2,
            SnippetKind::JavascriptUrl => 3,
            SnippetKind::AngularStyleTemplate => 4,
        }
    }
}

/// The source type to parse a snippet with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SnippetSourceType {
    /// The extractor configuration's source type.
    Configured,
    Module,
    AngularStyleTemplate,
}

/// The scope manager a snippet is extracted with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SnippetScope {
    /// The scope manager shared by all scripts, handlers and URLs of the file (created by
    /// [`SnippetExtractor::start`], with the configured ECMAScript version).
    Shared,
    /// A fresh scope manager for ECMAScript 2020 (template tag bodies).
    FreshEcma2020,
}

/// A JavaScript or TypeScript snippet embedded in HTML.
#[derive(Debug, Clone)]
pub struct Snippet {
    pub kind: SnippetKind,
    pub source_type: SnippetSourceType,
    pub scope: SnippetScope,
    /// The source text (decoded attribute value, script content with CDATA markers blanked out,
    /// or template tag body). UTF-16, like Java strings: it may contain lone surrogates.
    pub source: Vec<u16>,
    /// The offset of the snippet in the HTML text. Entity references in attribute values make
    /// the raw text longer than [`Snippet::source`].
    pub offset: usize,
    /// The 1-based line and column of `offset` in the file.
    pub line: i32,
    pub column: i32,
    /// The HTML element, attribute or template tag the snippet belongs to.
    pub parent: Label,
}

impl Snippet {
    /// The source as a Rust string (lone surrogates become U+FFFD, as when Java writes them to
    /// TRAP).
    pub fn source_string(&self) -> String {
        String::from_utf16_lossy(&self.source)
    }
}

/// The result of extracting a JavaScript snippet.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SnippetOutcome {
    /// The snippet's toplevel; `None` if it was extracted as JSON.
    pub toplevel: Option<Label>,
    pub lines_of_code: i32,
    pub lines_of_comments: i32,
}

/// Extracts the JavaScript (and records the TypeScript) snippets found in HTML. The calls happen
/// in TRAP order, interleaved with the HTML facts in the same TRAP writer.
pub trait SnippetExtractor {
    type Error;

    /// Called before anything else is written: creates the shared scope manager
    /// (`ScopeManager.FileKind.TEMPLATE`, configured ECMAScript version).
    fn start(&mut self, tw: &mut TrapWriter) -> Result<(), Self::Error>;

    /// Extracts a JavaScript snippet as a toplevel of kind [`Snippet::kind`], with locations
    /// relative to `location_manager` (which starts at the snippet). Port of the JavaScript part
    /// of `HTMLExtractor#extractSnippet` (a `JSExtractor` run). The HTML side writes
    /// `toplevel_parent_xml_node` afterwards.
    fn extract(
        &mut self,
        tw: &mut TrapWriter,
        location_manager: LocationManager,
        snippet: &Snippet,
    ) -> Result<SnippetOutcome, Self::Error>;

    /// Records a TypeScript `<script>` of a (non-embedded) HTML file for later extraction as a
    /// virtual file (`<name>.vue.ts` for `.vue` files, otherwise
    /// `<name>.snippet.<line>.<column>.ts`). The HTML side writes the toplevel's label and
    /// `toplevel_parent_xml_node`.
    fn record_typescript(&mut self, snippet: &Snippet) -> Result<(), Self::Error>;
}

/// The result of an HTML extraction.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HtmlOutcome {
    /// The labels of the root elements, in document order.
    pub root_elements: Vec<Label>,
    /// Lines of code and comments of the extracted JavaScript snippets.
    pub lines_of_code: i32,
    pub lines_of_comments: i32,
}

/// An HTML node that can get a label before it is extracted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Node {
    Element(usize),
    Attribute(usize, usize),
}

/// Extracts the HTML in `text` (UTF-16) into `tw`.
///
/// `location_manager` is the file's location manager (labels and template tag locations).
/// `source_map` maps offsets in `text` to file positions if `text` is not the file's text, e.g.
/// for HTML in a string literal (`TextualExtractor`'s explicit source map).
///
/// Port of `HTMLExtractor#extractEx` and `HtmlPopulator#doit`.
pub fn extract<X: SnippetExtractor>(
    tw: &mut TrapWriter,
    location_manager: &mut LocationManager,
    text: &[u16],
    source_map: Option<&SourceMap>,
    options: HtmlOptions,
    snippets: &mut X,
) -> Result<HtmlOutcome, X::Error> {
    snippets.start(tw)?;
    let doc = parse(text);
    // Port of `TextualExtractor#getSourceMap` and `#hasNonTrivialSourceMap`: HTML node locations
    // use the parser's rows and columns unless positions need translating.
    let fallback;
    let (source_map, line_table) = if let Some(map) = source_map {
        (map, None)
    } else {
        let lines = Arc::new(LineTable::new(text));
        let start = Position::new(
            location_manager.start_line(),
            location_manager.start_column(),
            0,
        );
        let trivial = (start.line, start.column) == (1, 1);
        fallback = SourceMap::Text(Arc::clone(&lines)).with_start_pos(start);
        (&fallback, trivial.then_some(lines))
    };
    let mut extractor = HtmlExtractor {
        tw,
        location_manager,
        text,
        doc: &doc,
        line_table: line_table.as_deref(),
        source_map,
        options,
        snippets,
        labels: HashMap::new(),
        outcome: HtmlOutcome::default(),
    };
    for i in 0..doc.elements.len() {
        extractor.handle_element(i)?;
    }
    extractor.populate()?;
    let mut outcome = extractor.outcome;
    // The stack walk visits the roots in reverse.
    outcome.root_elements.reverse();
    Ok(outcome)
}

struct HtmlExtractor<'a, X> {
    tw: &'a mut TrapWriter,
    location_manager: &'a mut LocationManager,
    text: &'a [u16],
    doc: &'a Document,
    /// The parser's rows and columns, for HTML node locations in a file's own text.
    line_table: Option<&'a LineTable>,
    source_map: &'a SourceMap,
    options: HtmlOptions,
    snippets: &'a mut X,
    /// Labels of the nodes whose label was requested before they were extracted.
    labels: HashMap<Node, Label>,
    outcome: HtmlOutcome,
}

impl<X: SnippetExtractor> HtmlExtractor<'_, X> {
    fn file_label(&self) -> Label {
        self.location_manager.file_label()
    }

    /// The label of a node, allocated on first request. Port of
    /// `HtmlPopulator.ContextImpl#getNodeLabel`.
    fn node_label(&mut self, node: Node) -> Label {
        *self
            .labels
            .entry(node)
            .or_insert_with(|| self.tw.fresh_label())
    }

    /// The label of a node being extracted: the requested one or a fresh one. Port of
    /// `HtmlPopulator#getLabel`.
    fn label(&mut self, node: Node) -> Label {
        match self.labels.get(&node) {
            Some(&label) => label,
            None => self.tw.fresh_label(),
        }
    }

    fn attribute_name(&self, element: &Element, index: usize) -> &[u16] {
        let attributes = element.attributes.as_deref().unwrap_or_default();
        let (b, e) = attributes[index].name;
        &self.text[b..e]
    }

    /// Extracts the snippets of one element (all elements, in document order, including those
    /// outside the tree). Port of `HTMLExtractor.JavaScriptHTMLElementHandler#handleElement`.
    fn handle_element(&mut self, index: usize) -> Result<(), X::Error> {
        let doc = self.doc;
        let element = &doc.elements[index];
        if element.kind == TagKind::Normal && element.name == "script" {
            let Some(source_type) = self.script_source_type(element) else {
                return Ok(());
            };
            // The parser treats `<script .../>` as a start tag; skip these to avoid spurious
            // syntax errors.
            let tag_content = &self.text[element.tag_content.0..element.tag_content.1];
            if java_trim(tag_content).last() == Some(&u16::from(b'/')) {
                return Ok(());
            }
            let (begin, end) = element.content();
            // CDATA markers in XHTML scripts are blanked out, preserving positions.
            let source = replace(
                &replace(&self.text[begin..end], "<![CDATA[", "         "),
                "]]>",
                "   ",
            );
            if !java_trim(&source).is_empty() {
                let parent = self.node_label(Node::Element(index));
                let typescript = self.is_typescript_tag(element);
                self.extract_snippet(
                    SnippetKind::InlineScript,
                    source_type,
                    SnippetScope::Shared,
                    source,
                    begin,
                    typescript,
                    parent,
                )?;
            }
            return Ok(());
        }
        let Some(attributes) = &element.attributes else {
            return Ok(());
        };
        let attributes_extracted = self.should_extract_attributes(element);
        for (k, attr) in attributes.iter().enumerate() {
            let Some(AttributeValue {
                decoded: value,
                segment: (value_start, _),
            }) = attr.value.as_ref().filter(|v| !v.decoded.is_empty())
            else {
                continue;
            };
            let value_start = *value_start;
            // Without `xmlAttrs`, the element is the parent.
            let parent_node = if attributes_extracted {
                Node::Attribute(index, k)
            } else {
                Node::Element(index)
            };
            self.extract_template_tags(attr.begin, attr.end, Parent::Lazy(parent_node))?;
            let name = self.attribute_name(element, k);
            if is_event_handler_name(name) {
                let parent = self.node_label(parent_node);
                self.extract_snippet(
                    SnippetKind::EventHandler,
                    SnippetSourceType::Configured,
                    SnippetScope::Shared,
                    value.clone(),
                    value_start,
                    false,
                    parent,
                )?;
            } else if is_angular_template_attribute_name(name) {
                // For `*ngFor="let var of EXPR"`, only EXPR is parsed.
                let (source, offset) = if eq_ascii(name, b"*ngFor") {
                    match angular_for_loop_expression(value) {
                        Some(start) => (value[start..].to_vec(), start),
                        None => (value.clone(), 0),
                    }
                } else {
                    (value.clone(), 0)
                };
                let parent = self.node_label(parent_node);
                self.extract_snippet(
                    SnippetKind::AngularStyleTemplate,
                    SnippetSourceType::AngularStyleTemplate,
                    SnippetScope::Shared,
                    source,
                    value_start + offset,
                    false,
                    parent,
                )?;
            } else if starts_with_ascii(value, b"javascript:") {
                let parent = self.node_label(parent_node);
                self.extract_snippet(
                    SnippetKind::JavascriptUrl,
                    SnippetSourceType::Configured,
                    SnippetScope::Shared,
                    value[11..].to_vec(),
                    value_start + 11,
                    false,
                    parent,
                )?;
            }
        }
        Ok(())
    }

    /// Whether the element's attributes are extracted: only if all names look like HTML or
    /// template-language attribute names. Port of
    /// `HTMLExtractor.JavaScriptHTMLElementHandler#shouldExtractAttributes`.
    fn should_extract_attributes(&self, element: &Element) -> bool {
        element.attributes.as_ref().is_some_and(|attributes| {
            (0..attributes.len()).all(|k| is_valid_attribute_name(self.attribute_name(element, k)))
        })
    }

    /// The decoded, lowercased value of the first attribute with the given (ASCII
    /// case-insensitive) name; `None` if it is absent or has no value. Port of
    /// `HTMLExtractor#getAttributeValueLC`.
    fn attribute_value_lc(&self, element: &Element, name: &str) -> Option<String> {
        let attributes = element.attributes.as_deref()?;
        let attr = attributes.iter().find(|a| {
            let n = &self.text[a.name.0..a.name.1];
            n.len() == name.len()
                && n.iter()
                    .zip(name.bytes())
                    .all(|(&c, b)| c < 0x80 && (c as u8).eq_ignore_ascii_case(&b))
        })?;
        attr.value
            .as_ref()
            .map(|v| String::from_utf16_lossy(&v.decoded).to_lowercase())
    }

    /// Port of `HTMLExtractor#getScriptLanguage`.
    fn script_language(&self, script: &Element) -> Option<String> {
        self.attribute_value_lc(script, "language")
            .or_else(|| self.attribute_value_lc(script, "lang"))
    }

    /// Port of `HTMLExtractor#isTypeScriptTag`.
    fn is_typescript_tag(&self, script: &Element) -> bool {
        matches!(
            self.script_language(script).as_deref(),
            Some("ts" | "tsx" | "typescript")
        ) || self
            .attribute_value_lc(script, "type")
            .is_some_and(|t| t.contains("typescript"))
    }

    /// The source type of a `<script>`, or `None` if it is not extracted. Port of
    /// `HTMLExtractor#getScriptSourceType`.
    fn script_source_type(&self, script: &Element) -> Option<SnippetSourceType> {
        let script_type = self.attribute_value_lc(script, "type");
        let language = self.script_language(script);
        let fallback = if self.options.vue_file {
            SnippetSourceType::Module
        } else {
            SnippetSourceType::Configured
        };
        if self.is_typescript_tag(script) {
            return Some(fallback);
        }
        if (script_type
            .as_deref()
            .is_none_or(|t| t.contains("javascript") || t == "text/jsx"))
            && language.as_deref().is_none_or(|l| l.contains("javascript"))
        {
            return Some(fallback);
        }
        match script_type.as_deref() {
            Some("text/babel") => {
                let plugins = self.attribute_value_lc(script, "data-plugins");
                Some(
                    if plugins.is_some_and(|p| p.contains("transform-es2015-modules-umd")) {
                        SnippetSourceType::Module
                    } else {
                        fallback
                    },
                )
            }
            Some("module") => Some(SnippetSourceType::Module),
            _ => None,
        }
    }

    /// Port of `HTMLExtractor#extractSnippet`.
    #[allow(clippy::too_many_arguments)]
    fn extract_snippet(
        &mut self,
        kind: SnippetKind,
        source_type: SnippetSourceType,
        scope: SnippetScope,
        source: Vec<u16>,
        offset: usize,
        typescript: bool,
        parent: Label,
    ) -> Result<(), X::Error> {
        let Position { line, column, .. } = self.source_map.get_start(offset as i32);
        let script_location_manager = self.location_manager.starting_at(line, column);
        let snippet = Snippet {
            kind,
            source_type,
            scope,
            source,
            offset,
            line,
            column,
            parent,
        };
        if typescript {
            if self.options.embedded {
                return Ok(());
            }
            self.snippets.record_typescript(&snippet)?;
            // Port of `ASTExtractor#makeTopLevelLabel`.
            let toplevel = self.tw.global_id_fmt(format_args!(
                "script;{{{}}},{},{}",
                script_location_manager.file_label(),
                script_location_manager.start_line(),
                script_location_manager.start_column()
            ));
            self.tw.add_tuple(
                "toplevel_parent_xml_node",
                &[toplevel.into(), parent.into()],
            );
            return Ok(());
        }
        let outcome = self
            .snippets
            .extract(self.tw, script_location_manager, &snippet)?;
        if let Some(toplevel) = outcome.toplevel {
            self.tw.add_tuple(
                "toplevel_parent_xml_node",
                &[toplevel.into(), parent.into()],
            );
        }
        self.outcome.lines_of_code += outcome.lines_of_code;
        self.outcome.lines_of_comments += outcome.lines_of_comments;
        Ok(())
    }

    /// Extracts the template tags in `text[start..end]`. Port of
    /// `HTMLExtractor#extractTemplateTags`.
    fn extract_template_tags(
        &mut self,
        start: usize,
        end: usize,
        parent: Parent,
    ) -> Result<(), X::Error> {
        if start >= end || self.options.embedded {
            return Ok(());
        }
        let mut tags = Vec::new();
        find_template_tags(self.text, start, end, |tag| tags.push(tag));
        for tag in tags {
            // Long matches are likely false positives and unlikely to parse.
            if tag.end - tag.begin > 10_000 {
                continue;
            }
            let label = self.tw.fresh_label();
            let parent_label = match parent {
                Parent::Label(label) => label,
                Parent::Lazy(node) => self.node_label(node),
            };
            let raw = String::from_utf16_lossy(&self.text[tag.begin..tag.end]);
            self.tw.add_tuple(
                "template_placeholder_tag_info",
                &[label.into(), parent_label.into(), raw.as_str().into()],
            );
            let location = make_location(
                self.tw,
                self.location_manager,
                self.source_map,
                tag.begin,
                tag.end,
            );
            self.tw
                .add_tuple("hasLocation", &[label.into(), location.into()]);
            if is_expression_tag(self.text, &tag) {
                let (b, e) = tag.body;
                self.extract_snippet(
                    SnippetKind::AngularStyleTemplate,
                    SnippetSourceType::AngularStyleTemplate,
                    SnippetScope::FreshEcma2020,
                    self.text[b..e].to_vec(),
                    b,
                    false,
                    label,
                )?;
            }
        }
        Ok(())
    }

    /// Handles a text range: template tags, and `xmlChars` in [`HtmlHandling::All`]. Returns
    /// whether a child (text node) was emitted. Port of `HtmlPopulator#emitXmlChars`.
    fn text(
        &mut self,
        begin: usize,
        end: usize,
        parent: Label,
        index: usize,
        cdata: bool,
    ) -> Result<bool, X::Error> {
        self.extract_template_tags(begin, end, Parent::Label(parent))?;
        if self.options.handling != HtmlHandling::All || begin > end || (begin == end && !cdata) {
            return Ok(false);
        }
        let raw = &self.text[begin..end];
        let characters = if cdata {
            raw.to_vec()
        } else {
            super::entities::decode_text(raw)
        };
        let label = xml_trap::insert_characters(
            self.tw,
            &String::from_utf16_lossy(&characters),
            parent,
            index,
            cdata,
            self.file_label(),
        );
        self.emit_location(label, begin, end);
        Ok(true)
    }

    /// Emits the elements, attributes, comments (and text) reachable from the document, walking
    /// the tree with a stack. Port of `HtmlPopulator#doit` (after the element handler pass).
    fn populate(&mut self) -> Result<(), X::Error> {
        let doc = self.doc;
        let file = self.file_label();
        let mut stack = Vec::new();
        self.children(&doc.roots, 0, self.text.len(), file, &mut stack)?;
        while let Some((parent, index, child_index)) = stack.pop() {
            let element = &doc.elements[index];
            match element.kind {
                TagKind::CData => {
                    // CDATA sections are text.
                    self.text(
                        element.begin + 9,
                        element.end - 3,
                        parent,
                        child_index,
                        true,
                    )?;
                }
                TagKind::Normal => {
                    let label = self.label(Node::Element(index));
                    xml_trap::insert_element(
                        self.tw,
                        &element.name,
                        parent,
                        child_index,
                        file,
                        label,
                    );
                    self.emit_location(label, element.begin, element.end);
                    self.extract_attributes(index, label);
                    if parent == file {
                        self.outcome.root_elements.push(label);
                    }
                    let content_end = element.end_tag.map_or(element.end, |(b, _)| b);
                    self.children(
                        &element.children,
                        element.start_tag_end,
                        content_end,
                        label,
                        &mut stack,
                    )?;
                }
                TagKind::Comment if self.options.handling != HtmlHandling::None => {
                    let text = String::from_utf16_lossy(&self.text[element.begin..element.end]);
                    let label = xml_trap::insert_comment(self.tw, &text, parent, file);
                    self.emit_location(label, element.begin, element.end);
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// Handles the text between the children of a node and pushes the children (with their
    /// child indices) onto the stack.
    fn children(
        &mut self,
        children: &[usize],
        content_start: usize,
        content_end: usize,
        parent: Label,
        stack: &mut Vec<(Label, usize, usize)>,
    ) -> Result<(), X::Error> {
        let mut child_index = 0;
        let mut prev_end = content_start;
        for &c in children {
            let child = &self.doc.elements[c];
            if self.text(prev_end, child.begin, parent, child_index, false)? {
                child_index += 1;
            }
            prev_end = child.end;
            stack.push((parent, c, child_index));
            if matches!(child.kind, TagKind::CData | TagKind::Normal) {
                child_index += 1;
            }
        }
        self.text(prev_end, content_end, parent, child_index, false)?;
        Ok(())
    }

    /// Port of `HtmlPopulator#extractAttributes`.
    fn extract_attributes(&mut self, index: usize, element_label: Label) {
        let doc = self.doc;
        let element = &doc.elements[index];
        let Some(attributes) = &element.attributes else {
            return;
        };
        if !self.should_extract_attributes(element) {
            return;
        }
        for (k, attr) in attributes.iter().enumerate() {
            let name = String::from_utf16_lossy(self.attribute_name(element, k));
            let value = attr
                .value
                .as_ref()
                .map_or_else(String::new, |v| String::from_utf16_lossy(&v.decoded));
            let label = self.label(Node::Attribute(index, k));
            xml_trap::insert_attribute(
                self.tw,
                element_label,
                &name,
                &value,
                k,
                self.file_label(),
                label,
            );
            self.emit_location(label, attr.begin, attr.end);
        }
    }

    /// The location of the node `text[begin..end]`. Port of `HtmlPopulator#emitLocation`.
    fn emit_location(&mut self, label: Label, begin: usize, end: usize) {
        let last = end - 1;
        let (start, end) = if let Some(lines) = self.line_table {
            let start = lines.position_from_offset(begin as i32);
            let end = lines.position_from_offset(last as i32);
            (start, (end.line, end.column))
        } else {
            let start = self.source_map.get_start(begin as i32);
            let end = self.source_map.get_end(last as i32);
            (start, (end.line, end.column - 1))
        };
        let (sl, sc, el, ec) = (start.line, start.column, end.0, end.1);
        let file = self.file_label();
        xml_trap::insert_location(self.tw, label, file, sl, sc, el, ec);
    }
}

/// The parent of template tags: known, or a node whose label is allocated on first use.
#[derive(Clone, Copy)]
enum Parent {
    Label(Label),
    Lazy(Node),
}

fn utf16(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

fn starts_with_ascii(s: &[u16], prefix: &[u8]) -> bool {
    s.len() >= prefix.len() && eq_ascii(&s[..prefix.len()], prefix)
}

fn eq_ascii(s: &[u16], ascii: &[u8]) -> bool {
    s.len() == ascii.len() && s.iter().zip(ascii).all(|(&c, &b)| c == u16::from(b))
}

/// Java's `String#trim`: strips characters up to U+0020 at both ends.
fn java_trim(s: &[u16]) -> &[u16] {
    let start = s.iter().position(|&c| c > 0x20).unwrap_or(s.len());
    let end = s.iter().rposition(|&c| c > 0x20).map_or(start, |e| e + 1);
    &s[start..end]
}

/// Java's `String#replace(CharSequence, CharSequence)` for an ASCII target and replacement of the
/// same length.
fn replace(s: &[u16], target: &str, replacement: &str) -> Vec<u16> {
    let target = utf16(target);
    let replacement = utf16(replacement);
    let mut out = Vec::with_capacity(s.len());
    let mut i = 0;
    while i < s.len() {
        if s[i..].starts_with(&target) {
            out.extend_from_slice(&replacement);
            i += target.len();
        } else {
            out.push(s[i]);
            i += 1;
        }
    }
    out
}

/// Whether `s` is a known event handler attribute name (ASCII case-insensitive). Port of
/// `HTMLExtractor#JS_ATTRIBUTE`:
/// `^on(abort|blur|change|(dbl)?click|error|focus|key(down|press|up)|load|mouse(down|move|out|over|up)|re(set|size)|select|submit|unload)$`.
fn is_event_handler_name(s: &[u16]) -> bool {
    const EVENTS: &[&str] = &[
        "abort",
        "blur",
        "change",
        "click",
        "dblclick",
        "error",
        "focus",
        "keydown",
        "keypress",
        "keyup",
        "load",
        "mousedown",
        "mousemove",
        "mouseout",
        "mouseover",
        "mouseup",
        "reset",
        "resize",
        "select",
        "submit",
        "unload",
    ];
    let eq_ignore_case = |s: &[u16], ascii: &[u8]| {
        s.len() == ascii.len()
            && s.iter()
                .zip(ascii)
                .all(|(&c, b)| c < 0x80 && (c as u8).eq_ignore_ascii_case(b))
    };
    s.len() > 2
        && eq_ignore_case(&s[..2], b"on")
        && EVENTS.iter().any(|e| eq_ignore_case(&s[2..], e.as_bytes()))
}

/// Port of `HTMLExtractor#isAngularTemplateAttributeName`.
fn is_angular_template_attribute_name(s: &[u16]) -> bool {
    let bracketed = |open: u8, close: u8| {
        s.first() == Some(&u16::from(open)) && s.last() == Some(&u16::from(close))
    };
    bracketed(b'[', b']') || bracketed(b'(', b')') || starts_with_ascii(s, b"*ng")
}

fn is_word_char(c: u16) -> bool {
    c < 0x80 && ((c as u8).is_ascii_alphanumeric() || c == u16::from(b'_'))
}

/// Whether `s` matches `HTMLExtractor#VALID_ATTRIBUTE_NAME`, `[*:@]?\[?\(?[\w:_\-.]+\)?\]?`.
fn is_valid_attribute_name(s: &[u16]) -> bool {
    // Everything after the optional prefix; `:` is both a prefix and a name character.
    fn rest(s: &[u16]) -> bool {
        let s = s.strip_prefix(&[u16::from(b'[')]).unwrap_or(s);
        let s = s.strip_prefix(&[u16::from(b'(')]).unwrap_or(s);
        let name_len = s
            .iter()
            .take_while(|&&c| is_word_char(c) || matches!(c, 0x3A | 0x2D | 0x2E))
            .count();
        if name_len == 0 {
            return false;
        }
        let s = &s[name_len..];
        let s = s.strip_prefix(&[u16::from(b')')]).unwrap_or(s);
        let s = s.strip_prefix(&[u16::from(b']')]).unwrap_or(s);
        s.is_empty()
    }
    rest(s) || (s.first().is_some_and(|&c| matches!(c, 0x2A | 0x3A | 0x40)) && rest(&s[1..]))
}

/// For an `*ngFor` value matching `HTMLExtractor#ANGULAR_FOR_LOOP_DECL`,
/// `^ *let +(\w+) +of(?: +|(?!\w))(.*)` (whole value; `.` excludes line terminators), the offset
/// of the iterated expression (group 2).
fn angular_for_loop_expression(s: &[u16]) -> Option<usize> {
    let spaces = |from: usize| s[from..].iter().take_while(|&&c| c == 0x20).count();
    let mut pos = spaces(0);
    if !starts_with_ascii(&s[pos..], b"let") {
        return None;
    }
    pos += 3;
    let n = spaces(pos);
    if n == 0 {
        return None;
    }
    pos += n;
    let word = s[pos..].iter().take_while(|&&c| is_word_char(c)).count();
    if word == 0 {
        return None;
    }
    pos += word;
    let n = spaces(pos);
    if n == 0 || !starts_with_ascii(&s[pos + n..], b"of") {
        return None;
    }
    pos += n + 2;
    let n = spaces(pos);
    if n == 0 && s.get(pos).is_some_and(|&c| is_word_char(c)) {
        return None;
    }
    pos += n;
    let line_terminator = |c: &u16| matches!(c, 0x0A | 0x0D | 0x85 | 0x2028 | 0x2029);
    (!s[pos..].iter().any(line_terminator)).then_some(pos)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::Arc;

    use codeql_js_trap::{LocationManager, PathTransformer, TrapWriter};

    use super::{
        HtmlOptions, Snippet, SnippetExtractor, SnippetKind, SnippetOutcome, SnippetScope,
        SnippetSourceType, angular_for_loop_expression, extract, is_event_handler_name,
        is_valid_attribute_name, utf16,
    };

    /// A recorded snippet: kind, source, line, column, scope, source type, and whether it was
    /// recorded as TypeScript.
    type Recorded = (
        SnippetKind,
        String,
        i32,
        i32,
        SnippetScope,
        SnippetSourceType,
        bool,
    );

    /// Records the snippets; JavaScript snippets get no toplevel.
    #[derive(Default)]
    struct Recorder(Vec<Recorded>);

    impl Recorder {
        fn record(&mut self, s: &Snippet, typescript: bool) {
            self.0.push((
                s.kind,
                s.source_string(),
                s.line,
                s.column,
                s.scope,
                s.source_type,
                typescript,
            ));
        }
    }

    impl SnippetExtractor for Recorder {
        type Error = ();

        fn start(&mut self, _: &mut TrapWriter) -> Result<(), ()> {
            Ok(())
        }

        fn extract(
            &mut self,
            _: &mut TrapWriter,
            _: LocationManager,
            snippet: &Snippet,
        ) -> Result<SnippetOutcome, ()> {
            self.record(snippet, false);
            Ok(SnippetOutcome::default())
        }

        fn record_typescript(&mut self, snippet: &Snippet) -> Result<(), ()> {
            self.record(snippet, true);
            Ok(())
        }
    }

    /// Extracts `html` after a minimal prelude (file `#10000`), returning the TRAP from `#20000`.
    fn run(html: &str, options: HtmlOptions, recorder: &mut Recorder) -> String {
        let mut tw = TrapWriter::in_memory(Arc::new(PathTransformer::new(None, false)));
        tw.bump_id_count(10_000);
        let file = tw.fresh_label();
        tw.bump_id_count(20_000);
        let mut lm = LocationManager::new(PathBuf::from("/a.html"), file);
        let text = utf16(html);
        extract(&mut tw, &mut lm, &text, None, options, recorder).unwrap();
        let trap = String::from_utf8(tw.finish().unwrap()).unwrap();
        trap.strip_prefix("#10000=*\n").unwrap().to_owned()
    }

    #[test]
    fn html_facts() {
        // Expected output from the Java extractor.
        let trap = run(
            "<!-- c --><div a=\"1\" b>{% t %}<p>x</div>\r\n<ul><li>one<li>two</ul>\n",
            HtmlOptions::default(),
            &mut Recorder::default(),
        );
        assert_eq!(
            trap,
            r#"#20000=*
xmlElements(#20000,"ul",#10000,1,#10000)
#20001=@"loc,{#10000},2,1,2,23"
locations_default(#20001,#10000,2,1,2,23)
xmllocations(#20000,#20001)
#20002=*
xmlElements(#20002,"li",#20000,1,#10000)
#20003=@"loc,{#10000},2,12,2,18"
locations_default(#20003,#10000,2,12,2,18)
xmllocations(#20002,#20003)
#20004=*
xmlElements(#20004,"li",#20000,0,#10000)
#20005=@"loc,{#10000},2,5,2,11"
locations_default(#20005,#10000,2,5,2,11)
xmllocations(#20004,#20005)
#20006=*
xmlElements(#20006,"div",#10000,0,#10000)
#20007=@"loc,{#10000},1,11,1,40"
locations_default(#20007,#10000,1,11,1,40)
xmllocations(#20006,#20007)
#20008=*
xmlAttrs(#20008,#20006,"a","1",0,#10000)
#20009=@"loc,{#10000},1,16,1,20"
locations_default(#20009,#10000,1,16,1,20)
xmllocations(#20008,#20009)
#20010=*
xmlAttrs(#20010,#20006,"b","",1,#10000)
#20011=@"loc,{#10000},1,22,1,22"
locations_default(#20011,#10000,1,22,1,22)
xmllocations(#20010,#20011)
#20012=*
template_placeholder_tag_info(#20012,#20006,"{% t %}")
#20013=@"loc,{#10000},1,24,1,30"
locations_default(#20013,#10000,1,24,1,30)
hasLocation(#20012,#20013)
#20014=*
xmlElements(#20014,"p",#20006,0,#10000)
#20015=@"loc,{#10000},1,31,1,34"
locations_default(#20015,#10000,1,31,1,34)
xmllocations(#20014,#20015)
#20016=*
xmlComments(#20016,"<!-- c -->",#10000,#10000)
#20017=@"loc,{#10000},1,1,1,10"
locations_default(#20017,#10000,1,1,1,10)
xmllocations(#20016,#20017)
"#
        );
    }

    #[test]
    fn snippets() {
        use SnippetKind::{AngularStyleTemplate, EventHandler, InlineScript, JavascriptUrl};
        use SnippetScope::{FreshEcma2020, Shared};
        use SnippetSourceType::{AngularStyleTemplate as Angular, Configured};
        // Positions as in the Java extractor's TRAP (`script;{file},line,column` toplevels).
        let mut recorder = Recorder::default();
        run(
            concat!(
                "<script>\n<![CDATA[ f(); ]]>\n</script>\n",
                "<script type=\"text/template\">no</script>\n",
                "<a onclick=\"g(&quot;x&quot;)\" href=\"javascript:h()\">{{ y }}</a>\n",
                "<b [x]=\"z\" *ngFor=\"let i of items\" title=\"{{ t }}\">\n",
                "<script lang=\"ts\">let n: number;</script><script src=a.js/>x()</script>\n",
            ),
            HtmlOptions::default(),
            &mut recorder,
        );
        let snippet = |kind, source: &str, line, column, scope, source_type, typescript| {
            (
                kind,
                source.to_owned(),
                line,
                column,
                scope,
                source_type,
                typescript,
            )
        };
        assert_eq!(
            recorder.0,
            [
                snippet(
                    InlineScript,
                    "\n          f();    \n",
                    1,
                    9,
                    Shared,
                    Configured,
                    false
                ),
                snippet(EventHandler, "g(\"x\")", 5, 13, Shared, Configured, false),
                snippet(JavascriptUrl, "h()", 5, 48, Shared, Configured, false),
                snippet(AngularStyleTemplate, "z", 6, 9, Shared, Angular, false),
                snippet(AngularStyleTemplate, "items", 6, 29, Shared, Angular, false),
                snippet(
                    AngularStyleTemplate,
                    " t ",
                    6,
                    45,
                    FreshEcma2020,
                    Angular,
                    false
                ),
                snippet(
                    InlineScript,
                    "let n: number;",
                    7,
                    19,
                    Shared,
                    Configured,
                    true
                ),
                snippet(
                    AngularStyleTemplate,
                    " y ",
                    5,
                    55,
                    FreshEcma2020,
                    Angular,
                    false
                ),
            ]
        );
    }

    #[test]
    fn script_source_types() {
        use SnippetSourceType::{Configured, Module};
        let source_types = |html: &str, vue_file: bool| {
            let mut recorder = Recorder::default();
            let options = HtmlOptions {
                vue_file,
                ..HtmlOptions::default()
            };
            run(html, options, &mut recorder);
            (recorder.0.into_iter())
                .map(|r| (r.1, r.5, r.6))
                .collect::<Vec<_>>()
        };
        let html = concat!(
            "<script>a</script>",
            "<script TYPE=\"Module\">b</script>",
            "<script type=\"text/babel\" data-plugins=\"transform-es2015-modules-umd\">c</script>",
            "<script type=\"text/babel\">d</script>",
            "<script type=\" text/javascript \" language=\"JavaScript1.2\">e</script>",
            "<script language=\"vbscript\">f</script>",
            "<script type=\"text/typescript\">g</script>",
        );
        let script = |s: &str, source_type, typescript| (s.to_owned(), source_type, typescript);
        assert_eq!(
            source_types(html, false),
            [
                script("a", Configured, false),
                script("b", Module, false),
                script("c", Module, false),
                script("d", Configured, false),
                script("e", Configured, false),
                script("g", Configured, true),
            ]
        );
        assert_eq!(
            source_types("<script>a</script><script lang=\"ts\">b</script>", true),
            [script("a", Module, false), script("b", Module, true)]
        );
    }

    #[test]
    fn deep_nesting() {
        // Neither parsing nor extraction recurses per nesting level.
        let depth = 50_000;
        let html = format!("{}{}", "<div a=1>".repeat(depth), "</div>".repeat(depth));
        let trap = run(&html, HtmlOptions::default(), &mut Recorder::default());
        assert_eq!(trap.matches("xmlElements(").count(), depth);
    }

    #[test]
    fn attribute_names() {
        for valid in [
            "a", "data-x", ":z", "[x]", "(y)", "[(z)]", "[x", "*ngIf", "@click", ":", "x.y",
        ] {
            assert!(is_valid_attribute_name(&utf16(valid)), "{valid}");
        }
        for invalid in [
            "",
            "#ref",
            "=6",
            "{{a}}",
            "a\"b",
            "é",
            "::[a]",
            "*:a(",
            "v-slot:[x]",
        ] {
            assert!(!is_valid_attribute_name(&utf16(invalid)), "{invalid}");
        }
    }

    #[test]
    fn event_handlers() {
        assert!(is_event_handler_name(&utf16("onclick")));
        assert!(is_event_handler_name(&utf16("ONDblClick")));
        assert!(!is_event_handler_name(&utf16("onmouseenter")));
        assert!(!is_event_handler_name(&utf16("on\u{212A}eydown")));
    }

    #[test]
    fn ng_for() {
        let expr = |s: &str| angular_for_loop_expression(&utf16(s));
        assert_eq!(expr("let x of xs"), Some(9));
        assert_eq!(expr("  let  item  of  items; let i = index"), Some(17));
        assert_eq!(expr("let x of(xs)"), Some(8));
        assert_eq!(expr("let x of"), Some(8));
        assert_eq!(expr("let x ofxs"), None);
        assert_eq!(expr("let x of xs\n"), None);
        assert_eq!(expr("const x of xs"), None);
    }
}
