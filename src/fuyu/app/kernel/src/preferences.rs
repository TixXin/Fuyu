use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
};

use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Map, Value};

use crate::{
    lock,
    paper::{Paper, Written},
};

type Hears = Arc<dyn Fn(&str) + Send + Sync>;

#[derive(Default)]
struct Parts(Map<String, Value>);

impl Written for Parts {
    fn parse(bytes: &[u8]) -> Option<Self> {
        serde_json::from_slice(bytes).ok().map(Self)
    }
}

struct Inner {
    paper: Paper,
    parts: Mutex<Parts>,
    hears: Mutex<Vec<Hears>>,
}

#[derive(Clone)]
pub struct Preferences(Arc<Inner>);

impl Preferences {
    pub fn open(path: PathBuf) -> (Self, Option<String>) {
        let (paper, parts, loaded) = Paper::open::<Parts>(path);
        let inner = Inner {
            paper,
            parts: Mutex::new(parts),
            hears: Mutex::default(),
        };
        (Self(Arc::new(inner)), loaded.trouble("the settings file"))
    }

    pub fn get<T: DeserializeOwned>(&self, part: &str) -> Result<Option<T>, String> {
        let value = lock(&self.0.parts).0.get(part).cloned();
        value
            .map(serde_json::from_value)
            .transpose()
            .map_err(|error| format!("the settings of {part} cannot be understood: {error}"))
    }

    pub fn set<T: Serialize>(&self, part: &str, value: &T) -> Result<(), String> {
        let value = serde_json::to_value(value).map_err(|error| error.to_string())?;
        {
            let mut parts = lock(&self.0.parts);
            if parts.0.get(part) == Some(&value) {
                return Ok(());
            }
            let mut next = parts.0.clone();
            next.insert(part.to_owned(), value);
            let bytes = serde_json::to_vec_pretty(&next).map_err(|error| error.to_string())?;
            self.0
                .paper
                .save(&bytes)
                .map_err(|error| error.to_string())?;
            parts.0 = next;
        }
        let hears = lock(&self.0.hears).clone();
        hears.iter().for_each(|hears| hears(part));
        Ok(())
    }

    pub fn on_change(&self, hears: impl Fn(&str) + Send + Sync + 'static) {
        lock(&self.0.hears).push(Arc::new(hears));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts_are_kept_apart_and_unknown_ones_survive() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("settings.json");
        std::fs::write(&path, br#"{"later":{"x":1},"island":{"width":"wide"}}"#).unwrap();
        let (settings, trouble) = Preferences::open(path.clone());
        assert_eq!(trouble, None);
        assert!(settings.get::<Vec<u32>>("island").is_err());
        assert_eq!(settings.get::<u32>("look").unwrap(), None);
        let heard = Arc::new(Mutex::new(Vec::new()));
        let hears = Arc::clone(&heard);
        settings.on_change(move |part| lock(&hears).push(part.to_owned()));
        settings.set("look", &5).unwrap();
        settings.set("look", &5).unwrap();
        assert_eq!(*lock(&heard), ["look"]);
        let (again, _) = Preferences::open(path);
        assert_eq!(again.get::<u32>("look").unwrap(), Some(5));
        assert_eq!(again.get::<Value>("later").unwrap().unwrap()["x"], 1);
    }

    #[test]
    fn a_damaged_file_costs_nothing_and_an_unreadable_one_is_left_alone() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("settings.json");
        let (settings, _) = Preferences::open(path.clone());
        settings.set("look", &1).unwrap();
        drop(Preferences::open(path.clone()));
        std::fs::write(&path, b"{\"look\":").unwrap();
        let (again, trouble) = Preferences::open(path.clone());
        assert!(trouble.unwrap().contains("broken-"));
        assert_eq!(again.get::<u32>("look").unwrap(), Some(1));
        std::fs::remove_file(&path).unwrap();
        std::fs::create_dir(&path).unwrap();
        let (blocked, trouble) = Preferences::open(path);
        assert!(trouble.is_some() && blocked.set("look", &2).is_err());
        assert_eq!(blocked.get::<u32>("look").unwrap(), Some(1));
    }
}
