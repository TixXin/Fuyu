use std::{fs, path::{Path, PathBuf}};

use serde::{Deserialize, Serialize};

use super::plan::{Desired, ValueRef};

pub(crate) const FILE_NAME: &str = "shell-integration.json";
const VERSION: u32 = 1;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Ledger {
    #[serde(default)]
    pub version: u32,
    #[serde(default)]
    pub trees: Vec<String>,
    #[serde(default)]
    pub values: Vec<ValueRef>,
    #[serde(default)]
    pub extensions: Vec<String>,
}

impl Ledger {
    pub(crate) fn of(desired: &Desired) -> Self {
        Self { version: VERSION, trees: desired.trees.clone(), values: desired.values.clone(), extensions: desired.extensions.clone() }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.trees.is_empty() && self.values.is_empty()
    }

    pub(crate) fn union(&self, other: &Self) -> Self {
        let mut merged = self.clone();
        merged.version = VERSION;
        for tree in &other.trees {
            if !merged.trees.contains(tree) {
                merged.trees.push(tree.clone());
            }
        }
        for value in &other.values {
            if !merged.values.contains(value) {
                merged.values.push(value.clone());
            }
        }
        merged.extensions = other.extensions.clone();
        merged
    }
}

pub(crate) fn path_in(home: &Path) -> PathBuf {
    home.join(FILE_NAME)
}

pub(crate) fn load(path: &Path) -> Ledger {
    fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str::<Ledger>(text.trim_start_matches('\u{feff}')).ok())
        .unwrap_or_default()
}

pub(crate) fn save(path: &Path, ledger: &Ledger) -> Result<(), String> {
    if ledger.is_empty() {
        return match fs::remove_file(path) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error.to_string()),
            _ => Ok(()),
        };
    }
    let bytes = serde_json::to_vec_pretty(ledger).map_err(|error| error.to_string())?;
    crate::fs_write::replace_file(path, &bytes).map_err(|error| error.to_string())
}
