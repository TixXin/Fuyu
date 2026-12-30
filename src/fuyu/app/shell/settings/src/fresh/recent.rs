use std::cell::RefCell;

const MOST: usize = 12;

pub(super) struct Recent<K, V>(RefCell<Vec<(K, V)>>);

impl<K, V> Default for Recent<K, V> {
    fn default() -> Self {
        Self(RefCell::default())
    }
}

impl<K: PartialEq, V: Clone> Recent<K, V> {
    pub(super) fn get(&self, key: K, make: impl FnOnce(&K) -> V) -> V {
        let mut kept = self.0.borrow_mut();
        if let Some((_, made)) = kept.iter().find(|(one, _)| *one == key) {
            return made.clone();
        }
        let made = make(&key);
        if kept.len() >= MOST {
            kept.remove(0);
        }
        kept.push((key, made.clone()));
        made
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    #[test]
    fn the_same_key_is_made_once_and_old_ones_make_room() {
        let made = Cell::new(0);
        let recent = Recent::default();
        let ask = |key: usize| recent.get(key, |key| {
            made.set(made.get() + 1);
            key * 2
        });
        assert_eq!((ask(1), ask(1), made.get()), (2, 2, 1));
        for key in 2..=MOST + 1 {
            ask(key);
        }
        assert_eq!(made.get(), MOST + 1);
        ask(MOST + 1);
        assert_eq!(made.get(), MOST + 1);
        ask(1);
        assert_eq!(made.get(), MOST + 2);
    }
}
