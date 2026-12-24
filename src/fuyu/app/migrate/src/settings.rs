use std::collections::BTreeMap;
use std::io;
use std::path::Path;

use serde_json::{Map, Value, json};

use crate::files;
use crate::keys::kept_in_settings;

pub const FILE: &str = "settings.json";
const DAMAGED: &str = "settings.json.damaged";
const MOST: usize = 4 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq)]
pub enum State {
    Missing,
    Damaged(Vec<u8>),
    Loaded(Document),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Document {
    fields: Map<String, Value>,
}

impl Document {
    pub fn parse(bytes: &[u8]) -> Option<Document> {
        if bytes.len() > MOST {
            return None;
        }
        let text = std::str::from_utf8(bytes).ok()?;
        let fields: Map<String, Value> = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
        let good = fields.get("app").and_then(Value::as_str) == Some("fuyu")
            && fields.get("version").and_then(Value::as_u64) == Some(1)
            && fields
                .get("keys")?
                .as_object()?
                .iter()
                .all(|(key, value)| key.starts_with("fuyu-") && value.is_string());
        good.then_some(Document { fields })
    }

    pub fn keys(&self) -> BTreeMap<String, String> {
        self.fields
            .get("keys")
            .and_then(Value::as_object)
            .into_iter()
            .flatten()
            .filter_map(|(key, value)| Some((key.clone(), value.as_str()?.to_owned())))
            .collect()
    }

    pub fn set(&mut self, key: &str, value: &str) {
        if let Some(keys) = self.fields.get_mut("keys").and_then(Value::as_object_mut) {
            keys.insert(key.to_owned(), Value::String(value.to_owned()));
        }
    }

    pub fn empty(exported_at: &str) -> Document {
        let value = json!({ "app": "fuyu", "version": 1, "exportedAt": exported_at, "keys": {} });
        Document { fields: value.as_object().cloned().unwrap_or_default() }
    }

    pub fn to_bytes(&self) -> io::Result<Vec<u8>> {
        let bytes = serde_json::to_vec_pretty(&self.fields)?;
        if bytes.len() > MOST {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "settings are too big"));
        }
        Ok(bytes)
    }
}

pub fn read(home: &Path) -> io::Result<State> {
    Ok(match files::read(&home.join(FILE))? {
        None => State::Missing,
        Some(bytes) => Document::parse(&bytes).map_or_else(|| State::Damaged(bytes), State::Loaded),
    })
}

pub fn adopt(home: &Path, page: &BTreeMap<String, String>, exported_at: &str) -> io::Result<Vec<String>> {
    let (mut document, fresh) = match read(home)? {
        State::Loaded(document) => (document, false),
        State::Missing => (Document::empty(exported_at), true),
        State::Damaged(bytes) => {
            files::write(&home.join(DAMAGED), &bytes)?;
            (Document::empty(exported_at), true)
        }
    };
    let held = document.keys();
    let mut added = Vec::new();
    for (key, value) in page {
        if kept_in_settings(key) && !held.contains_key(key) {
            document.set(key, value);
            added.push(key.clone());
        }
    }
    if !added.is_empty() || (fresh && !page.is_empty()) {
        files::write(&home.join(FILE), &document.to_bytes()?)?;
    }
    Ok(added)
}
