pub(crate) mod glyph_names;
pub(crate) mod mac_expert;
pub(crate) mod mac_os_roman;
pub(crate) mod mac_roman;
pub(crate) mod metrics;
pub(crate) mod standard;
pub(crate) mod symbol;
pub(crate) mod tex_glyph_names;
pub(crate) mod win_ansi;
pub(crate) mod zapf_dings;

use core::borrow::Borrow;

/// A static lookup table: entries sorted by key, found by binary search.
///
/// The constructors check the order at compile time, so a table with a
/// misplaced or duplicate key does not build.
pub(crate) struct SortedMap<K: 'static, V: 'static>(&'static [(K, V)]);

impl<K: Ord, V> SortedMap<K, V> {
    /// The value stored for `key`.
    pub(crate) fn get<Q: Ord + ?Sized>(&self, key: &Q) -> Option<&V>
    where
        K: Borrow<Q>,
    {
        let index = self.0.binary_search_by(|(k, _)| k.borrow().cmp(key)).ok()?;
        self.0.get(index).map(|(_, value)| value)
    }
}

impl<V> SortedMap<u8, V> {
    /// A table keyed by character code.
    pub(crate) const fn by_code(entries: &'static [(u8, V)]) -> Self {
        let mut i = 1;
        while i < entries.len() {
            assert!(entries[i - 1].0 < entries[i].0, "codes must ascend");
            i += 1;
        }
        Self(entries)
    }
}

impl<V> SortedMap<char, V> {
    /// A table keyed by Unicode scalar value.
    pub(crate) const fn by_char(entries: &'static [(char, V)]) -> Self {
        let mut i = 1;
        while i < entries.len() {
            assert!(
                (entries[i - 1].0 as u32) < entries[i].0 as u32,
                "characters must ascend"
            );
            i += 1;
        }
        Self(entries)
    }
}

impl<V> SortedMap<&'static str, V> {
    /// A table keyed by glyph name, in byte order.
    pub(crate) const fn by_name(entries: &'static [(&'static str, V)]) -> Self {
        let mut i = 1;
        while i < entries.len() {
            assert!(
                precedes(entries[i - 1].0.as_bytes(), entries[i].0.as_bytes()),
                "names must ascend"
            );
            i += 1;
        }
        Self(entries)
    }
}

/// Whether `a` sorts strictly before `b` (byte order, as `str` compares).
const fn precedes(a: &[u8], b: &[u8]) -> bool {
    let mut i = 0;
    while i < a.len() && i < b.len() {
        if a[i] != b[i] {
            return a[i] < b[i];
        }
        i += 1;
    }
    a.len() < b.len()
}

#[cfg(test)]
mod tests {
    use super::SortedMap;

    static NAMES: SortedMap<&'static str, u8> =
        SortedMap::by_name(&[("A", 1), ("AE", 2), ("a", 3)]);

    #[test]
    fn finds_present_keys_only() {
        assert_eq!(NAMES.get("AE"), Some(&2));
        assert_eq!(NAMES.get("a"), Some(&3));
        assert_eq!(NAMES.get("B"), None);
        assert_eq!(NAMES.get(""), None);
    }
}
