use std::fmt;

use serde::{
    Deserialize, Deserializer,
    de::{MapAccess, Visitor},
};
use serde_json::value::RawValue;

#[derive(Default)]
pub struct Object(pub Vec<(String, Box<RawValue>)>);

impl Object {
    pub fn parse(text: &str) -> Result<Self, String> {
        serde_json::from_str(text).map_err(|error| error.to_string())
    }

    pub fn get(&self, key: &str) -> Option<&RawValue> {
        self.0.iter().find(|(name, _)| name == key).map(|(_, value)| &**value)
    }

    pub fn set(&mut self, key: &str, value: Box<RawValue>) {
        match self.0.iter_mut().find(|(name, _)| name == key) {
            Some(entry) => entry.1 = value,
            None => self.0.push((key.to_owned(), value)),
        }
    }

    pub fn remove(&mut self, key: &str) {
        self.0.retain(|(name, _)| name != key);
    }

    pub fn write(&self, depth: usize) -> String {
        let lines = self.0.iter().map(|(key, value)| {
            let key = serde_json::to_string(key).unwrap_or_default();
            format!("{key}: {}", value.get())
        });
        wrap('{', '}', lines, depth)
    }
}

impl<'de> Deserialize<'de> for Object {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Entries;

        impl<'de> Visitor<'de> for Entries {
            type Value = Object;

            fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
                formatter.write_str("an object")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Object, A::Error> {
                let mut object = Object::default();
                while let Some((key, value)) = map.next_entry::<String, Box<RawValue>>()? {
                    object.set(&key, value);
                }
                Ok(object)
            }
        }

        deserializer.deserialize_map(Entries)
    }
}

pub fn list(raw: &RawValue) -> Result<Vec<Box<RawValue>>, String> {
    serde_json::from_str(raw.get()).map_err(|error| error.to_string())
}

pub fn write_list(items: &[Box<RawValue>], depth: usize) -> String {
    wrap('[', ']', items.iter().map(|item| item.get().to_owned()), depth)
}

pub fn raw(text: String) -> Result<Box<RawValue>, String> {
    RawValue::from_string(text).map_err(|error| error.to_string())
}

pub fn fresh(value: &serde_json::Value, depth: usize) -> Result<Box<RawValue>, String> {
    let text = serde_json::to_string_pretty(value).map_err(|error| error.to_string())?;
    raw(text.replace('\n', &format!("\n{}", "  ".repeat(depth))))
}

fn wrap(open: char, close: char, lines: impl Iterator<Item = String>, depth: usize) -> String {
    let inner = "  ".repeat(depth + 1);
    let body = lines.map(|line| format!("{inner}{line}")).collect::<Vec<_>>().join(",\n");
    if body.is_empty() {
        format!("{open}{close}")
    } else {
        format!("{open}\n{body}\n{}{close}", "  ".repeat(depth))
    }
}
