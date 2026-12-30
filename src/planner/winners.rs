//! A dependency commonly has only one eligible release series.
//! Keep its winner inline until a second distinct series actually qualifies.
use std::collections::{BTreeMap, btree_map::Entry};

pub(super) struct Winners<K, V> {
    one: Option<(K, V)>,
    many: BTreeMap<K, V>,
}

impl<K: Ord, V> Winners<K, V> {
    pub(super) fn new() -> Self {
        Self {
            one: None,
            many: BTreeMap::new(),
        }
    }

    pub(super) fn consider(&mut self, key: K, value: V, prefer: impl FnOnce(&V, &V) -> bool) {
        if self.many.is_empty() {
            match &mut self.one {
                None => {
                    self.one = Some((key, value));
                    return;
                }
                Some((original, current)) if *original == key => {
                    if prefer(&value, current) {
                        *current = value;
                    }
                    return;
                }
                Some(_) => {
                    // Drain before yielding anything so the final order always
                    // matches a sorted map, even if a later key sorts first.
                    self.many.extend(self.one.take());
                }
            }
        }
        match self.many.entry(key) {
            Entry::Vacant(slot) => {
                slot.insert(value);
            }
            Entry::Occupied(mut slot) => {
                if prefer(&value, slot.get()) {
                    slot.insert(value);
                }
            }
        }
    }

    pub(super) fn ordered(self) -> impl Iterator<Item = (K, V)> {
        self.one.into_iter().chain(self.many)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inline_series_and_sorted_spill_preserve_first_and_last_ties() {
        for last in [false, true] {
            for mut code in 0..6_usize.pow(5) {
                let mut actual = Winners::new();
                let mut expected = BTreeMap::new();
                for position in 0..5 {
                    let key = code % 3;
                    let value = (code % 6 / 3, position);
                    code /= 6;
                    let prefer = |a: &(usize, usize), b: &(usize, usize)| {
                        if last { a.0 >= b.0 } else { a.0 > b.0 }
                    };
                    if expected.get(&key).is_none_or(|old| prefer(&value, old)) {
                        expected.insert(key, value);
                    }
                    actual.consider(key, value, prefer);
                    assert_eq!(actual.many.is_empty(), expected.len() == 1);
                }
                assert!(actual.ordered().eq(expected));
            }
        }
        assert_eq!(Winners::<u8, u8>::new().ordered().next(), None);
    }
}
