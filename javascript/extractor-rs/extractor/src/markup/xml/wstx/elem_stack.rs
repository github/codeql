// Derived from Woodstox 3.2.4 (wstx-asl), Copyright (c) 2004- Tatu Saloranta, licensed under the
// Apache License, Version 2.0 (see the crate's NOTICE file): com.ctc.wstx.sr.{InputElementStack,
// NsInputElementStack, AttributeCollector, NsAttributeCollector}, com.ctc.wstx.util.StringVector.

//! The namespace-aware element stack and attribute collector.

use std::collections::HashSet;
use std::rc::Rc;

use super::dtd::{CONTENT_ALLOW_ANY_TEXT, DtdValidator, java_string_hash, normalize_spaces};
use super::error::{ERR_NS_REDECL_XMLNS, ERR_NS_REDECL_XMLNS_URI, Exc, Location, Res};
use super::scanner::{Name, Scanner};

pub const XML_NS_URI: &str = "http://www.w3.org/XML/1998/namespace";
pub const XMLNS_ATTRIBUTE_NS_URI: &str = "http://www.w3.org/2000/xmlns/";

/// Port of `com.ctc.wstx.sr.NsAttributeCollector`.
#[derive(Default)]
pub struct AttrCollector {
    /// `(prefix, local name)` of each attribute.
    names: Vec<(Option<Name>, Name)>,
    /// The attribute values and (`ns_uris`) namespace URIs, Java's `TextBuilder` entries.
    values: Vec<Vec<u16>>,
    uris: Vec<Option<Name>>,
    /// `mAttrValues`: values set by normalisation or defaulting.
    overrides: Vec<Option<String>>,
    xml_id_index: Option<usize>,
    ns_uris: Vec<Vec<u16>>,
    ns_prefixes: Vec<Option<Name>>,
    default_ns_declared: bool,
    /// The `(local name, URI)` of each attribute, which Java finds in its hash area.
    seen: HashSet<(Name, Option<Name>)>,
}

/// Which builder an attribute value goes to.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Builder {
    Attr,
    Ns,
}

impl AttrCollector {
    /// Port of `NsAttributeCollector#reset`.
    fn reset(&mut self) {
        self.ns_uris.clear();
        self.default_ns_declared = false;
        self.ns_prefixes.clear();
        self.names.clear();
        self.values.clear();
        self.xml_id_index = None;
    }

    pub fn count(&self) -> usize {
        self.names.len()
    }

    /// The value being collected.
    pub fn builder(&mut self, b: Builder) -> &mut Vec<u16> {
        let entries = match b {
            Builder::Attr => &mut self.values,
            Builder::Ns => &mut self.ns_uris,
        };
        entries.last_mut().expect("a value was started")
    }

    /// Port of `NsAttributeCollector#getDefaultNsBuilder`: `None` for a duplicate.
    pub fn default_ns_builder(&mut self) -> Option<Builder> {
        if self.default_ns_declared {
            return None;
        }
        self.default_ns_declared = true;
        self.ns_prefixes.push(None);
        self.ns_uris.push(Vec::new());
        Some(Builder::Ns)
    }

    /// Port of `NsAttributeCollector#getNsBuilder`: `None` for a duplicate.
    pub fn ns_builder(&mut self, prefix: &Name) -> Option<Builder> {
        if self
            .ns_prefixes
            .iter()
            .any(|p| p.as_deref() == Some(&**prefix))
        {
            return None;
        }
        self.ns_prefixes.push(Some(Rc::clone(prefix)));
        self.ns_uris.push(Vec::new());
        Some(Builder::Ns)
    }

    /// Port of `NsAttributeCollector#getAttrBuilder`.
    pub fn attr_builder(&mut self, prefix: Option<Name>, local: Name) -> Builder {
        let is_xml_id = prefix.as_deref() == Some("xml") && &*local == "id";
        self.names.push((prefix, local));
        if is_xml_id {
            self.xml_id_index = Some(self.names.len() - 1);
        }
        self.values.push(Vec::new());
        Builder::Attr
    }

    /// Port of `NsAttributeCollector#resolveNamespaces`: the index of `xml:id`.
    fn resolve_namespaces(
        &mut self,
        sc: &Scanner,
        ns: &[(Option<Name>, Option<Name>)],
    ) -> Res<Option<usize>> {
        let count = self.names.len();
        self.uris.clear();
        self.overrides.clear();
        self.overrides.resize(count, None);
        for i in 0..count {
            let (prefix, local) = &self.names[i];
            let uri = match prefix.as_deref() {
                None => None,
                Some("xml") => Some(Rc::from(XML_NS_URI)),
                Some(p) => match find_last_from_map(ns, p) {
                    Some(uri) => Some(uri),
                    None => {
                        return Err(sc.parse_error(format!(
                            "Undeclared namespace prefix \"{p}\" (for attribute \"{local}\")"
                        )));
                    }
                },
            };
            self.uris.push(uri);
        }
        self.seen.clear();
        for i in 0..count {
            if !self
                .seen
                .insert((Rc::clone(&self.names[i].1), self.uris[i].clone()))
            {
                // Java names the first attribute in the duplicate's slot of its hash area (the
                // smallest power of two from 4 that is at least 5/4 of the count), not
                // necessarily the attribute it duplicates.
                let mut slots = 4;
                while slots < count + (count >> 2) {
                    slots += slots;
                }
                let slot = |j| self.attr_hash(j) as usize & (slots - 1);
                let first = (0..i).find(|&j| slot(j) == slot(i)).unwrap_or(i);
                return Err(sc.parse_error(format!("Duplicate attribute '{}'.", self.qname(first))));
            }
        }
        Ok(self.xml_id_index)
    }

    /// The hash of attribute `i` in the hash area: `name.hashCode() ^ uri.hashCode()`.
    fn attr_hash(&self, i: usize) -> i32 {
        let mut hash = java_string_hash(&self.names[i].1);
        if let Some(uri) = &self.uris[i] {
            hash ^= java_string_hash(uri);
        }
        hash
    }

    /// `QName#toString` of attribute `i`.
    fn qname(&self, i: usize) -> String {
        match self.uris[i].as_deref() {
            None | Some("") => self.names[i].1.to_string(),
            Some(uri) => format!("{{{uri}}}{}", self.names[i].1),
        }
    }

    pub fn local_name(&self, i: usize) -> &Name {
        &self.names[i].1
    }

    pub fn uri(&self, i: usize) -> Option<&Name> {
        self.uris.get(i).and_then(Option::as_ref)
    }

    /// Port of `AttributeCollector#getValue(int)`.
    pub fn value(&self, i: usize) -> String {
        match self.overrides.get(i) {
            Some(Some(v)) => v.clone(),
            _ => String::from_utf16_lossy(&self.values[i]),
        }
    }

    /// The parsed value of attribute `i` (empty if it has none).
    fn value_chars(&self, i: usize) -> &[u16] {
        self.values.get(i).map_or(&[], Vec::as_slice)
    }

    fn set_normalized_value(&mut self, i: usize, value: String) {
        if self.overrides.len() <= i {
            self.overrides.resize(i + 1, None);
        }
        self.overrides[i] = Some(value);
    }

    /// Port of `NsAttributeCollector#addDefaultAttribute` (a duplicate is not added).
    pub fn add_default_attribute(
        &mut self,
        local: &Name,
        uri: &str,
        prefix: Option<&Name>,
        value: String,
    ) {
        let uri: Name = Rc::from(uri);
        if !self.seen.insert((Rc::clone(local), Some(Rc::clone(&uri)))) {
            return;
        }
        let attr_index = self.names.len();
        self.names.push((prefix.cloned(), Rc::clone(local)));
        self.uris.push(Some(uri));
        self.set_normalized_value(attr_index, value);
    }
}

/// Port of `StringVector#findLastFromMap` over `(prefix, uri)` pairs.
fn find_last_from_map(ns: &[(Option<Name>, Option<Name>)], prefix: &str) -> Option<Name> {
    ns.iter()
        .rev()
        .find(|(p, _)| p.as_deref() == Some(prefix))
        .and_then(|(_, uri)| uri.clone())
}

struct Entry {
    prefix: Option<Name>,
    local: Name,
    uri: Option<Name>,
    default_ns: Option<Name>,
}

/// Port of `com.ctc.wstx.sr.NsInputElementStack`.
#[derive(Default)]
pub struct ElemStack {
    elements: Vec<Entry>,
    ns_counts: Vec<usize>,
    namespaces: Vec<(Option<Name>, Option<Name>)>,
    pub attrs: AttrCollector,
    validator: Option<DtdValidator>,
    ns_default_provider: bool,
    may_have_ns_defaults: bool,
}

/// The element stack as the validator's `ValidationContext`; `location` is
/// `getValidationLocation()`, the reader's location.
pub struct Ctx<'a> {
    elements: &'a [Entry],
    namespaces: &'a [(Option<Name>, Option<Name>)],
    pub attrs: &'a mut AttrCollector,
    pub location: &'a dyn Fn() -> Location,
}

impl Ctx<'_> {
    /// Port of `NsInputElementStack#getNamespaceURI(String)`.
    pub fn namespace_uri(&self, prefix: &str) -> Option<Name> {
        if prefix.is_empty() {
            return self.elements.last().and_then(|e| e.default_ns.clone());
        }
        if prefix == "xml" {
            return Some(Rc::from(XML_NS_URI));
        }
        if prefix == "xmlns" {
            return Some(Rc::from(XMLNS_ATTRIBUTE_NS_URI));
        }
        find_last_from_map(self.namespaces, prefix)
    }
}

impl ElemStack {
    /// Port of `NsInputElementStack#setAutomaticDTDValidator`.
    pub fn set_validator(&mut self, validator: DtdValidator) {
        self.ns_default_provider = validator.has_ns_defaults();
        self.validator = Some(validator);
    }

    /// Port of `NsInputElementStack#push(String, String)`.
    pub fn push(&mut self, prefix: Option<Name>, local: Name) {
        let default_ns = self.elements.last().and_then(|e| e.default_ns.clone());
        if self.ns_default_provider
            && let Some(v) = &mut self.validator
        {
            self.may_have_ns_defaults = v.may_have_ns_defaults(prefix.as_ref(), &local);
        }
        self.elements.push(Entry {
            prefix,
            local,
            uri: None,
            default_ns,
        });
        self.ns_counts.push(self.namespaces.len());
        self.attrs.reset();
    }

    /// Port of `NsInputElementStack#pop`: the content the parent element allows.
    pub fn pop(&mut self) -> Res<i32> {
        if self.elements.is_empty() {
            return Err(Exc::illegal_state("Popping from empty stack."));
        }
        let result = match &mut self.validator {
            None => CONTENT_ALLOW_ANY_TEXT,
            Some(v) => v.validate_element_end()?,
        };
        self.elements.pop();
        let count = self.ns_counts.pop().unwrap_or(0);
        self.namespaces.truncate(count);
        Ok(result)
    }

    /// Port of `NsInputElementStack#resolveAndValidateElement`.
    pub fn resolve_and_validate_element(&mut self, sc: &Scanner) -> Res<i32> {
        if self.elements.is_empty() {
            return Err(Exc::illegal_state("Calling validate() on empty stack."));
        }
        for i in 0..self.attrs.ns_uris.len() {
            let uri = String::from_utf16_lossy(&self.attrs.ns_uris[i]);
            let prefix = self.attrs.ns_prefixes[i].clone();
            match prefix.as_deref() {
                Some("xmlns") => return Err(sc.parse_error(ERR_NS_REDECL_XMLNS)),
                Some("xml") => {
                    if uri != XML_NS_URI {
                        return Err(sc.parse_error(format!("Trying to redeclare prefix xml from its default URI http://www.w3.org/XML/1998/namespace to \"{uri}\"")));
                    }
                }
                _ => {
                    let uri: Option<Name> = if uri.is_empty() {
                        None
                    } else {
                        Some(Rc::from(uri))
                    };
                    if prefix.is_none()
                        && let Some(top) = self.elements.last_mut()
                    {
                        top.default_ns.clone_from(&uri);
                    }
                    match uri.as_deref() {
                        Some(XML_NS_URI) => {
                            // Java's pattern quotes its own `{0}`, so the prefix is not shown.
                            return Err(sc.parse_error("Trying to bind URI http://www.w3.org/XML/1998/namespace to prefix \"{0}\" (can only bind to xml)"));
                        }
                        Some(XMLNS_ATTRIBUTE_NS_URI) => {
                            // Java passes the pattern without formatting it.
                            return Err(sc.parse_error(ERR_NS_REDECL_XMLNS_URI));
                        }
                        _ => {}
                    }
                    self.namespaces.push((prefix, uri));
                }
            }
        }
        if self.may_have_ns_defaults {
            self.check_ns_defaults(sc)?;
        }
        let top = self.elements.len() - 1;
        let prefix = self.elements[top].prefix.clone();
        let ns = match prefix.as_deref() {
            None | Some("") => self.elements[top].default_ns.clone(),
            Some("xml") => Some(Rc::from(XML_NS_URI)),
            Some(p) => match find_last_from_map(&self.namespaces, p) {
                Some(uri) => Some(uri),
                None => return Err(sc.parse_error(format!("Undeclared namespace prefix \"{p}\""))),
            },
        };
        self.elements[top].uri = ns;
        let xmlid_ix = self.attrs.resolve_namespaces(sc, &self.namespaces)?;
        let Some(vld) = &mut self.validator else {
            if let Some(ix) = xmlid_ix
                && let Some(v) = normalize_spaces(self.attrs.value_chars(ix))
            {
                self.attrs
                    .set_normalized_value(ix, String::from_utf16_lossy(&v));
            }
            return Ok(CONTENT_ALLOW_ANY_TEXT);
        };
        vld.validate_element_start(&self.elements[top].local, prefix.as_ref());
        for nr in 0..self.attrs.count() {
            let norm = vld.validate_attribute(
                &self.attrs.names[nr].1,
                self.attrs.names[nr].0.as_ref(),
                self.attrs.value_chars(nr),
            );
            if let Some(v) = norm {
                self.attrs
                    .set_normalized_value(nr, String::from_utf16_lossy(&v));
            }
        }
        let location = || sc.start_location();
        let mut ctx = Ctx {
            elements: &self.elements,
            namespaces: &self.namespaces,
            attrs: &mut self.attrs,
            location: &location,
        };
        vld.validate_element_and_attributes(&mut ctx)
    }

    /// Port of `DTDValidatorBase#checkNsDefaults`.
    fn check_ns_defaults(&mut self, _sc: &Scanner) -> Res<()> {
        let Some(vld) = &self.validator else {
            return Ok(());
        };
        for (prefix, attr) in vld.ns_defaults() {
            if !self.is_prefix_locally_declared(&prefix) {
                let uri = attr.default_value()?;
                self.add_ns_binding(&prefix, &uri);
            }
        }
        Ok(())
    }

    /// Port of `NsInputElementStack#isPrefixLocallyDeclared`.
    fn is_prefix_locally_declared(&self, prefix: &str) -> bool {
        let offset = self.ns_counts.last().copied().unwrap_or(0);
        self.namespaces[offset..].iter().any(|(p, _)| match p {
            None => prefix.is_empty(),
            Some(p) => !prefix.is_empty() && **p == *prefix,
        })
    }

    /// Port of `NsInputElementStack#addNsBinding`.
    fn add_ns_binding(&mut self, prefix: &str, uri: &str) {
        let uri: Option<Name> = if uri.is_empty() {
            None
        } else {
            Some(Rc::from(uri))
        };
        let prefix: Option<Name> = if prefix.is_empty() {
            if let Some(top) = self.elements.last_mut() {
                top.default_ns.clone_from(&uri);
            }
            None
        } else {
            Some(Rc::from(prefix))
        };
        self.namespaces.push((prefix, uri));
    }

    pub fn is_empty(&self) -> bool {
        self.elements.is_empty()
    }

    fn top(&self) -> Res<&Entry> {
        self.elements
            .last()
            .ok_or_else(|| Exc::illegal_state("Illegal access, empty stack."))
    }

    /// `getPrefix()`.
    pub fn prefix(&self) -> Res<Option<Name>> {
        Ok(self.top()?.prefix.clone())
    }

    /// `getLocalName()`.
    pub fn local_name(&self) -> Res<Name> {
        Ok(Rc::clone(&self.top()?.local))
    }

    /// `getNsURI()`.
    pub fn ns_uri(&self) -> Res<Option<Name>> {
        Ok(self.top()?.uri.clone())
    }

    /// Port of `NsInputElementStack#getTopElementDesc`.
    pub fn top_element_desc(&self) -> Res<String> {
        let top = self.top()?;
        let local = &*top.local;
        Ok(match top.prefix.as_deref() {
            None | Some("") => local.to_owned(),
            Some(p) => format!("{p}:{local}"),
        })
    }

    /// Port of `NsInputElementStack#getCurrentNsCount`.
    pub fn current_ns_count(&self) -> usize {
        let offset = self.ns_counts.last().copied().unwrap_or(0);
        self.namespaces.len() - offset
    }

    /// `getLocalNsPrefix(i)` and `getLocalNsURI(i)`.
    pub fn local_ns(&self, i: usize) -> (Option<Name>, Option<Name>) {
        let offset = self.ns_counts.last().copied().unwrap_or(0);
        self.namespaces[offset + i].clone()
    }
}

#[cfg(test)]
mod tests {
    use super::super::{io::Recycler, reader::StreamReader};
    use super::*;

    #[test]
    fn duplicate_attribute_names_the_first_attribute_in_its_hash_slot() {
        // "a" and "e" share a slot of the 4-slot hash area.
        let xml: Rc<[u8]> = Rc::from(&b"<r a='1' e='2' e='3'/>"[..]);
        let mut reader = StreamReader::new(xml, Recycler::default()).ok().unwrap();
        let err = loop {
            if let Err(e) = reader.next() {
                break e;
            }
        };
        assert!(err.message().starts_with("Duplicate attribute 'a'."));
    }
}
