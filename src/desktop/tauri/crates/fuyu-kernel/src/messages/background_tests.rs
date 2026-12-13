use std::collections::BTreeMap;

use serde_json::json;

use super::background::{load_state, save_state, PersistedState};
use crate::settings::Settings;

#[test]
fn load_state_migrates_only_mail_and_im_health_dismissed_and_prefers_saved_file() {
    let dir = std::env::temp_dir().join(format!("fuyu-msg-bg-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    let raw_settings = json!({
        "app": "fuyu",
        "version": 1,
        "keys": {
            "fuyu-integration-health-dismissed": r#"{"calendar:c1":"sig0","mail:user@example.invalid":"sig1","im:telegram":"sig2"}"#
        }
    })
    .to_string();
    let settings = Settings::parse(&raw_settings);
    let migrated = load_state(&dir, &settings);
    assert_eq!(
        migrated.health_dismissed.get("mail:user@example.invalid").map(String::as_str),
        Some("sig1")
    );
    assert_eq!(
        migrated.health_dismissed.get("im:telegram").map(String::as_str),
        Some("sig2")
    );
    assert!(!migrated.health_dismissed.contains_key("calendar:c1"));

    let updated = PersistedState {
        health_dismissed: BTreeMap::from([("im:feishu".into(), "sig3".into())]),
    };
    save_state(&dir, &updated).unwrap();
    assert_eq!(load_state(&dir, &settings), updated);

    let _ = std::fs::remove_dir_all(&dir);
}
