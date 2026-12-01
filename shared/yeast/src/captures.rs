use std::collections::{BTreeMap, BTreeSet};

use crate::TreeId;

/// If `values` contains exactly one element, return it. Otherwise, return `None`.
pub(crate) fn single_id<T: Copy>(values: &[T]) -> Option<T> {
    match values {
        [value] => Some(*value),
        _ => None,
    }
}

#[derive(Debug, Clone)]
pub struct Captures<Id: TreeId = crate::Id> {
    captures: BTreeMap<&'static str, Vec<Id>>,
}

impl<Id: TreeId> Default for Captures<Id> {
    fn default() -> Self {
        Self::new()
    }
}

impl<Id: TreeId> Captures<Id> {
    pub fn new() -> Self {
        Captures {
            captures: BTreeMap::new(),
        }
    }

    pub fn get_var(&self, key: &str) -> Result<Id, String> {
        let ids = self
            .captures
            .get(key)
            .ok_or_else(|| format!("No variable named {key}"))?;
        single_id(ids).ok_or_else(|| {
            format!(
                "Variable {key} has {} matches, use * to allow repetition",
                ids.len()
            )
        })
    }

    /// Get all values of a capture variable (for repeated captures).
    pub fn get_all(&self, key: &str) -> Vec<Id> {
        self.captures.get(key).cloned().unwrap_or_default()
    }

    /// Get an optional capture variable. Returns `None` if unmatched,
    /// `Some(id)` if matched exactly once.
    pub fn get_opt(&self, key: &str) -> Option<Id> {
        self.captures.get(key).and_then(|ids| single_id(ids))
    }

    pub fn insert(&mut self, key: &'static str, id: Id) {
        self.captures.entry(key).or_default().push(id);
    }

    pub fn merge(&mut self, other: &Captures<Id>) {
        for (key, ids) in &other.captures {
            self.captures.entry(key).or_default().extend(ids);
        }
    }

    pub fn un_star<'a>(
        &'a self,
        children: &'a BTreeSet<&'static str>,
    ) -> Result<impl Iterator<Item = Captures<Id>> + 'a, String> {
        let mut id_iter = children.iter();

        if let Some(fst) = id_iter.next() {
            let repeats = self
                .captures
                .get(fst)
                .ok_or_else(|| format!("No variable named {fst}"))?
                .len();
            // TODO: better error on missing capture
            if id_iter.any(|id| self.captures.get(id).map_or(0, Vec::len) != repeats) {
                return Err("Repeated captures must have the same number of matches".to_string());
            }
            Ok((0..repeats).map(move |iter| {
                let mut new_vars = Captures::new();
                for id in children {
                    let child_capture = self.captures.get(id).unwrap()[iter];
                    new_vars.captures.insert(id, vec![child_capture]);
                }
                new_vars
            }))
        } else {
            Err("Repeated captures must have at least one capture".to_string())
        }
    }
}
