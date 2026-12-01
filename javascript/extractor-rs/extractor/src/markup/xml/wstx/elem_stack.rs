// Derived from Woodstox 3.2.4 (wstx-asl), Copyright (c) 2004- Tatu Saloranta, licensed under the
// Apache License, Version 2.0 (see the crate's NOTICE file): com.ctc.wstx.sr.{InputElementStack,
// NsInputElementStack, AttributeCollector, NsAttributeCollector}, com.ctc.wstx.util.StringVector.

//! The namespace-aware element stack and attribute collector.

use std::rc::Rc;

use super::dtd::{
    CONTENT_ALLOW_ANY_TEXT, DtdValidator, ValidationContext, java_string_hash, normalize_spaces,
};
use super::error::{
    ERR_NS_REDECL_XML, ERR_NS_REDECL_XML_URI, ERR_NS_REDECL_XMLNS, ERR_NS_REDECL_XMLNS_URI,
    ERR_NS_UNDECLARED, ERR_NS_UNDECLARED_FOR_ATTR, Exc, Location, Res, message_format,
};
use super::scanner::{Name, Scanner};
use super::text::TextBuilder;

pub const XML_NS_URI: &str = "http://www.w3.org/XML/1998/namespace";
pub const XMLNS_ATTRIBUTE_NS_URI: &str = "http://www.w3.org/2000/xmlns/";

const XMLID_IX_NONE: i32 = -1;

/// Port of `com.ctc.wstx.sr.NsAttributeCollector`. Its hash area is kept because the
/// duplicate-attribute error names the attribute in the colliding hash slot.
pub struct AttrCollector {
    /// `(prefix, local name)` of each attribute.
    names: Vec<(Option<Name>, Name)>,
    values: TextBuilder,
    uris: Vec<Option<Name>>,
    /// `mAttrValues`: values set by normalisation or defaulting.
    overrides: Vec<Option<String>>,
    non_def_count: usize,
    xml_id_index: i32,
    ns_uris: TextBuilder,
    ns_prefixes: Vec<Option<Name>>,
    default_ns_declared: bool,
    /// `mAttrMap`, `mAttrHashSize` and `mAttrSpillEnd`.
    attr_map: Vec<i32>,
    attr_hash_size: usize,
    attr_spill_end: usize,
}

/// Which builder an attribute value goes to.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Builder {
    Attr,
    Ns,
}

impl AttrCollector {
    fn new() -> Self {
        AttrCollector {
            names: Vec::new(),
            values: TextBuilder::default(),
            uris: Vec::new(),
            overrides: Vec::new(),
            non_def_count: 0,
            xml_id_index: XMLID_IX_NONE,
            ns_uris: TextBuilder::default(),
            ns_prefixes: Vec::new(),
            default_ns_declared: false,
            attr_map: Vec::new(),
            attr_hash_size: 0,
            attr_spill_end: 0,
        }
    }

    /// Port of `NsAttributeCollector#reset`.
    fn reset(&mut self) {
        self.ns_uris.reset();
        self.default_ns_declared = false;
        self.ns_prefixes.clear();
        if !self.names.is_empty() {
            self.names.clear();
            self.values.reset();
            if self.xml_id_index >= 0 {
                self.xml_id_index = XMLID_IX_NONE;
            }
        }
    }

    pub fn count(&self) -> usize {
        self.names.len()
    }

    pub fn builder(&mut self, b: Builder) -> &mut TextBuilder {
        match b {
            Builder::Attr => &mut self.values,
            Builder::Ns => &mut self.ns_uris,
        }
    }

    /// Port of `NsAttributeCollector#getDefaultNsBuilder`: `None` for a duplicate.
    pub fn default_ns_builder(&mut self) -> Option<Builder> {
        if self.default_ns_declared {
            return None;
        }
        self.default_ns_declared = true;
        self.ns_prefixes.push(None);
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
        Some(Builder::Ns)
    }

    /// Port of `NsAttributeCollector#getAttrBuilder`.
    pub fn attr_builder(&mut self, prefix: Option<Name>, local: Name) -> Builder {
        let is_xml_id = prefix.as_deref() == Some("xml") && &*local == "id";
        self.names.push((prefix, local));
        if is_xml_id {
            self.xml_id_index = self.names.len() as i32 - 1;
        }
        Builder::Attr
    }

    /// Port of `NsAttributeCollector#resolveNamespaces`: the index of `xml:id`, or -1.
    fn resolve_namespaces(
        &mut self,
        sc: &Scanner,
        ns: &[(Option<Name>, Option<Name>)],
    ) -> Res<i32> {
        let count = self.names.len();
        self.non_def_count = count;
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
                        return Err(
                            sc.parse_error(message_format(ERR_NS_UNDECLARED_FOR_ATTR, &[p, local]))
                        );
                    }
                },
            };
            self.uris.push(uri);
        }
        if count == 0 {
            self.attr_hash_size = 0;
            self.attr_spill_end = 0;
            return Ok(self.xml_id_index);
        }
        let mut hash_count = 4;
        let min = count + (count >> 2);
        while hash_count < min {
            hash_count += hash_count;
        }
        self.attr_hash_size = hash_count;
        let min = hash_count + (hash_count >> 4);
        if self.attr_map.len() < min {
            self.attr_map = vec![0; min];
        } else {
            self.attr_map[..hash_count].fill(0);
        }
        let mask = hash_count - 1;
        let mut spill_index = hash_count;
        for i in 0..count {
            let hash = self.attr_hash(i);
            let index = (hash as usize) & mask;
            if self.attr_map[index] == 0 {
                self.attr_map[index] = i as i32 + 1;
            } else {
                let curr_index = (self.attr_map[index] - 1) as usize;
                if !self.spill_attr(i, curr_index, spill_index, hash, hash_count) {
                    // Java names the attribute in the hash slot, not necessarily the duplicate.
                    return Err(sc.parse_error(format!(
                        "Duplicate attribute '{}'.",
                        self.qname(curr_index)
                    )));
                }
                spill_index += 1;
                self.attr_map[spill_index] = i as i32;
                spill_index += 1;
            }
        }
        self.attr_spill_end = spill_index;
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

    /// Port of `NsAttributeCollector#spillAttr` for attribute `i`: `false` for a duplicate,
    /// otherwise records the hash at `spill_index` (growing the area like Java).
    fn spill_attr(
        &mut self,
        i: usize,
        curr_index: usize,
        spill_index: usize,
        hash: i32,
        hash_count: usize,
    ) -> bool {
        let (name, uri) = (Rc::clone(&self.names[i].1), self.uris[i].clone());
        if self.same_attr(curr_index, &name, uri.as_deref()) {
            return false;
        }
        if spill_index + 1 >= self.attr_map.len() {
            let len = self.attr_map.len();
            self.attr_map.resize(len + 8, 0);
        }
        let mut j = hash_count;
        while j < spill_index {
            if self.attr_map[j] == hash {
                let other = self.attr_map[j + 1] as usize;
                if self.same_attr(other, &name, uri.as_deref()) {
                    return false;
                }
            }
            j += 2;
        }
        self.attr_map[spill_index] = hash;
        true
    }

    /// Whether attribute `j` has this local name and URI (`spillAttr`'s check).
    fn same_attr(&self, j: usize, local: &str, uri: Option<&str>) -> bool {
        &*self.names[j].1 == local && self.uris[j].as_deref() == uri
    }

    /// `QName#toString` of attribute `i`.
    fn qname(&self, i: usize) -> String {
        match self.uris[i].as_deref() {
            None | Some("") => self.names[i].1.to_string(),
            Some(uri) => format!("{{{uri}}}{}", self.names[i].1),
        }
    }

    pub fn prefix(&self, i: usize) -> Option<&Name> {
        self.names[i].0.as_ref()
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
            _ => String::from_utf16_lossy(self.values.entry(i)),
        }
    }

    fn set_normalized_value(&mut self, i: usize, value: String) {
        if self.overrides.len() <= i {
            self.overrides.resize(i + 1, None);
        }
        self.overrides[i] = Some(value);
    }

    /// Port of `NsAttributeCollector#addDefaultAttribute`: the new index, or -1 for a
    /// duplicate.
    fn add_default_attribute(
        &mut self,
        local: &Name,
        uri: &str,
        prefix: Option<&Name>,
        value: String,
    ) -> i32 {
        let attr_index = self.names.len();
        if attr_index < 1 {
            // `initHashArea`.
            self.attr_hash_size = 4;
            self.attr_spill_end = 4;
            if self.attr_map.len() < 4 {
                self.attr_map = vec![0; 5];
            }
            self.attr_map[..4].fill(0);
        }
        // The candidate goes in first so that `spill_attr` can compare it.
        self.names.push((prefix.cloned(), Rc::clone(local)));
        self.uris.push(Some(Rc::from(uri)));
        let mut hash = java_string_hash(local);
        if !uri.is_empty() {
            hash ^= java_string_hash(uri);
        }
        let index = (hash as usize) & (self.attr_hash_size - 1);
        if self.attr_map[index] == 0 {
            self.attr_map[index] = attr_index as i32 + 1;
        } else {
            let curr_index = (self.attr_map[index] - 1) as usize;
            let spill_index = self.attr_spill_end;
            if !self.spill_attr(
                attr_index,
                curr_index,
                spill_index,
                hash,
                self.attr_hash_size,
            ) {
                self.names.pop();
                self.uris.pop();
                return -1;
            }
            self.attr_map[spill_index + 1] = attr_index as i32;
            self.attr_spill_end = spill_index + 2;
        }
        self.set_normalized_value(attr_index, value);
        attr_index as i32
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
    local: Option<Name>,
    uri: Option<Name>,
    default_ns: Option<Name>,
}

/// Port of `com.ctc.wstx.sr.NsInputElementStack`.
pub struct ElemStack {
    elements: Vec<Entry>,
    ns_counts: Vec<usize>,
    namespaces: Vec<(Option<Name>, Option<Name>)>,
    pub attrs: AttrCollector,
    validator: Option<DtdValidator>,
    ns_default_provider: bool,
    may_have_ns_defaults: bool,
}

/// The element stack as the validator's `ValidationContext`.
struct Ctx<'a> {
    elements: &'a [Entry],
    namespaces: &'a [(Option<Name>, Option<Name>)],
    attrs: &'a mut AttrCollector,
    location: &'a dyn Fn() -> Location,
}

impl ValidationContext for Ctx<'_> {
    /// Port of `NsInputElementStack#getNamespaceURI(String)`.
    fn namespace_uri(&self, prefix: &str) -> Option<Name> {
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

    fn add_default_attribute(
        &mut self,
        local: &Name,
        uri: &str,
        prefix: Option<&Name>,
        value: String,
    ) -> i32 {
        self.attrs.add_default_attribute(local, uri, prefix, value)
    }

    fn validation_location(&self) -> Location {
        (self.location)()
    }
}

impl ElemStack {
    pub fn new() -> Self {
        ElemStack {
            elements: Vec::new(),
            ns_counts: Vec::new(),
            namespaces: Vec::new(),
            attrs: AttrCollector::new(),
            validator: None,
            ns_default_provider: false,
            may_have_ns_defaults: false,
        }
    }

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
            local: Some(local),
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
        let ns_count = self.attrs.ns_uris.size();
        for i in 0..ns_count {
            let uri = String::from_utf16_lossy(self.attrs.ns_uris.entry(i));
            let prefix = self.attrs.ns_prefixes[i].clone();
            match prefix.as_deref() {
                Some("xmlns") => return Err(sc.parse_error(ERR_NS_REDECL_XMLNS)),
                Some("xml") => {
                    if uri != XML_NS_URI {
                        return Err(sc.parse_error(message_format(ERR_NS_REDECL_XML, &[&uri])));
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
                            return Err(sc.parse_error(message_format(
                                ERR_NS_REDECL_XML_URI,
                                &[prefix.as_deref().unwrap_or("null")],
                            )));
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
                None => return Err(sc.parse_error(message_format(ERR_NS_UNDECLARED, &[p]))),
            },
        };
        self.elements[top].uri = ns;
        let xmlid_ix = self.attrs.resolve_namespaces(sc, &self.namespaces)?;
        let Some(vld) = &mut self.validator else {
            if xmlid_ix >= 0 {
                let ix = xmlid_ix as usize;
                let start = self.attrs.values.offset(ix);
                let end = self.attrs.values.offset(ix + 1);
                if let Some(v) = normalize_spaces(&self.attrs.values.chars()[start..end]) {
                    self.attrs
                        .set_normalized_value(ix, String::from_utf16_lossy(&v));
                }
            }
            return Ok(CONTENT_ALLOW_ANY_TEXT);
        };
        let local = self.elements[top]
            .local
            .clone()
            .unwrap_or_else(|| Rc::from(""));
        vld.validate_element_start(&local, prefix.as_ref());
        for nr in 0..self.attrs.count() {
            let start = self.attrs.values.offset(nr);
            let end = self.attrs.values.offset(nr + 1);
            let norm = vld.validate_attribute(
                &self.attrs.names[nr].1,
                self.attrs.names[nr].0.as_ref(),
                &self.attrs.values.chars()[start..end],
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

    pub fn depth(&self) -> usize {
        self.elements.len()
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

    /// `getLocalName()` (Java's `null` for the populator's dummy element never occurs).
    pub fn local_name(&self) -> Res<Name> {
        Ok(self.top()?.local.clone().unwrap_or_else(|| Rc::from("")))
    }

    /// `getNsURI()`.
    pub fn ns_uri(&self) -> Res<Option<Name>> {
        Ok(self.top()?.uri.clone())
    }

    /// Port of `NsInputElementStack#getTopElementDesc`.
    pub fn top_element_desc(&self) -> Res<String> {
        let top = self.top()?;
        let local = top.local.as_deref().unwrap_or("null");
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

impl Default for ElemStack {
    fn default() -> Self {
        Self::new()
    }
}
