use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
};

use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Map, Value};

use crate::{
    lock,
    mend::{Mended, mend, write_over},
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

    pub fn read<T>(&self, part: &str) -> (T, Option<String>)
    where
        T: Default + Serialize + DeserializeOwned,
    {
        let kept = lock(&self.0.parts).0.get(part).cloned();
        let Some(kept) = kept else {
            return (T::default(), None);
        };
        let Mended { value, odd } = mend(&kept);
        let trouble = (!odd.is_empty()).then(|| format!("{part}: {}", odd.join(", ")));
        (value, trouble)
    }

    pub fn set<T: Serialize>(&self, part: &str, value: &T) -> Result<(), String> {
        let value = serde_json::to_value(value).map_err(|error| error.to_string())?;
        self.put(part, |_| (value, false)).map(drop)
    }

    pub fn replace<T>(&self, part: &str, value: &T) -> Result<Option<PathBuf>, String>
    where
        T: Default + Serialize + DeserializeOwned,
    {
        let value = serde_json::to_value(value).map_err(|error| error.to_string())?;
        self.put(part, |was| match was {
            Some(was) => write_over::<T>(was, &value),
            None => (value, false),
        })
    }

    fn put(
        &self,
        part: &str,
        made: impl FnOnce(Option<&Value>) -> (Value, bool),
    ) -> Result<Option<PathBuf>, String> {
        self.change(|next| {
            let (value, aside) = made(next.get(part));
            next.insert(part.to_owned(), value);
            Ok(((), aside))
        }).map(|(_, aside)| aside)
    }

    pub fn edit<T>(&self, edit: impl FnOnce(&mut Map<String, Value>) -> Result<T, String>) -> Result<T, String> {
        self.change(|next| edit(next).map(|result| (result, false))).map(|(result, _)| result)
    }

    fn change<T>(
        &self,
        edit: impl FnOnce(&mut Map<String, Value>) -> Result<(T, bool), String>,
    ) -> Result<(T, Option<PathBuf>), String> {
        let mut parts = lock(&self.0.parts);
        let mut next = parts.0.clone();
        let (result, is_lost) = edit(&mut next)?;
        if parts.0 == next {
            return Ok((result, None));
        }
        let aside = if is_lost {
            let before = serde_json::to_vec_pretty(&parts.0).map_err(|error| error.to_string())?;
            Some(self.0.paper.set_aside(&before).map_err(|error| error.to_string())?)
        } else {
            None
        };
        let changed: Vec<_> = next.keys().filter(|key| next.get(*key) != parts.0.get(*key))
            .chain(parts.0.keys().filter(|key| !next.contains_key(*key)))
            .cloned().collect();
        let bytes = serde_json::to_vec_pretty(&next).map_err(|error| error.to_string())?;
        self.0.paper.save(&bytes).map_err(|error| error.to_string())?;
        parts.0 = next;
        drop(parts);
        let hears = lock(&self.0.hears).clone();
        for part in changed {
            hears.iter().for_each(|hears| hears(&part));
        }
        Ok((result, aside))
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

    #[derive(Clone, Debug, Default, PartialEq, Serialize, serde::Deserialize)]
    #[serde(default)]
    struct Look {
        size: u32,
        name: String,
        sizes: std::collections::BTreeMap<String, u32>,
    }

    fn opened(home: &std::path::Path, text: &str) -> Preferences {
        let path = home.join("settings.json");
        std::fs::write(&path, text).unwrap();
        Preferences::open(path).0
    }

    #[test]
    fn a_list_loses_only_what_was_taken_out_and_keeps_what_is_not_understood() {
        let home = tempfile::tempdir().unwrap();
        let kept = opened(
            home.path(),
            r#"{"look":{"name":"a","sizes":{"x":1,"y":2,"z":"wide"}}}"#,
        );
        let (mut look, trouble) = kept.read::<Look>("look");
        assert_eq!(trouble.as_deref(), Some("look: sizes.z"));
        look.sizes.remove("x");
        assert_eq!(kept.replace("look", &look), Ok(None));
        let now = kept.get::<Value>("look").unwrap().unwrap();
        assert_eq!(now["sizes"], serde_json::json!({ "y": 2, "z": "wide" }));
        assert_eq!(kept.read::<Look>("look").0, look);
    }

    #[test]
    fn a_part_that_is_something_else_is_set_aside_and_only_three_files_stay() {
        let home = tempfile::tempdir().unwrap();
        let kept = opened(home.path(), r#"{"other":1}"#);
        let look = Look {
            size: 3,
            ..Look::default()
        };
        let mut all = Vec::new();
        for at in 0..5 {
            kept.set("look", &format!("later {at}")).unwrap();
            all.push(kept.replace("look", &look).unwrap().unwrap());
            assert_eq!(kept.read::<Look>("look"), (look.clone(), None));
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        let left: Vec<bool> = all.iter().map(|path| path.exists()).collect();
        assert_eq!(left, [false, false, true, true, true]);
        let last: Value = serde_json::from_slice(&std::fs::read(&all[4]).unwrap()).unwrap();
        assert_eq!(last["look"], "later 4");
    }

    #[test]
    fn a_damaged_file_costs_nothing_and_an_unreadable_one_is_left_alone() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("settings.json");
        let (settings, _) = Preferences::open(path.clone());
        settings.set("look", &1).unwrap();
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
