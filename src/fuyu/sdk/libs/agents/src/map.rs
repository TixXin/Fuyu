use fuyu_plugin::api::SmallMap;
use serde::de::{Deserialize, Deserializer};
use serde::ser::{Serialize, Serializer};

#[derive(Debug, Clone, PartialEq)]
pub struct Map<V>(Vec<(String, V)>);

impl<V> Default for Map<V> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<V> Map<V> {
    fn find(&self, key: &str) -> Option<usize> {
        self.0.iter().position(|(known, _)| known == key)
    }

    pub fn get(&self, key: &str) -> Option<&V> {
        self.find(key).map(|at| &self.0[at].1)
    }

    pub fn insert(&mut self, key: String, value: V) {
        match self.find(&key) {
            Some(at) => self.0[at].1 = value,
            None => self.0.push((key, value)),
        }
    }

    pub fn retain(&mut self, keep: impl Fn(&str, &V) -> bool) {
        self.0.retain(|(key, value)| keep(key, value));
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }
}

impl<V: Serialize> Serialize for Map<V> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_map(self.0.iter().map(|(key, value)| (key, value)))
    }
}

impl<'de, V: Deserialize<'de>> Deserialize<'de> for Map<V> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        SmallMap::deserialize(deserializer).map(|map| Self(map.into_entries()))
    }
}

pub fn add(list: &mut Vec<String>, item: &str) -> bool {
    let new = !list.iter().any(|known| known == item);
    if new {
        list.push(item.to_owned());
    }
    new
}

pub fn take(list: &mut Vec<String>, item: &str) -> bool {
    let at = list.iter().position(|known| known == item);
    if let Some(at) = at {
        list.swap_remove(at);
    }
    at.is_some()
}
