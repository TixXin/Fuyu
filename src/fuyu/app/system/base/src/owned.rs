use std::{
    collections::HashMap,
    sync::{Mutex, MutexGuard, PoisonError},
};

pub struct Owned<T> {
    all: Mutex<HashMap<String, HashMap<String, T>>>,
}

impl<T> Default for Owned<T> {
    fn default() -> Self {
        Self {
            all: Mutex::new(HashMap::new()),
        }
    }
}

impl<T> Owned<T> {
    pub fn insert(&self, owner: &str, key: &str, value: T) -> Option<T> {
        self.lock()
            .entry(owner.to_owned())
            .or_default()
            .insert(key.to_owned(), value)
    }

    pub fn remove(&self, owner: &str, key: &str) -> Option<T> {
        let mut all = self.lock();
        let held = all.get_mut(owner)?;
        let removed = held.remove(key);
        if held.is_empty() {
            all.remove(owner);
        }
        removed
    }

    pub fn release(&self, owner: &str) -> Vec<T> {
        let held = self.lock().remove(owner);
        held.map(|held| held.into_values().collect())
            .unwrap_or_default()
    }

    pub fn count(&self, owner: &str) -> usize {
        self.lock().get(owner).map_or(0, HashMap::len)
    }

    pub fn is_empty(&self) -> bool {
        self.lock().is_empty()
    }

    pub fn with<R>(&self, owner: &str, key: &str, use_it: impl FnOnce(&mut T) -> R) -> Option<R> {
        self.lock().get_mut(owner)?.get_mut(key).map(use_it)
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<String, HashMap<String, T>>> {
        self.all.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn releasing_an_owner_drops_only_what_it_holds() {
        let owned = Owned::default();
        owned.insert("a", "1", 1);
        owned.insert("a", "2", 2);
        owned.insert("b", "1", 3);
        let mut released = owned.release("a");
        released.sort_unstable();
        assert_eq!(released, [1, 2]);
        assert_eq!(owned.count("a"), 0);
        assert_eq!(owned.remove("b", "1"), Some(3));
        assert!(owned.is_empty());
        assert_eq!(owned.remove("b", "1"), None);
    }
}
