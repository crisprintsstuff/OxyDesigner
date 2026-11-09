//! Stable-ID storage.
//!
//! IDs are never reused, and an entity can be restored under its original
//! ID. Undo/redo relies on both. Iteration follows ID order, which keeps
//! saved files and test output deterministic.

use std::collections::BTreeMap;
use std::marker::PhantomData;

use serde::{Deserialize, Serialize};

/// Implemented by the typed ID newtypes declared with [`define_id!`].
pub trait Key: Copy + Ord + std::fmt::Debug {
    fn from_raw(raw: u64) -> Self;
    fn raw(self) -> u64;
}

/// Declare a typed `u64` ID.
macro_rules! define_id {
    ($(#[$m:meta])* $name:ident) => {
        $(#[$m])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize)]
        #[serde(transparent)]
        pub struct $name(pub u64);

        impl $crate::arena::Key for $name {
            fn from_raw(raw: u64) -> Self { Self(raw) }
            fn raw(self) -> u64 { self.0 }
        }

        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                write!(f, "{}#{}", stringify!($name), self.0)
            }
        }
    };
}
pub(crate) use define_id;

/// A map from stable IDs to values.
///
/// Equality compares contents only: the next-ID counter is deliberately not
/// rewound by undo (IDs are never reused), so two arenas holding the same
/// entities are equal even if their counters differ.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(bound(serialize = "V: Serialize", deserialize = "V: Deserialize<'de>"))]
pub struct Arena<K, V> {
    next: u64,
    items: BTreeMap<u64, V>,
    #[serde(skip)]
    _key: PhantomData<K>,
}

impl<K, V: PartialEq> PartialEq for Arena<K, V> {
    fn eq(&self, other: &Self) -> bool {
        self.items == other.items
    }
}

impl<K: Key, V> Default for Arena<K, V> {
    fn default() -> Self {
        Self {
            next: 1,
            items: BTreeMap::new(),
            _key: PhantomData,
        }
    }
}

impl<K: Key, V> Arena<K, V> {
    pub fn insert(&mut self, value: V) -> K {
        let id = self.next;
        self.next += 1;
        self.items.insert(id, value);
        K::from_raw(id)
    }

    /// Put a value back under a specific ID (undo/redo, loading).
    pub fn restore(&mut self, key: K, value: V) {
        self.next = self.next.max(key.raw() + 1);
        self.items.insert(key.raw(), value);
    }

    pub fn remove(&mut self, key: K) -> Option<V> {
        self.items.remove(&key.raw())
    }

    pub fn get(&self, key: K) -> Option<&V> {
        self.items.get(&key.raw())
    }

    pub fn get_mut(&mut self, key: K) -> Option<&mut V> {
        self.items.get_mut(&key.raw())
    }

    pub fn contains(&self, key: K) -> bool {
        self.items.contains_key(&key.raw())
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = (K, &V)> + '_ {
        self.items.iter().map(|(&k, v)| (K::from_raw(k), v))
    }

    pub fn keys(&self) -> impl Iterator<Item = K> + '_ {
        self.items.keys().map(|&k| K::from_raw(k))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    define_id!(TestId);

    #[test]
    fn ids_are_not_reused_and_restore_works() {
        let mut a: Arena<TestId, &str> = Arena::default();
        let x = a.insert("x");
        let y = a.insert("y");
        assert_eq!(a.remove(y), Some("y"));
        let z = a.insert("z");
        assert_ne!(z, y);
        a.restore(y, "y");
        assert_eq!(a.get(y), Some(&"y"));
        assert_eq!(a.keys().collect::<Vec<_>>(), vec![x, y, z]);
    }

    #[test]
    fn serde_roundtrip_keeps_next_id() {
        let mut a: Arena<TestId, i32> = Arena::default();
        a.insert(1);
        let k = a.insert(2);
        a.remove(k);
        let json = serde_json::to_string(&a).unwrap();
        let mut b: Arena<TestId, i32> = serde_json::from_str(&json).unwrap();
        assert_eq!(a, b);
        assert_eq!(a.next, b.next);
        assert_ne!(b.insert(3), k);
    }
}
