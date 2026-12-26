use std::ops::Index;

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Shelf<T>(Vec<(String, T)>);

impl<T> Default for Shelf<T> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<T> Shelf<T> {
    fn at(&self, id: &str) -> Option<usize> {
        self.0.iter().position(|(known, _)| known == id)
    }

    pub fn get(&self, id: &str) -> Option<&T> {
        self.at(id).map(|at| &self.0[at].1)
    }

    pub fn get_mut(&mut self, id: &str) -> Option<&mut T> {
        self.at(id).map(|at| &mut self.0[at].1)
    }

    pub fn has(&self, id: &str) -> bool {
        self.at(id).is_some()
    }

    pub fn put(&mut self, id: &str, value: T) {
        match self.at(id) {
            Some(at) => self.0[at].1 = value,
            None => self.0.push((id.to_owned(), value)),
        }
    }

    pub fn take(&mut self, id: &str) -> Option<T> {
        self.at(id).map(|at| self.0.remove(at).1)
    }

    pub fn keep(&mut self, wanted: impl Fn(&str) -> bool) {
        self.0.retain(|(id, _)| wanted(id));
    }

    pub fn all(&self) -> &[(String, T)] {
        &self.0
    }

    pub fn into_all(self) -> Vec<(String, T)> {
        self.0
    }
}

impl<T> Index<&str> for Shelf<T> {
    type Output = T;

    fn index(&self, id: &str) -> &T {
        self.get(id).expect("nothing is kept under this id")
    }
}
