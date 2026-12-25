use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use crate::legacy::ADOPTABLE;

const NOT_YET: [&str; 7] = ["bark", "mcp", "network-proxy", "plan-usage", "qq-mail", "relay-balance", "sync"];
const OLD_PREFIX: &str = "\"com.tixxin.fuyu.";

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../..")
}

fn files(folder: &Path, ending: &str, found: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if path.is_dir() {
            if !["target", "tests", "node_modules"].contains(&name.as_str()) {
                files(&path, ending, found);
            }
        } else if name.ends_with(ending) && !name.contains("test") {
            found.push(path);
        }
    }
}

fn old_services() -> BTreeSet<String> {
    let mut sources = Vec::new();
    files(&repository().join("src/desktop/tauri/src"), ".rs", &mut sources);
    files(&repository().join("src/desktop/tauri/crates"), ".rs", &mut sources);
    let mut found = BTreeSet::new();
    for source in sources {
        let text = fs::read_to_string(source).unwrap();
        for line in text.lines() {
            if !(line.contains("Entry::new(") || (line.contains("const ") && line.contains("SERVICE"))) {
                continue;
            }
            let Some((_, rest)) = line.split_once(OLD_PREFIX) else { continue };
            let service = rest.split('"').next().unwrap_or_default();
            if !service.ends_with('.') {
                found.insert(service.to_owned());
            }
        }
    }
    found
}

fn old_plugins_with_secrets() -> BTreeSet<String> {
    let uses = |path: &Path| {
        let text = fs::read_to_string(path).unwrap_or_default();
        text.contains("secrets/v1") || text.contains("secretsV1")
    };
    let mut found = BTreeSet::new();
    for entry in fs::read_dir(repository().join("plugins/v3/official")).unwrap().flatten() {
        let manifest = entry.path().join("package.json");
        if uses(&manifest) {
            let value: serde_json::Value = serde_json::from_str(&fs::read_to_string(manifest).unwrap()).unwrap();
            found.insert(value["name"].as_str().unwrap().to_owned());
        }
    }
    for entry in fs::read_dir(repository().join("src/desktop/ui/features")).unwrap().flatten() {
        let mut host = Vec::new();
        files(&entry.path().join("host"), ".mjs", &mut host);
        if host.iter().any(|path| uses(path)) {
            found.insert(entry.file_name().to_string_lossy().into_owned());
        }
    }
    found
}

#[test]
fn every_old_secret_store_is_carried_or_listed_as_waiting() {
    let carried: BTreeSet<String> = ADOPTABLE.iter().map(|one| one.service).filter(|service| !service.starts_with("plugin.")).map(str::to_owned).collect();
    let waiting: BTreeSet<String> = NOT_YET.iter().map(|service| (*service).to_owned()).collect();
    assert!(carried.is_disjoint(&waiting), "carried and still listed as waiting: {:?}", &carried & &waiting);
    assert_eq!(&carried | &waiting, old_services());
}

#[test]
fn every_old_plugin_that_kept_secrets_is_carried() {
    let found = old_plugins_with_secrets();
    assert!(found.contains("actions"), "{found:?}");
    let left: Vec<&String> = found
        .iter()
        .filter(|id| !id.starts_with('@') && !ADOPTABLE.iter().any(|one| one.service == format!("plugin.{id}")))
        .collect();
    assert!(left.is_empty(), "no new name takes these over: {left:?}");
}
