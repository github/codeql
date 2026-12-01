//! A fixed-capacity map with least-recently-used eviction, matching the observable behaviour of
//! `com.semmle.util.data.LRUCache` (an access-ordered `java.util.LinkedHashMap` that drops its
//! eldest entry once it grows past the capacity).
//!
//! `TrapWriter` keys its global labels with this cache, and evictions are visible in the TRAP
//! output (an evicted key gets a fresh label when it is used again), so the order of `get` and
//! `insert` calls must mirror the Java code exactly.

use std::borrow::Borrow;
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hash, Hasher};

const NIL: u32 = u32::MAX;

struct Node<K, V> {
    key: K,
    value: V,
    prev: u32,
    next: u32,
}

pub(crate) struct LruMap<K, V> {
    capacity: usize,
    index: HashMap<K, u32, BuildHasherDefault<FxHasher>>,
    nodes: Vec<Node<K, V>>,
    /// Least recently used entry.
    head: u32,
    /// Most recently used entry.
    tail: u32,
}

impl<K: Hash + Eq + Clone, V: Copy> LruMap<K, V> {
    pub(crate) fn new(capacity: usize) -> Self {
        LruMap {
            capacity,
            index: HashMap::default(),
            nodes: Vec::new(),
            head: NIL,
            tail: NIL,
        }
    }

    /// Looks up `key` and marks it as most recently used (`LinkedHashMap#get` in access order).
    pub(crate) fn get<Q>(&mut self, key: &Q) -> Option<V>
    where
        K: Borrow<Q>,
        Q: Hash + Eq + ?Sized,
    {
        let i = *self.index.get(key)?;
        self.unlink(i);
        self.push_back(i);
        Some(self.nodes[i as usize].value)
    }

    /// Inserts a key that is not yet present as most recently used, then evicts the least recently
    /// used entry if the map has outgrown its capacity (`LinkedHashMap#put` +
    /// `LRUCache#removeEldestEntry`).
    pub(crate) fn insert_new(&mut self, key: K, value: V) {
        debug_assert!(!self.index.contains_key(&key));
        let i = if self.index.len() >= self.capacity && self.head != NIL {
            // Reuse the eldest slot. Java inserts first and then evicts the eldest entry, which
            // is never the new one because the capacity is at least one.
            let eldest = self.head;
            self.unlink(eldest);
            let node = &mut self.nodes[eldest as usize];
            self.index.remove(&node.key);
            node.key = key.clone();
            node.value = value;
            eldest
        } else {
            self.nodes.push(Node {
                key: key.clone(),
                value,
                prev: NIL,
                next: NIL,
            });
            (self.nodes.len() - 1) as u32
        };
        self.index.insert(key, i);
        self.push_back(i);
    }

    fn unlink(&mut self, i: u32) {
        let Node { prev, next, .. } = self.nodes[i as usize];
        if prev == NIL {
            self.head = next;
        } else {
            self.nodes[prev as usize].next = next;
        }
        if next == NIL {
            self.tail = prev;
        } else {
            self.nodes[next as usize].prev = prev;
        }
    }

    fn push_back(&mut self, i: u32) {
        let node = &mut self.nodes[i as usize];
        node.prev = self.tail;
        node.next = NIL;
        if self.tail == NIL {
            self.head = i;
        } else {
            self.nodes[self.tail as usize].next = i;
        }
        self.tail = i;
    }
}

/// The multiply-rotate hash used by rustc (`FxHasher`); fast for the short string and integer
/// keys used here, and hash flooding is not a concern for a per-file cache.
#[derive(Default, Clone, Copy)]
pub(crate) struct FxHasher {
    hash: u64,
}

const SEED: u64 = 0x51_7c_c1_b7_27_22_0a_95;

impl FxHasher {
    #[inline]
    fn add(&mut self, word: u64) {
        self.hash = (self.hash.rotate_left(5) ^ word).wrapping_mul(SEED);
    }
}

impl Hasher for FxHasher {
    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        let (chunks, rest) = bytes.as_chunks::<8>();
        for chunk in chunks {
            self.add(u64::from_le_bytes(*chunk));
        }
        if !rest.is_empty() {
            let mut word = [0; 8];
            word[..rest.len()].copy_from_slice(rest);
            self.add(u64::from_le_bytes(word));
        }
    }

    #[inline]
    fn write_u8(&mut self, i: u8) {
        self.add(u64::from(i));
    }

    #[inline]
    fn write_u32(&mut self, i: u32) {
        self.add(u64::from(i));
    }

    #[inline]
    fn write_u64(&mut self, i: u64) {
        self.add(i);
    }

    #[inline]
    fn write_usize(&mut self, i: usize) {
        self.add(i as u64);
    }

    #[inline]
    fn finish(&self) -> u64 {
        self.hash
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evicts_least_recently_used() {
        let mut m = LruMap::new(2);
        m.insert_new("a", 1);
        m.insert_new("b", 2);
        assert_eq!(m.get("a"), Some(1)); // `b` is now the eldest
        m.insert_new("c", 3);
        assert_eq!(m.get("b"), None);
        assert_eq!(m.get("a"), Some(1));
        assert_eq!(m.get("c"), Some(3));
        m.insert_new("b", 4); // evicts `a`
        assert_eq!(m.get("a"), None);
        assert_eq!(m.get("b"), Some(4));
        assert_eq!(m.get("c"), Some(3));
    }
}
