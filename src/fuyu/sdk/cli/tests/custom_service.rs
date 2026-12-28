use std::fs;
use std::path::{Path, PathBuf};

use fuyu_command::{Options, check, manifest_of, to_toml};
use serde_json::{Value, json};

fn example(runtime: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../examples/service-call").join(runtime)
}

#[test]
fn the_rust_example_passes_the_check() {
    let report = check(&Options { dir: example("rust"), ..Options::default() });
    let found: Vec<_> = report.errors.iter().map(|issue| &issue.message).collect();
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn a_package_may_name_its_own_services_but_not_invent_built_in_ones() {
    let mut package: Value = serde_json::from_str(include_str!("../../examples/service-call/node/package.json")).unwrap();
    package["metadata"] = json!({ "fuyu": package["fuyu"] });
    package["metadata"]["fuyu"]["id"] = package["name"].clone();
    let mut manifest = manifest_of(&package).unwrap();
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("custom-service");
    fs::create_dir_all(dir.join("assets")).unwrap();
    fs::copy(example("node").join("assets/icon.svg"), dir.join("assets/icon.svg")).unwrap();
    let mut refused = |name: &str| {
        manifest.provides = vec![name.to_owned()];
        fs::write(dir.join("plugin.toml"), to_toml(&manifest).unwrap()).unwrap();
        let report = check(&Options { dir: dir.clone(), ..Options::default() });
        report.errors.iter().any(|issue| issue.message.contains("unknown service"))
    };
    for name in ["@demo/node-tally/v1", "@a-b/c2/v12", "@demo/video/v1"] {
        assert!(!refused(name), "{name}");
    }
    for name in ["tally", "tally/v1", "@demo/tally", "@demo/video", "@demo/tally/v0", "@Demo/tally/v1", "@demo/a/b/v1"] {
        assert!(refused(name), "{name}");
    }
}
