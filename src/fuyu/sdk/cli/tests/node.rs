use std::fs;
use std::path::PathBuf;

use fuyu_command::{node, stamp};
use serde_json::{Value, json};

fn project(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("node-sdk").join(name);
    if dir.exists() {
        fs::remove_dir_all(&dir).unwrap();
    }
    node::scaffold(&dir, "sample", Some(concat!(env!("CARGO_MANIFEST_DIR"), "/.."))).unwrap();
    dir
}

#[test]
fn node_template_uses_the_sdk_locally_and_tracks_dependency_changes() {
    let dir = project("clicker");
    assert!(node::selected(&dir));
    let pkg: Value = serde_json::from_slice(&fs::read(dir.join("package.json")).unwrap()).unwrap();
    assert_eq!(pkg["name"], "@sample/clicker");
    assert_eq!(pkg["fuyu"]["runtime"], "node");
    assert!(pkg["devDependencies"]["@fuyu-app/plugin"].as_str().unwrap().starts_with("file:"));
    assert!(dir.join(pkg["main"].as_str().unwrap()).is_file());
    assert!(dir.join(pkg["fuyu"]["icon"].as_str().unwrap()).is_file());
    let own = json!({ "zh": "clicker", "en": "clicker" });
    assert_eq!(pkg["fuyu"]["title"], own);
    assert_eq!(pkg["fuyu"]["points"][0]["title"], own);
    assert_eq!(fs::read_to_string(dir.join("README.md")).unwrap().lines().next(), Some("# clicker"));
    assert!(node::scaffold(&dir, "another", None).is_err());
    let before = stamp(&dir);
    fs::write(dir.join("package-lock.json"), "{}").unwrap();
    assert_ne!(stamp(&dir), before);
}

#[test]
fn node_check_rejects_ambiguous_packages_and_missing_translations_before_bundling() {
    let dir = project("invalid");
    let path = dir.join("package.json");
    let original: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    let reject = |pkg: &Value, reason: &str| {
        fs::write(&path, pkg.to_string()).unwrap();
        let problem = node::check(&dir).unwrap_err();
        assert!(problem.0.contains(reason), "{problem}");
    };
    let mut pkg = original.clone();
    pkg["fuyu"].as_object_mut().unwrap().remove("runtime");
    reject(&pkg, "runtime");
    pkg["fuyu"]["runtime"] = json!("unexpected");
    reject(&pkg, "runtime");
    let mut pkg = original.clone();
    pkg["fuyu"]["id"] = json!("@wrong/counter");
    reject(&pkg, "fuyu.id");
    let mut pkg = original.clone();
    pkg["main"] = json!("../other.ts");
    reject(&pkg, "package-relative");
    fs::write(dir.join("text/en.toml"), "").unwrap();
    reject(&original, "count");
    assert!(!dir.join("target").exists());
}
