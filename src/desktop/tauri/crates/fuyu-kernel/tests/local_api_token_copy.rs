#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::{fs, path::Path, sync::Arc};

use fuyu_kernel::{
    events::RecordedEvents,
    local_api::{self, LocalApiHost, LocalApiSetup, CONFIG_FILE_NAME},
    runtime::KernelEnv,
};
use serde_json::{json, Value};

struct NoIsland;

impl LocalApiHost for NoIsland {}

fn token_in(path: &Path) -> Value {
    serde_json::from_str::<Value>(&fs::read_to_string(path).unwrap()).unwrap()["token"].clone()
}

fn reset() -> Value {
    serde_json::to_value(local_api::reset_token().unwrap()).unwrap()
}

#[test]
fn a_reset_says_when_the_copy_for_older_tools_keeps_the_old_token() {
    let dir = std::env::temp_dir().join(format!("fuyu-kernel-local-api-copy-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let path = dir.join(CONFIG_FILE_NAME);
    let copy = dir.join("older").join(CONFIG_FILE_NAME);
    local_api::init(LocalApiSetup {
        path: path.clone(),
        mirror: Some(copy.clone()),
        version: "9.9.9".into(),
        env: KernelEnv::headless_with_foundation(Arc::new(RecordedEvents::default())),
        host: Arc::new(NoIsland),
    })
    .unwrap();
    let old = token_in(&path);
    assert_eq!(token_in(&copy), old);

    let blocked = copy.with_extension("json.tmp");
    fs::create_dir(&blocked).unwrap();
    let half_done = reset();
    assert_ne!(token_in(&path), old);
    assert_eq!(token_in(&copy), old);
    assert_eq!(half_done["outdatedCopy"], json!(copy.display().to_string()));
    assert!(!half_done.to_string().contains(old.as_str().unwrap()));
    fs::remove_dir(&blocked).unwrap();

    assert_eq!(reset()["outdatedCopy"], Value::Null);
    assert_eq!(token_in(&copy), token_in(&path));
    let _ = fs::remove_dir_all(&dir);
}
