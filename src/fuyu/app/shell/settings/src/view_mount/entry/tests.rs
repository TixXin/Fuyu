use std::collections::BTreeMap;

use fuyu_api::{BlockKind, SettingKind, SettingsBlock, view::{self, Node, column, input, text}};
use serde_json::{Value, json};

use crate::{tests::{entry, setting}, view_mount::decode};

fn preview() -> SettingsBlock {
    serde_json::from_value(json!({
        "id": "swatch", "kind": "preview", "view_id": "sample", "watch": ["caption", "other", "path", "file", "password", "number"]
    })).unwrap()
}

#[test]
fn only_watched_editable_values_reach_the_preview() {
    let mut hidden = setting("other", SettingKind::Text, json!(""));
    hidden.extra.insert("hidden".into(), json!(true));
    let owner = entry("one", vec![
        setting("caption", SettingKind::Text, json!("saved")),
        setting("unwatched", SettingKind::Text, json!("")),
        setting("path", SettingKind::Folder, json!("")),
        setting("file", SettingKind::File, json!("")),
        setting("password", SettingKind::Password, Value::Null),
        setting("number", SettingKind::Number, json!(1)),
        hidden,
    ]);
    let draft = ["caption", "unwatched", "path", "file", "password", "number", "other"].into_iter()
        .map(|key| (key.to_owned(), json!("typed"))).collect::<BTreeMap<_, _>>();
    let mut block = preview();
    assert_eq!(owner.preview_values(&block, draft.clone()), Some(BTreeMap::from([("caption".into(), json!("typed"))])));
    assert_eq!(owner.values.get("caption"), Some(&json!("saved")));
    block.kind = BlockKind::View;
    assert!(owner.preview_values(&block, draft).is_none());
}

#[test]
fn malformed_unknown_oversized_and_duplicate_inputs_fall_back() {
    assert!(decode(b"{").is_none());
    assert!(decode(br#"{"future":{}}"#).is_none());
    let mut bytes = serde_json::to_vec(&Node::from(text("ok"))).unwrap();
    assert!(decode(&bytes).is_some());
    bytes.resize(view::BYTE_LIMIT + 1, b' ');
    assert!(decode(&bytes).is_none());
    let input = Node::from(input("same", "name"));
    let invalid = Node::from(column([input.clone(), input]));
    assert!(decode(&serde_json::to_vec(&invalid).unwrap()).is_none());
}
