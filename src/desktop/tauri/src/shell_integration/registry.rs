use std::path::Path;

use super::{
    ledger::{self, Ledger},
    plan::{self, Desired, SyncRequest, ValueRef, MENU_KEY, PROG_ID, PROG_ID_KEY},
};

pub(crate) trait Registry {
    fn set_string(&mut self, key: &str, name: &str, data: &str) -> Result<(), String>;
    fn delete_value(&mut self, key: &str, name: &str) -> Result<(), String>;
    fn delete_tree(&mut self, key: &str) -> Result<(), String>;
    fn extension_keys(&mut self) -> Vec<String>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Report {
    pub extensions: Vec<String>,
    pub leftovers: usize,
}

fn remove(registry: &mut dyn Registry, trees: &[String], values: &[ValueRef]) -> Ledger {
    let mut left = Ledger::default();
    for tree in trees {
        if registry.delete_tree(tree).is_err() {
            left.trees.push(tree.clone());
        }
    }
    for value in values {
        if registry.delete_value(&value.key, &value.name).is_err() {
            left.values.push(value.clone());
        }
    }
    left
}

fn stale(old: &Ledger, desired: &Desired) -> (Vec<String>, Vec<ValueRef>) {
    (
        old.trees.iter().filter(|tree| !desired.trees.contains(tree)).cloned().collect(),
        old.values.iter().filter(|value| !desired.values.contains(value)).cloned().collect(),
    )
}

pub(crate) fn reconcile(registry: &mut dyn Registry, ledger_path: &Path, exe: &str, request: &SyncRequest) -> Result<Report, String> {
    let desired = plan::desired(exe, request)?;
    let old = ledger::load(ledger_path);
    let wanted = Ledger::of(&desired);
    ledger::save(ledger_path, &old.union(&wanted))?;
    let (stale_trees, stale_values) = stale(&old, &desired);
    let left = remove(registry, &stale_trees, &stale_values);
    for item in &desired.writes {
        registry.set_string(&item.key, &item.name, &item.data)?;
    }
    let leftovers = left.trees.len() + left.values.len();
    let mut saved = wanted.union(&left);
    saved.extensions = wanted.extensions.clone();
    ledger::save(ledger_path, &saved)?;
    Ok(Report { extensions: desired.extensions, leftovers })
}

pub(crate) fn remove_all(registry: &mut dyn Registry, ledger_path: &Path) -> usize {
    let old = ledger::load(ledger_path);
    let mut trees = old.trees;
    for fixed in [PROG_ID_KEY, MENU_KEY] {
        if !trees.iter().any(|tree| tree == fixed) {
            trees.push(fixed.to_string());
        }
    }
    let mut values = old.values;
    for key in registry.extension_keys() {
        let value = ValueRef { key: format!(r"{key}\OpenWithProgids"), name: PROG_ID.to_string() };
        if !values.contains(&value) {
            values.push(value);
        }
    }
    let left = remove(registry, &trees, &values);
    let count = left.trees.len() + left.values.len();
    let _ = ledger::save(ledger_path, &left);
    count
}

#[cfg(windows)]
pub(crate) struct Hkcu;

#[cfg(windows)]
impl Registry for Hkcu {
    fn set_string(&mut self, key: &str, name: &str, data: &str) -> Result<(), String> {
        crate::win32::shell_registry::set_string(key, name, data)
    }

    fn delete_value(&mut self, key: &str, name: &str) -> Result<(), String> {
        crate::win32::shell_registry::delete_value(key, name)
    }

    fn delete_tree(&mut self, key: &str) -> Result<(), String> {
        crate::win32::shell_registry::delete_tree(key)
    }

    fn extension_keys(&mut self) -> Vec<String> {
        crate::win32::shell_registry::extension_class_keys()
    }
}
