use std::collections::BTreeMap;

use serde_json::{Value, json};
use sync::{
    categories::{
        SecretStamps, SyncCategory, checked_pin_key, looks_like_secret,
        reconcile_plugin_secrets_doc, secret_entry_id, text_sha256, tidy_clip_favorites,
        tidy_links, todos_apply, todos_to_doc,
    },
    clock::{Clock, Hlc, MAX_FORWARD_DRIFT_MS, TOMBSTONE_KEEP_MS},
    layout::{Doc, Entry, Note},
    merge::{Rules, merge, needs_brake, prune, removed, restamp_edits},
};

const NOW_MS: u64 = 1_800_000_000_000;

#[test]
fn hlc_ordering_tiebreaker_and_24h_forward_drift_guard() {
    let mut clock = Clock::new("dev0000000000001");
    let t1 = clock.tick(NOW_MS);
    let t2 = clock.tick(NOW_MS);
    assert!(t2 > t1);
    assert_eq!(t1.to_string(), "001800000000000-000000-dev0000000000001");

    let far_future = Hlc::from_millis(NOW_MS + MAX_FORWARD_DRIFT_MS + 60_000, "dev0000000000002");
    clock.observe(&far_future, NOW_MS);
    let after_drift = clock.tick(NOW_MS + 1_000);
    assert_eq!(after_drift.ms, NOW_MS + 1_000);

    let base = Doc {
        entries: BTreeMap::from([(
            "item-1".into(),
            Entry {
                value: json!({ "title": "old" }),
                updated_at: far_future.clone(),
            },
        )]),
        ..Doc::default()
    };
    let mut local = Doc {
        entries: BTreeMap::from([(
            "item-1".into(),
            Entry {
                value: json!({ "title": "edited locally after sync" }),
                updated_at: Hlc::from_millis(NOW_MS + 2_000, "dev0000000000001"),
            },
        )]),
        ..Doc::default()
    };
    restamp_edits(&mut local, &base, None, "dev0000000000001", NOW_MS + 2_000);
    let restamped = &local.entries["item-1"].updated_at;
    assert!(restamped > &far_future);
    assert_ne!(restamped, &far_future);

    let same_stamp = Hlc::from_millis(NOW_MS, "dev0000000000001");
    let doc_few = Doc {
        entries: BTreeMap::from([(
            "tie".into(),
            Entry {
                value: json!({ "title": "A" }),
                updated_at: same_stamp.clone(),
            },
        )]),
        ..Doc::default()
    };
    let doc_rich = Doc {
        entries: BTreeMap::from([(
            "tie".into(),
            Entry {
                value: json!({ "title": "A", "note": "more fields", "project": "work" }),
                updated_at: same_stamp,
            },
        )]),
        ..Doc::default()
    };
    let rules = Rules {
        first: false,
        keeps_pinned: false,
        pinned: &|_| false,
    };
    let merged = merge(&doc_few, &doc_rich, None, &rules, &mut || {
        clock.tick(NOW_MS)
    });
    assert_eq!(merged.entries["tie"].value["note"], "more fields");
}

#[test]
fn tombstones_required_for_deletion_and_pruned_after_90_days() {
    let mut clock = Clock::new("dev0000000000001");
    let rules = Rules {
        first: false,
        keeps_pinned: false,
        pinned: &|_| false,
    };

    let local = Doc::default();
    let remote = Doc {
        entries: BTreeMap::from([(
            "missing-locally".into(),
            Entry {
                value: json!({ "title": "Still alive" }),
                updated_at: Hlc::from_millis(NOW_MS - 5_000, "dev0000000000002"),
            },
        )]),
        ..Doc::default()
    };
    let restored = merge(&local, &remote, None, &rules, &mut || clock.tick(NOW_MS));
    assert!(restored.entries.contains_key("missing-locally"));

    let mut deleted_local = Doc::default();
    deleted_local.tombstones.insert(
        "missing-locally".into(),
        Hlc::from_millis(NOW_MS, "dev0000000000001"),
    );
    deleted_local.tombstones.insert(
        "ancient".into(),
        Hlc::from_millis(NOW_MS - TOMBSTONE_KEEP_MS - 1_000, "dev0000000000001"),
    );
    let mut after_del = merge(&deleted_local, &remote, None, &rules, &mut || {
        clock.tick(NOW_MS)
    });
    assert!(!after_del.entries.contains_key("missing-locally"));
    assert!(after_del.tombstones.contains_key("missing-locally"));

    prune(&mut after_del, NOW_MS);
    assert!(after_del.tombstones.contains_key("missing-locally"));
    assert!(!after_del.tombstones.contains_key("ancient"));
}

#[test]
fn daily_note_same_day_conflict_keeps_both_with_divider_and_skips_subsets() {
    let mut clock = Clock::new("deva000000000001");
    let rules = Rules {
        first: false,
        keeps_pinned: false,
        pinned: &|_| false,
    };
    let base = Doc {
        notes: BTreeMap::from([(
            "2027-01-15".into(),
            Note {
                text: "Initial plan".into(),
                updated_at: Hlc::from_millis(NOW_MS - 10_000, "deva000000000001"),
            },
        )]),
        ..Doc::default()
    };
    let local = Doc {
        notes: BTreeMap::from([(
            "2027-01-15".into(),
            Note {
                text: "Initial plan\nLocal paragraph".into(),
                updated_at: Hlc::from_millis(NOW_MS - 2_000, "deva000000000001"),
            },
        )]),
        ..Doc::default()
    };
    let remote = Doc {
        notes: BTreeMap::from([(
            "2027-01-15".into(),
            Note {
                text: "Initial plan\nRemote paragraph".into(),
                updated_at: Hlc::from_millis(NOW_MS - 1_000, "devb000000000002"),
            },
        )]),
        ..Doc::default()
    };

    let merged = merge(&local, &remote, Some(&base), &rules, &mut || {
        clock.tick(NOW_MS)
    });
    let text = &merged.notes["2027-01-15"].text;
    assert!(text.contains("Remote paragraph"));
    assert!(text.contains("Local paragraph"));
    assert!(text.contains("——— deva000000000001 ———"));

    let superset_remote = Doc {
        notes: BTreeMap::from([(
            "2027-01-15".into(),
            Note {
                text: "Initial plan\nLocal paragraph\nAnd extra note".into(),
                updated_at: Hlc::from_millis(NOW_MS, "devb000000000002"),
            },
        )]),
        ..Doc::default()
    };
    let deduped = merge(&local, &superset_remote, Some(&base), &rules, &mut || {
        clock.tick(NOW_MS + 1)
    });
    assert!(!deduped.notes["2027-01-15"].text.contains("———"));
}

#[test]
fn first_merge_only_backup_restore_default_reset_and_unlimited_presets() {
    let mut clock = Clock::new("deva000000000001");
    let cat = SyncCategory::Settings;
    let pinned_id = "field:fuyu-settings/todoEnabled";
    let normal_id = "field:fuyu-settings/theme";

    let local = Doc {
        entries: BTreeMap::from([
            (
                pinned_id.into(),
                Entry {
                    value: json!(true),
                    updated_at: Hlc::from_millis(NOW_MS - 5_000, "deva000000000001"),
                },
            ),
            (
                normal_id.into(),
                Entry {
                    value: json!("dark"),
                    updated_at: Hlc::from_millis(NOW_MS - 5_000, "deva000000000001"),
                },
            ),
        ]),
        ..Doc::default()
    };
    let remote = Doc {
        entries: BTreeMap::from([
            (
                pinned_id.into(),
                Entry {
                    value: json!(false),
                    updated_at: Hlc::from_millis(NOW_MS, "devb000000000002"),
                },
            ),
            (
                normal_id.into(),
                Entry {
                    value: json!("light"),
                    updated_at: Hlc::from_millis(NOW_MS, "devb000000000002"),
                },
            ),
        ]),
        ..Doc::default()
    };

    let restored_rules = Rules {
        first: true,
        keeps_pinned: true,
        pinned: &|id| cat.is_pinned_entry(id),
    };
    let after_restore = merge(&local, &remote, None, &restored_rules, &mut || {
        clock.tick(NOW_MS)
    });
    assert_eq!(after_restore.entries[pinned_id].value, json!(true));
    assert_eq!(after_restore.entries[normal_id].value, json!("light"));

    let mut presets_local = Doc::default();
    let mut presets_remote = Doc::default();
    for idx in 0..8 {
        presets_local.put(
            format!("preset-{idx}"),
            json!({ "name": format!("Local {idx}") }),
            Hlc::from_millis(NOW_MS, "deva000000000001"),
        );
    }
    for idx in 8..14 {
        presets_remote.put(
            format!("preset-{idx}"),
            json!({ "name": format!("Remote {idx}") }),
            Hlc::from_millis(NOW_MS, "devb000000000002"),
        );
    }
    let preset_rules = Rules {
        first: false,
        keeps_pinned: false,
        pinned: &|_| false,
    };
    let all_presets = merge(
        &presets_local,
        &presets_remote,
        None,
        &preset_rules,
        &mut || clock.tick(NOW_MS),
    );
    assert_eq!(all_presets.entries.len(), 14);
}

#[test]
fn links_clip_favorites_plugin_secrets_vault_fallback_and_v4_isolation() {
    assert_eq!(SyncCategory::Todos.remote_name(), "todos");
    assert_eq!(SyncCategory::Snippets.remote_name(), "snippets");
    assert_eq!(SyncCategory::Links.remote_name(), "links");
    assert_eq!(SyncCategory::Settings.remote_name(), "v4-settings");
    assert_eq!(SyncCategory::Presets.remote_name(), "v4-presets");
    assert_eq!(
        SyncCategory::ClipFavorites.remote_name(),
        "v4-clip-favorites"
    );
    assert_eq!(
        SyncCategory::PluginSecrets.remote_name(),
        "v4-plugin-secrets"
    );

    let mut clock = Clock::new("deva000000000001");
    let mut links = Doc::default();
    links.put(
        "b1",
        json!({ "url": "https://fuyu.app", "title": "Old", "sortKey": "M" }),
        Hlc::from_millis(NOW_MS - 1_000, "deva000000000001"),
    );
    links.put(
        "b2",
        json!({ "url": "https://fuyu.app", "title": "New", "sortKey": "M" }),
        Hlc::from_millis(NOW_MS, "devb000000000002"),
    );
    links.put(
        "b3",
        json!({ "url": "https://docs.fuyu.app", "title": "Docs", "sortKey": "M" }),
        Hlc::from_millis(NOW_MS, "deva000000000001"),
    );
    tidy_links(&mut links, &mut || clock.tick(NOW_MS + 10));
    assert_eq!(links.entries.len(), 2);
    assert!(links.tombstones.contains_key("b1"));
    assert_ne!(
        links.entries["b2"].value["sortKey"],
        links.entries["b3"].value["sortKey"]
    );

    assert_eq!(checked_pin_key("E"), None);
    assert_eq!(checked_pin_key("i"), None);
    assert_eq!(checked_pin_key("n"), None);
    assert_eq!(checked_pin_key("U"), None);
    assert_eq!(checked_pin_key("k").as_deref(), Some("K"));
    assert!(looks_like_secret("token sk-abcdefghijklmnopqrstuvwxyz123456"));

    let mut clips = Doc::default();
    let good_a = "Hello team, meeting at 15:00";
    let good_b = "Project roadmap summary";
    let secret_txt = "ghp_1234567890abcdefghijklmnopqrstuvwx";
    clips.put(
        text_sha256(good_a),
        json!({ "text": good_a, "pinKey": "K" }),
        Hlc::from_millis(NOW_MS - 500, "deva000000000001"),
    );
    clips.put(
        text_sha256(good_b),
        json!({ "text": good_b, "pinKey": "K" }),
        Hlc::from_millis(NOW_MS, "devb000000000002"),
    );
    clips.put(
        text_sha256(secret_txt),
        json!({ "text": secret_txt }),
        Hlc::from_millis(NOW_MS, "deva000000000001"),
    );
    clips.put(
        "wrong-hash",
        json!({ "text": "tampered" }),
        Hlc::from_millis(NOW_MS, "deva000000000001"),
    );
    tidy_clip_favorites(&mut clips, &mut || clock.tick(NOW_MS + 20));
    assert_eq!(clips.entries.len(), 2);
    assert!(clips.entries[&text_sha256(good_a)].value.get("pinKey").is_none());
    assert_eq!(clips.entries[&text_sha256(good_b)].value["pinKey"], "K");

    let mut stamps = SecretStamps::default();
    let id = secret_entry_id("@fuyu/ai-services", "openai-key");
    let initial = BTreeMap::from([(id.clone(), "secret-val-1".to_owned())]);
    let doc1 = reconcile_plugin_secrets_doc(
        &initial,
        &|_, _| Ok(None),
        &mut stamps,
        &mut || clock.tick(NOW_MS + 30),
    )
    .unwrap();
    assert!(doc1.entries.contains_key(&id));

    let empty_index = BTreeMap::new();
    let doc2 = reconcile_plugin_secrets_doc(
        &empty_index,
        &|plugin, name| {
            if plugin == "@fuyu/ai-services" && name == "openai-key" {
                Ok(Some("secret-val-1".into()))
            } else {
                Ok(None)
            }
        },
        &mut stamps,
        &mut || clock.tick(NOW_MS + 40),
    )
    .unwrap();
    assert!(doc2.entries.contains_key(&id));
    assert!(doc2.tombstones.is_empty());

    let stripped = SyncCategory::PluginSecrets.base_doc(&doc2);
    assert!(stripped.entries[&id].value.get("value").is_none());

    let raw_todos = json!({
        "date": "2027-01-15",
        "dailyNote": "Ship sync plugin",
        "todos": [
            { "id": "t1", "title": "Write tests", "completed": false }
        ],
        "scheduled": [],
        "archives": [],
        "tombstones": []
    });
    let t_doc = todos_to_doc(&raw_todos, "deva000000000001");
    let applied: Value = todos_apply(&raw_todos, &t_doc);
    assert_eq!(applied["todos"][0]["title"], "Write tests");
    assert_eq!(applied["dailyNote"], "Ship sync plugin");

    let mut big_local = Doc::default();
    for i in 0..10 {
        big_local.put(
            format!("id-{i}"),
            json!({ "title": format!("Item {i}") }),
            Hlc::from_millis(NOW_MS, "deva000000000001"),
        );
    }
    let mut after_mass_del = big_local.clone();
    for i in 0..6 {
        after_mass_del.entries.remove(&format!("id-{i}"));
    }
    let count = removed(&big_local, &after_mass_del);
    assert_eq!(count, 6);
    assert!(needs_brake(&big_local, count));
}
