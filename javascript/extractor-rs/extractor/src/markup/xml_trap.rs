//! TRAP tuples for XML-like documents (elements, attributes, comments, text and locations), as
//! the HTML and XML extraction write them.
//!
//! Port of the parts of `com.semmle.extractor.xml.XmlTrapWriter` (the CodeQL CLI's shared
//! extractor library) that they use.

use codeql_js_trap::{Label, TrapWriter};

/// Port of `XmlTrapWriter#insertElement(String, Label, int, Label, Label)`.
pub fn insert_element(
    tw: &mut TrapWriter,
    name: &str,
    parent: Label,
    index: usize,
    file: Label,
    label: Label,
) {
    tw.add_tuple(
        "xmlElements",
        &[
            label.into(),
            name.into(),
            parent.into(),
            index.into(),
            file.into(),
        ],
    );
}

/// Port of `XmlTrapWriter#insertAttribute(Label, String, String, int, Label, Label)`.
pub fn insert_attribute(
    tw: &mut TrapWriter,
    element: Label,
    name: &str,
    value: &str,
    index: usize,
    file: Label,
    label: Label,
) {
    tw.add_tuple(
        "xmlAttrs",
        &[
            label.into(),
            element.into(),
            name.into(),
            value.into(),
            index.into(),
            file.into(),
        ],
    );
}

/// Port of `XmlTrapWriter#insertComment`.
pub fn insert_comment(tw: &mut TrapWriter, text: &str, parent: Label, file: Label) -> Label {
    let label = tw.fresh_label();
    tw.add_tuple(
        "xmlComments",
        &[label.into(), text.into(), parent.into(), file.into()],
    );
    label
}

/// Port of `XmlTrapWriter#insertCharacters`.
pub fn insert_characters(
    tw: &mut TrapWriter,
    characters: &str,
    parent: Label,
    index: usize,
    cdata: bool,
    file: Label,
) -> Label {
    let label = tw.fresh_label();
    tw.add_tuple(
        "xmlChars",
        &[
            label.into(),
            characters.into(),
            parent.into(),
            index.into(),
            i32::from(cdata).into(),
            file.into(),
        ],
    );
    label
}

/// Port of `XmlTrapWriter#insertLocation(Label, Label, int, int, int, int)`, which YAML shares
/// with its own node-location `relation`.
#[allow(clippy::too_many_arguments)]
pub fn insert_location(
    tw: &mut TrapWriter,
    relation: &str,
    node: Label,
    file: Label,
    sl: i32,
    sc: i32,
    el: i32,
    ec: i32,
) {
    let location = tw.location(file, sl, sc, el, ec);
    tw.add_tuple(
        "locations_default",
        &[
            location.into(),
            file.into(),
            sl.into(),
            sc.into(),
            el.into(),
            ec.into(),
        ],
    );
    tw.add_tuple(relation, &[node.into(), location.into()]);
}
