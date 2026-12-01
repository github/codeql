// Derived from Woodstox 3.2.4 (wstx-asl), Copyright (c) 2004- Tatu Saloranta, licensed under the
// Apache License, Version 2.0 (see the crate's NOTICE file): com.ctc.wstx.dtd.{NameKey,
// DTDElement, DTDAttribute and its subclasses, DefaultAttrValue, DTDSubsetImpl,
// DTDValidatorBase, DTDTypingNonValidator}, com.ctc.wstx.util.StringUtil#normalizeSpaces.

//! The DTD model and the non-validating "typing" validator the populator's reader uses.
//!
//! The validator adds default attributes, normalises the values of non-CDATA attributes and
//! tells the reader which elements have element-only content.

pub mod reader;

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use super::error::{ERR_DTD_UNDECLARED_ENTITY, Exc, Location, Res, StreamClass, message_format};
use super::scanner::{EntityDecl, Name};

/// `XMLValidator.CONTENT_ALLOW_*`.
pub const CONTENT_ALLOW_NONE: i32 = 0;
pub const CONTENT_ALLOW_WS: i32 = 1;
pub const CONTENT_ALLOW_VALIDATABLE_TEXT: i32 = 2;
pub const CONTENT_ALLOW_ANY_TEXT: i32 = 3;
pub const CONTENT_ALLOW_UNDEFINED: i32 = 4;

/// Port of `com.ctc.wstx.dtd.NameKey`; an empty prefix is no prefix.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct NameKey {
    pub prefix: Option<Name>,
    pub local: Name,
}

impl NameKey {
    pub fn new(prefix: Option<Name>, local: Name) -> Self {
        NameKey {
            prefix: prefix.filter(|p| !p.is_empty()),
            local,
        }
    }

    /// Port of `NameKey#isaNsDeclaration`.
    pub fn is_ns_declaration(&self) -> bool {
        match &self.prefix {
            None => &*self.local == "xmlns",
            Some(p) => &**p == "xmlns",
        }
    }

    /// Port of `NameKey#isXmlReservedAttr` (namespace-aware).
    pub fn is_xml_reserved_attr(&self, local: &str) -> bool {
        self.prefix.as_deref() == Some("xml") && &*self.local == local
    }
}

impl std::fmt::Display for NameKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.prefix {
            Some(p) if !p.is_empty() => write!(f, "{p}:{}", self.local),
            _ => write!(f, "{}", self.local),
        }
    }
}

pub const TYPE_CDATA: i32 = 0;
pub const TYPE_ENUMERATED: i32 = 1;
pub const TYPE_ID: i32 = 2;
pub const TYPE_IDREF: i32 = 3;
pub const TYPE_IDREFS: i32 = 4;
pub const TYPE_ENTITY: i32 = 5;
pub const TYPE_ENTITIES: i32 = 6;
pub const TYPE_NOTATION: i32 = 7;
pub const TYPE_NMTOKEN: i32 = 8;
pub const TYPE_NMTOKENS: i32 = 9;

const DEF_DEFAULT: i32 = 1;
const DEF_IMPLIED: i32 = 2;
const DEF_REQUIRED: i32 = 3;
const DEF_FIXED: i32 = 4;

/// Port of `com.ctc.wstx.dtd.DefaultAttrValue`.
#[derive(Clone, Debug)]
pub struct DefaultAttrValue {
    def_type: i32,
    pub value: Option<String>,
    /// The first undeclared entity the value referred to: name, location, whether a PE.
    undeclared: Option<(Name, Location, bool)>,
}

impl DefaultAttrValue {
    pub fn implied() -> Self {
        Self::new(DEF_IMPLIED)
    }

    pub fn required() -> Self {
        Self::new(DEF_REQUIRED)
    }

    pub fn fixed() -> Self {
        Self::new(DEF_FIXED)
    }

    pub fn optional() -> Self {
        Self::new(DEF_DEFAULT)
    }

    fn new(def_type: i32) -> Self {
        DefaultAttrValue {
            def_type,
            value: None,
            undeclared: None,
        }
    }

    pub fn add_undeclared(&mut self, name: Name, loc: Location, is_pe: bool) {
        if self.undeclared.is_none() {
            self.undeclared = Some((name, loc, is_pe));
        }
    }

    pub fn has_default_value(&self) -> bool {
        self.def_type == DEF_DEFAULT || self.def_type == DEF_FIXED
    }

    pub fn is_special(&self) -> bool {
        self.def_type != DEF_IMPLIED
    }

    pub fn is_fixed(&self) -> bool {
        self.def_type == DEF_FIXED
    }
}

/// Port of `com.ctc.wstx.dtd.DTDAttribute` (the subclasses only differ in their type here).
#[derive(Debug)]
pub struct DtdAttr {
    pub name: NameKey,
    pub value_type: i32,
    pub special_index: i32,
    pub def: RefCell<DefaultAttrValue>,
}

impl DtdAttr {
    /// Port of `DTDAttribute#getDefaultValue`: an undeclared entity in the default value is a
    /// fatal validation problem.
    pub fn default_value(&self) -> Res<String> {
        let def = self.def.borrow();
        if let Some((name, loc, is_pe)) = &def.undeclared {
            let kind = if *is_pe { "parsed" } else { "general" };
            return Err(Exc::stream(
                StreamClass::Validation,
                message_format(ERR_DTD_UNDECLARED_ENTITY, &[kind, name]),
                Some(loc.clone()),
            ));
        }
        Ok(def.value.clone().unwrap_or_default())
    }

    /// Port of `DTDAttribute#normalizeDefault` (a no-op for CDATA attributes).
    pub fn normalize_default(&self) {
        if self.value_type == TYPE_CDATA {
            return;
        }
        let mut def = self.def.borrow_mut();
        if let Some(v) = &def.value
            && !v.is_empty()
        {
            let units: Vec<u16> = v.encode_utf16().collect();
            if let Some(s) = normalize_spaces(&units) {
                def.value = Some(String::from_utf16_lossy(&s));
            }
        }
    }
}

/// Port of `com.ctc.wstx.dtd.DTDElement`.
#[derive(Debug)]
pub struct DtdElement {
    pub name: NameKey,
    pub location: Location,
    pub allowed_content: i32,
    pub attrs: Option<HashMap<NameKey, Rc<DtdAttr>>>,
    pub special_attrs: Vec<Rc<DtdAttr>>,
    any_fixed: bool,
    any_defaults: bool,
    validate_attrs: bool,
    /// `mNsDefaults`, in Java `HashMap` iteration order once the DTD is complete.
    pub ns_defaults: Option<Vec<(String, Rc<DtdAttr>)>>,
}

impl DtdElement {
    pub fn placeholder(location: Location, name: NameKey) -> Self {
        Self::defined(location, name, CONTENT_ALLOW_UNDEFINED)
    }

    pub fn defined(location: Location, name: NameKey, allowed_content: i32) -> Self {
        DtdElement {
            name,
            location,
            allowed_content,
            attrs: None,
            special_attrs: Vec::new(),
            any_fixed: false,
            any_defaults: false,
            validate_attrs: false,
            ns_defaults: None,
        }
    }

    pub fn is_defined(&self) -> bool {
        self.allowed_content != CONTENT_ALLOW_UNDEFINED
    }

    /// Port of `DTDElement#define`: the declared element keeps the placeholder's attributes.
    #[must_use]
    pub fn define(self, location: Location, allowed_content: i32) -> Self {
        DtdElement {
            location,
            allowed_content,
            ..self
        }
    }

    /// Port of `DTDElement#addAttribute`; `None` if the attribute was declared before.
    pub fn add_attribute(
        &mut self,
        name: NameKey,
        value_type: i32,
        def: DefaultAttrValue,
    ) -> Option<Rc<DtdAttr>> {
        let special = def.is_special();
        let attrs = self.attrs.get_or_insert_with(HashMap::new);
        if attrs.contains_key(&name) {
            return None;
        }
        let special_index = if special {
            self.special_attrs.len() as i32
        } else {
            -1
        };
        let attr = Rc::new(DtdAttr {
            name: name.clone(),
            value_type,
            special_index,
            def: RefCell::new(def),
        });
        attrs.insert(name, Rc::clone(&attr));
        if special {
            self.special_attrs.push(Rc::clone(&attr));
        }
        let def = attr.def.borrow();
        if !self.any_fixed {
            self.any_fixed = def.is_fixed();
        }
        if !self.validate_attrs {
            self.validate_attrs = value_type != TYPE_CDATA;
        }
        if !self.any_defaults {
            self.any_defaults = def.has_default_value();
        }
        drop(def);
        Some(attr)
    }

    /// Port of `DTDElement#addNsDefault`; `None` if the prefix had a default before.
    pub fn add_ns_default(
        &mut self,
        name: &NameKey,
        value_type: i32,
        def: DefaultAttrValue,
    ) -> Option<Rc<DtdAttr>> {
        let attr = Rc::new(DtdAttr {
            value_type: if value_type == TYPE_CDATA {
                TYPE_CDATA
            } else {
                TYPE_NMTOKEN
            },
            name: name.clone(),
            special_index: -1,
            def: RefCell::new(def),
        });
        let prefix = if name.prefix.is_none() {
            String::new()
        } else {
            name.local.to_string()
        };
        let defaults = self.ns_defaults.get_or_insert_with(Vec::new);
        if defaults.iter().any(|(p, _)| *p == prefix) {
            return None;
        }
        defaults.push((prefix, Rc::clone(&attr)));
        Some(attr)
    }

    /// Orders the namespace defaults like the iteration of Java's `HashMap`.
    pub fn finish(&mut self) {
        if let Some(defaults) = self.ns_defaults.take() {
            self.ns_defaults = Some(java_hash_map_order(defaults, |(k, _)| java_string_hash(k)));
        }
    }

    /// Port of `DTDElement#getAllowedContentIfSpace`.
    pub fn allowed_content_if_space(&self) -> i32 {
        if self.allowed_content <= CONTENT_ALLOW_WS {
            CONTENT_ALLOW_WS
        } else {
            CONTENT_ALLOW_ANY_TEXT
        }
    }
}

/// `String#hashCode`.
pub fn java_string_hash(s: &str) -> i32 {
    s.encode_utf16()
        .fold(0i32, |h, c| h.wrapping_mul(31).wrapping_add(i32::from(c)))
}

/// The iteration order of a `java.util.HashMap` (default capacity and load factor) after
/// inserting `entries` in order: by bucket of the final table, then by insertion order.
fn java_hash_map_order<T>(entries: Vec<T>, hash: impl Fn(&T) -> i32) -> Vec<T> {
    let mut capacity: usize = 16;
    while entries.len() > capacity * 3 / 4 {
        capacity *= 2;
    }
    let mut keyed: Vec<(usize, T)> = entries
        .into_iter()
        .map(|e| {
            let h = hash(&e);
            let spread = (h ^ ((h as u32) >> 16) as i32) as u32 as usize;
            (spread & (capacity - 1), e)
        })
        .collect();
    keyed.sort_by_key(|(bucket, _)| *bucket);
    keyed.into_iter().map(|(_, e)| e).collect()
}

/// Port of `com.ctc.wstx.dtd.DTDSubsetImpl` (as a non-validating reader uses it).
#[derive(Debug, Default)]
pub struct DtdSubset {
    pub general_entities: Option<HashMap<Name, Rc<EntityDecl>>>,
    pub param_entities: Option<HashMap<Name, Rc<EntityDecl>>>,
    pub elements: Option<HashMap<NameKey, Rc<DtdElement>>>,
    pub has_ns_defaults: bool,
}

/// Port of `StringUtil#normalizeSpaces`: `None` if the text needs no change.
pub fn normalize_spaces(buf: &[u16]) -> Option<Vec<u16>> {
    const SP: u16 = 0x20;
    if buf.is_empty() {
        return Some(Vec::new());
    }
    let orig_end = buf.len() - 1;
    let mut start = 0;
    let mut end = orig_end;
    while start <= end && buf[start] == SP {
        start += 1;
    }
    if start > end {
        return Some(Vec::new());
    }
    while end > start && buf[end] == SP {
        end -= 1;
    }
    let mut i = start + 1;
    while i < end {
        if buf[i] == SP {
            if buf[i + 1] == SP {
                break;
            }
            i += 2;
        } else {
            i += 1;
        }
    }
    if i >= end {
        if start == 0 && end == orig_end {
            return None;
        }
        return Some(buf[start..=end].to_vec());
    }
    let mut sb = buf[start..i].to_vec();
    while i <= end {
        let c = buf[i];
        i += 1;
        if c == SP {
            sb.push(SP);
            loop {
                let c = buf[i];
                i += 1;
                if c != SP {
                    sb.push(c);
                    break;
                }
            }
        } else {
            sb.push(c);
        }
    }
    Some(sb)
}

/// Port of `com.ctc.wstx.dtd.DTDTypingNonValidator` (with `DTDValidatorBase`).
pub struct DtdValidator {
    elem_specs: Rc<HashMap<NameKey, Rc<DtdElement>>>,
    has_ns_defaults: bool,
    curr_elem: Option<Rc<DtdElement>>,
    /// `mElems` with its Java array length.
    elems: Vec<Option<Rc<DtdElement>>>,
    elem_count: i32,
    curr_attr_defs: Option<Rc<DtdElement>>,
    attr_specs: Vec<Option<Rc<DtdAttr>>>,
    attr_count: usize,
    has_attr_defaults: bool,
    curr_default_attrs: Vec<bool>,
    has_normalizable_attrs: bool,
}

/// What the validator needs from the element stack (`ValidationContext`).
pub trait ValidationContext {
    /// `getNamespaceURI(prefix)`.
    fn namespace_uri(&self, prefix: &str) -> Option<Name>;
    /// `addDefaultAttribute`: the attribute's index, or -1 for a duplicate.
    fn add_default_attribute(
        &mut self,
        local: &Name,
        uri: &str,
        prefix: Option<&Name>,
        value: String,
    ) -> i32;
    /// `getValidationLocation()`: the reader's location.
    fn validation_location(&self) -> Location;
}

impl DtdValidator {
    pub fn new(subset: &DtdSubset) -> Self {
        let elem_specs = subset.elements.clone().unwrap_or_default();
        DtdValidator {
            elem_specs: Rc::new(elem_specs),
            has_ns_defaults: subset.has_ns_defaults,
            curr_elem: None,
            elems: vec![None; 16],
            elem_count: 0,
            curr_attr_defs: None,
            attr_specs: vec![None; 16],
            attr_count: 0,
            has_attr_defaults: false,
            curr_default_attrs: Vec::new(),
            has_normalizable_attrs: false,
        }
    }

    pub fn has_ns_defaults(&self) -> bool {
        self.has_ns_defaults
    }

    fn lookup(&self, prefix: Option<&Name>, local: &Name) -> Option<Rc<DtdElement>> {
        let key = NameKey::new(prefix.cloned(), Rc::clone(local));
        self.elem_specs.get(&key).cloned()
    }

    /// Port of `DTDValidatorBase#mayHaveNsDefaults`.
    pub fn may_have_ns_defaults(&mut self, prefix: Option<&Name>, local: &Name) -> bool {
        let elem = self.lookup(prefix, local);
        let has = elem.as_ref().is_some_and(|e| e.ns_defaults.is_some());
        self.curr_elem = elem;
        has
    }

    /// The namespace defaults `checkNsDefaults` applies, in iteration order.
    pub fn ns_defaults(&self) -> Vec<(String, Rc<DtdAttr>)> {
        self.curr_elem
            .as_ref()
            .and_then(|e| e.ns_defaults.clone())
            .unwrap_or_default()
    }

    /// Port of `DTDTypingNonValidator#validateElementStart`.
    pub fn validate_element_start(&mut self, local: &Name, prefix: Option<&Name>) {
        let elem = self.lookup(prefix, local);
        let ix = self.elem_count as usize;
        self.elem_count += 1;
        if ix >= self.elems.len() {
            let len = self.elems.len();
            self.elems.resize(len + (len >> 1), None);
        }
        self.elems[ix].clone_from(&elem);
        self.curr_elem.clone_from(&elem);
        self.attr_count = 0;
        match elem.filter(|e| e.attrs.is_some()) {
            None => {
                self.curr_attr_defs = None;
                self.has_attr_defaults = false;
                self.curr_default_attrs.clear();
                self.has_normalizable_attrs = false;
            }
            Some(e) => {
                // `mNormAttrs` stays true: `setAttrValueNormalization` is a no-op here.
                self.has_normalizable_attrs = true;
                self.has_attr_defaults = e.any_defaults;
                self.curr_default_attrs = vec![false; e.special_attrs.len()];
                self.curr_attr_defs = Some(e);
            }
        }
    }

    /// Port of `DTDTypingNonValidator#validateAttribute(..., char[], int, int)`: the
    /// normalised value, if it changes.
    pub fn validate_attribute(
        &mut self,
        local: &Name,
        prefix: Option<&Name>,
        value: &[u16],
    ) -> Option<Vec<u16>> {
        let attr = self.curr_attr_defs.as_ref().and_then(|e| {
            let key = NameKey::new(prefix.cloned(), Rc::clone(local));
            e.attrs.as_ref().and_then(|m| m.get(&key).cloned())
        });
        let index = self.attr_count;
        self.attr_count += 1;
        if index >= self.attr_specs.len() {
            let len = self.attr_specs.len();
            self.attr_specs.resize(len + (len >> 1), None);
        }
        self.attr_specs[index].clone_from(&attr);
        let attr = attr?;
        if self.has_attr_defaults && attr.special_index >= 0 {
            self.curr_default_attrs[attr.special_index as usize] = true;
        }
        if self.has_normalizable_attrs && attr.value_type != TYPE_CDATA {
            return normalize_spaces(value);
        }
        None
    }

    /// Port of `DTDTypingNonValidator#validateElementAndAttributes`.
    pub fn validate_element_and_attributes(
        &mut self,
        ctx: &mut impl ValidationContext,
    ) -> Res<i32> {
        let elem = self.curr_elem.clone();
        if self.has_attr_defaults
            && let Some(elem) = &elem
        {
            for (ix, attr) in elem.special_attrs.iter().enumerate() {
                if !self.curr_default_attrs.get(ix).copied().unwrap_or(false)
                    && attr.def.borrow().has_default_value()
                {
                    self.add_default_value(attr, ctx)?;
                }
            }
        }
        Ok(elem.map_or(CONTENT_ALLOW_ANY_TEXT, |e| e.allowed_content_if_space()))
    }

    /// Port of `DTDValidatorBase#doAddDefaultValue`.
    fn add_default_value(
        &mut self,
        attr: &Rc<DtdAttr>,
        ctx: &mut impl ValidationContext,
    ) -> Res<()> {
        let def = attr.default_value()?;
        let prefix = attr.name.prefix.as_ref();
        let mut uri = String::new();
        if let Some(p) = prefix.filter(|p| !p.is_empty()) {
            match ctx.namespace_uri(p).filter(|u| !u.is_empty()) {
                Some(u) => uri = u.to_string(),
                None => {
                    return Err(Exc::stream(
                        StreamClass::Validation,
                        format!(
                            "Unbound namespace prefix '{p}' for default attribute {}",
                            attr.name
                        ),
                        Some(ctx.validation_location()),
                    ));
                }
            }
        }
        let def_ix = ctx.add_default_attribute(&attr.name.local, &uri, prefix, def);
        if def_ix >= 0 {
            let def_ix = def_ix as usize;
            while def_ix >= self.attr_specs.len() {
                let len = self.attr_specs.len();
                self.attr_specs.resize(len + (len >> 1), None);
            }
            while self.attr_count < def_ix {
                self.attr_specs[self.attr_count] = None;
                self.attr_count += 1;
            }
            self.attr_specs[def_ix] = Some(Rc::clone(attr));
            self.attr_count = def_ix + 1;
        }
        Ok(())
    }

    /// Port of `DTDTypingNonValidator#validateElementEnd`.
    pub fn validate_element_end(&mut self) -> Res<i32> {
        self.elem_count -= 1;
        let ix = self.elem_count;
        if ix < 0 || ix as usize >= self.elems.len() {
            return Err(Exc::index_out_of_bounds(i64::from(ix), self.elems.len()));
        }
        self.elems[ix as usize] = None;
        if ix < 1 {
            return Ok(CONTENT_ALLOW_ANY_TEXT);
        }
        Ok(self.elems[ix as usize - 1]
            .as_ref()
            .map_or(CONTENT_ALLOW_ANY_TEXT, |e| e.allowed_content_if_space()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn norm(s: &str) -> Option<String> {
        let units: Vec<u16> = s.encode_utf16().collect();
        normalize_spaces(&units).map(|v| String::from_utf16_lossy(&v))
    }

    #[test]
    fn normalizes_spaces_only() {
        assert_eq!(norm("a b"), None);
        assert_eq!(norm("  a  b "), Some("a b".into()));
        assert_eq!(norm("a\t\tb"), None);
        assert_eq!(norm("   "), Some(String::new()));
        assert_eq!(norm("a  b"), Some("a b".into()));
    }

    #[test]
    fn hash_map_order() {
        // Java: new HashMap<>() with keys "b", "a", "" iterates "", "a", "b".
        let order = java_hash_map_order(vec!["b", "a", ""], |k| java_string_hash(k));
        assert_eq!(order, vec!["", "a", "b"]);
    }
}
