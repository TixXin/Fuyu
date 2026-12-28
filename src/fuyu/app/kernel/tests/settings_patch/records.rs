use std::{fs, time::Duration};

use app_kernel::{SettingIssue, SettingsError, SettingsSnapshot};
use serde_json::{Value, json};

use super::{
    FIELDS, FILE, ID, World, install, notifications, running_with, save, shortcuts, stored, values,
};

fn fields() -> String {
    FIELDS.replace(r#"unique_by = "name""#, r#"unique_by = "width", sortable = true"#)
}

fn row(id: &str, width: u32) -> Value {
    json!({"id":id, "name":"同名", "width":width})
}

fn original() -> Value {
    json!([
        {"id":"a", "name":"同名", "width":1, "legacy":{"nested":[{"on":true}, 7]}},
        {"id":"b", "name":"同名", "width":2, "legacy":null}
    ])
}

async fn seed(world: &World, raw: &Value) -> SettingsSnapshot {
    let path = world.inside(FILE);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, serde_json::to_vec(raw).unwrap()).unwrap();
    world.kernel.settings_snapshot(ID).await.unwrap()
}

async fn clear_rules(world: &World, before: &SettingsSnapshot) -> SettingsSnapshot {
    world
        .kernel
        .patch_settings(ID, before, Default::default(), ["rules".into()].into())
        .await
        .unwrap()
}

fn invalid(reason: SettingIssue) -> SettingsError {
    SettingsError::Invalid {
        key: "rules".into(),
        reason,
    }
}

#[tokio::test]
async fn both_editors_keep_extra_cells_by_id_through_edits_and_moves() {
    for runtime in ["rust", "node"] {
        let world = running_with(runtime, &fields()).await;
        let raw = json!({"rules":original(), "retired":7});
        let before = seed(&world, &raw).await;
        assert!(before.is_set("rules"));
        assert_eq!(before.values()["rules"], original());
        let projected = json!([row("a", 1), row("b", 2)]);
        for rows in [projected, original()] {
            let same = save(&world, &before, json!({"rules":rows})).await.unwrap();
            assert_eq!(same.values(), before.values());
            assert!(same.is_set("rules"));
        }
        assert_eq!(
            fs::read(world.inside(FILE)).unwrap(),
            serde_json::to_vec(&raw).unwrap()
        );
        assert!(notifications(&world).await.is_empty());

        let edit = json!({"rules":[row("a", 3), row("b", 2)], "take":true});
        let edited = save(&world, &before, edit).await.unwrap();
        let mut a = original()[0].clone();
        let mut b = original()[1].clone();
        a["width"] = json!(3);
        let mut whole = json!({
            "rules":[a, b], "screen":"main", "layout":"auto", "size":null, "take":true
        });
        assert_eq!(stored(&world), json!({"rules":[a, b], "retired":7, "take":true}));
        assert_eq!(json!(edited.values()), whole);
        let mut sent = vec![whole.clone()];

        let reorder = json!({"rules":[row("b", 2), row("a", 3)]});
        let moved = save(&world, &edited, reorder.clone()).await.unwrap();
        whole["rules"] = json!([b, a]);
        sent.push(whole.clone());
        assert_eq!(stored(&world)["rules"], whole["rules"]);
        assert_eq!(json!(moved.values()), whole);
        let repeated = save(&world, &moved, reorder).await.unwrap();
        assert_eq!(repeated.values(), moved.values());
        assert_eq!(notifications(&world).await, sent);

        a["width"] = json!(2);
        b["width"] = json!(3);
        let echoed = save(&world, &moved, json!({"rules":[b, a]})).await.unwrap();
        whole["rules"] = json!([b, a]);
        sent.push(whole.clone());
        assert_eq!(json!(echoed.values()), whole);
        let last = save(&world, &echoed, json!({"rules":[a, b]})).await.unwrap();
        whole["rules"] = json!([a, b]);
        sent.push(whole.clone());
        assert_eq!(stored(&world), json!({"rules":[a, b], "retired":7, "take":true}));
        assert_eq!(json!(last.values()), whole);
        let reread = world.kernel.settings_snapshot(ID).await.unwrap();
        assert_eq!(reread.values(), last.values());
        assert_eq!(notifications(&world).await, sent);
        assert_eq!(shortcuts(&world), 1);
    }
}

#[tokio::test]
async fn extra_cells_cannot_be_created_changed_or_transferred_even_in_a_mixed_batch() {
    for runtime in ["rust", "node"] {
        let world = running_with(runtime, &fields()).await;
        let k = &world.kernel;
        assert!(!k.adopt(ID, "rules", original()).unwrap());
        assert!(!world.inside(FILE).exists());
        let raw = json!({"rules":original(), "screen":"left"});
        let before = seed(&world, &raw).await;
        assert!(k.set(ID, "rules", Some(original())).is_err());
        let mut added = original();
        added[1]["other"] = Value::Null;
        let mut changed = original();
        changed[0]["legacy"]["nested"][0]["on"] = json!(false);
        let mut swapped = original();
        swapped[1]["legacy"] = original()[0]["legacy"].clone();
        swapped[0]["legacy"] = Value::Null;
        let mut moved = original();
        moved[1]["id"] = json!("c");
        for bad in [added, changed, swapped, moved] {
            let result = k.patch_settings(
                ID,
                &before,
                values(json!({"layout":"wide", "rules":bad, "take":true})),
                ["screen".into()].into(),
            );
            assert_eq!(result.await.unwrap_err(), invalid(SettingIssue::Undeclared));
        }
        for bad in [
            json!([row("a", 6), row("b", 2)]),
            json!([row("a", 1), row("a", 2)]),
            json!([row("a", 2), row("b", 2)]),
        ] {
            let result = save(&world, &before, json!({"rules":bad, "take":true})).await;
            assert_eq!(result.unwrap_err(), invalid(SettingIssue::InvalidValue));
        }
        assert_eq!(stored(&world), raw);
        assert_eq!(shortcuts(&world), 0);
        assert!(notifications(&world).await.is_empty());
    }
}

#[tokio::test]
async fn removal_forgets_the_row_and_an_explicit_empty_list_is_distinct_from_reset() {
    for runtime in ["rust", "node"] {
        let world = running_with(runtime, &fields()).await;
        let before = seed(&world, &json!({"rules":original(), "size":2})).await;
        let edits = json!({"rules":[row("b", 2), row("c", 1)]});
        let removed = save(&world, &before, edits).await.unwrap();
        let remaining = json!([original()[1], row("c", 1)]);
        assert_eq!(removed.values()["rules"], remaining);
        assert_eq!(stored(&world), json!({"rules":remaining, "size":2}));

        let replay = save(&world, &removed, json!({"rules":original()})).await;
        assert_eq!(replay.unwrap_err(), invalid(SettingIssue::Undeclared));
        let add = json!({"rules":[row("a", 1), row("b", 2)]});
        let added = save(&world, &removed, add).await.unwrap();
        assert_eq!(added.values()["rules"], json!([row("a", 1), original()[1]]));
        assert_eq!(stored(&world)["rules"], added.values()["rules"]);
        let empty = save(&world, &added, json!({"rules":[]})).await.unwrap();
        assert!(empty.is_set("rules"));
        assert_eq!(stored(&world), json!({"rules":[], "size":2}));
        let reset = clear_rules(&world, &empty).await;
        assert!(!reset.is_set("rules"));
        assert_eq!(reset.values(), empty.values());
        assert_eq!(stored(&world), json!({"size":2}));
        assert!(!clear_rules(&world, &reset).await.is_set("rules"));
        assert_eq!(
            notifications(&world).await,
            [removed, added, empty, reset].map(|snapshot| json!(snapshot.values()))
        );
    }
}

#[tokio::test]
async fn ambiguous_old_cells_block_guesses_but_not_reset_empty_or_known_only_repairs() {
    for runtime in ["rust", "node"] {
        let world = running_with(runtime, &fields()).await;
        let edits = json!({"rules":[row("a", 1)], "take":true});
        for rows in [
            json!([{"name":"同名", "width":1, "legacy":null}]),
            json!([{"id":"  ", "name":"同名", "width":1, "legacy":false}]),
            json!([{"id":1, "name":"同名", "width":1, "legacy":{}}]),
            json!([original()[0], row("a", 2)]),
            json!([row("b", 1), original()[1]]),
        ] {
            let raw = json!({"rules":rows});
            let before = seed(&world, &raw).await;
            let result = save(&world, &before, edits.clone()).await;
            assert_eq!(result.unwrap_err(), invalid(SettingIssue::InvalidValue));
            assert_eq!(stored(&world), raw);
        }
        assert_eq!(shortcuts(&world), 0);
        assert!(notifications(&world).await.is_empty());

        let bad = json!({"rules":[{"legacy":null}]});
        let before = seed(&world, &bad).await;
        let empty = save(&world, &before, json!({"rules":[]})).await.unwrap();
        assert!(empty.is_set("rules"));
        assert_eq!(stored(&world), json!({"rules":[]}));
        let before = seed(&world, &bad).await;
        let reset = clear_rules(&world, &before).await;
        assert!(!reset.is_set("rules"));
        assert_eq!(stored(&world), json!({}));

        let before = seed(&world, &json!({"rules":[row("a", 9), row("a", 1)]})).await;
        let repaired = save(&world, &before, edits.clone()).await.unwrap();
        assert_eq!(stored(&world), edits);
        assert_eq!(
            notifications(&world).await,
            [empty, reset, repaired].map(|snapshot| json!(snapshot.values()))
        );
        assert_eq!(shortcuts(&world), 1);
    }
}

#[tokio::test]
async fn the_manifest_selects_the_id_column_and_defaults_are_not_storage() {
    for runtime in ["rust", "node"] {
        let manifest = fields().replace("\"id\"", "\"uid\"").replace(
            "default = []",
            r#"default = [{ uid = "a", name = "同名", width = 1, legacy = true }]"#,
        );
        let world = running_with(runtime, &manifest).await;
        let before = world.kernel.settings_snapshot(ID).await.unwrap();
        assert!(!before.is_set("rules"));
        let defaults = json!({"rules":before.values()["rules"]});
        let refused = save(&world, &before, defaults).await;
        assert_eq!(refused.unwrap_err(), invalid(SettingIssue::Undeclared));
        assert!(!world.inside(FILE).exists());
        let edits = json!({"rules":[{"uid":"a", "name":"同名", "width":1}]});
        let written = save(&world, &before, edits.clone()).await.unwrap();
        assert_eq!(stored(&world), edits);

        let raw = json!({"rules":[{"uid":"a", "name":"同名", "width":9, "legacy":false}]});
        let damaged = seed(&world, &raw).await;
        let repaired = save(&world, &damaged, edits).await.unwrap();
        let expected = json!([{"uid":"a", "name":"同名", "width":1, "legacy":false}]);
        assert_eq!(repaired.values()["rules"], expected);
        assert_eq!(stored(&world)["rules"], expected);
        assert_eq!(
            notifications(&world).await,
            [json!(written.values()), json!(repaired.values())]
        );
    }
}

#[tokio::test]
async fn reinstalling_the_same_version_rechecks_returning_columns_under_the_new_declaration() {
    for runtime in ["rust", "node"] {
        let world = running_with(runtime, &fields()).await;
        let mut raw = json!({"rules":original()});
        raw["rules"][1]["other"] = json!([1, 2]);
        let old = seed(&world, &raw).await;
        let manifest = fields().replace(
            "item_fields = [",
            r#"item_fields = [
    { key = "legacy", kind = "number", min = 1, max = 3, default = 2, title = { zh = "旧列", en = "Legacy" } },"#,
        );
        install(&world, runtime, &manifest).await;
        let blocked = save(&world, &old, raw.clone()).await;
        assert_eq!(blocked.unwrap_err(), SettingsError::Conflict);
        let current = world.kernel.settings_snapshot(ID).await.unwrap();
        assert_eq!(current.values()["rules"], raw["rules"]);
        let invalid_old = save(&world, &current, raw.clone()).await;
        assert_eq!(invalid_old.unwrap_err(), invalid(SettingIssue::InvalidValue));
        let mut new = json!({"rules":[row("b", 2), row("a", 1)]});
        new["rules"][1]["legacy"] = json!(4);
        let out_of_range = save(&world, &current, new.clone()).await;
        assert_eq!(out_of_range.unwrap_err(), invalid(SettingIssue::InvalidValue));
        assert_eq!(stored(&world), raw);
        assert!(notifications(&world).await.is_empty());
        new["rules"][1]["legacy"] = json!(3);
        let saved = save(&world, &current, new.clone()).await.unwrap();
        new["rules"][0]["other"] = json!([1, 2]);
        assert_eq!(stored(&world), new);
        assert_eq!(saved.values()["rules"], new["rules"]);
        assert_eq!(notifications(&world).await, [json!(saved.values())]);

        let backup = world.kernel.snapshots(ID).remove(0);
        world.kernel.go_back_to(ID, &backup.name).await.unwrap();
        world.up(ID).await;
        let edit = json!({"rules":[original()[1], row("a", 3)]});
        for stale in [&old, &saved] {
            let result = save(&world, stale, edit.clone()).await;
            assert_eq!(result.unwrap_err(), SettingsError::Conflict);
        }
        let restored = world.kernel.settings_snapshot(ID).await.unwrap();
        assert_eq!(restored.values()["rules"], raw["rules"]);
        let after = save(&world, &restored, edit).await.unwrap();
        raw["rules"][0]["width"] = json!(3);
        let rows = json!([raw["rules"][1], raw["rules"][0]]);
        assert_eq!(stored(&world)["rules"], rows);
        assert_eq!(after.values()["rules"], rows);
        assert_eq!(
            notifications(&world).await,
            [json!(saved.values()), json!(after.values())]
        );
    }
}

#[tokio::test]
async fn concurrent_edits_to_another_key_require_a_fresh_snapshot_before_retry() {
    for runtime in ["rust", "node"] {
        let world = running_with(runtime, &fields()).await;
        let first = seed(&world, &json!({"rules":original()})).await;
        let second = world.kernel.settings_snapshot(ID).await.unwrap();
        let rows = json!({"rules":[row("b", 2), row("a", 4)]});
        let other = json!({"screen":"left", "take":true});
        let saves = tokio::join!(
            save(&world, &first, rows.clone()),
            save(&world, &second, other.clone())
        );
        let (winner, retry) = match saves {
            (Ok(saved), Err(SettingsError::Conflict)) => (saved, other),
            (Err(SettingsError::Conflict), Ok(saved)) => (saved, rows),
            _ => panic!("expected exactly one writer"),
        };
        let invalid = json!({"rules":[{"id":"a", "name":"同名", "width":4, "legacy":null}]});
        assert_eq!(
            save(&world, &first, invalid).await.unwrap_err(),
            SettingsError::Conflict
        );
        assert_eq!(notifications(&world).await, [json!(winner.values())]);
        let fresh = world.kernel.settings_snapshot(ID).await.unwrap();
        let last = save(&world, &fresh, retry).await.unwrap();
        let mut a = original()[0].clone();
        a["width"] = json!(4);
        let expected = json!({"rules":[original()[1], a], "screen":"left", "take":true});
        assert_eq!(stored(&world), expected);
        assert_eq!(last.values()["rules"], expected["rules"]);
        assert_eq!(
            notifications(&world).await,
            [json!(winner.values()), json!(last.values())]
        );
        assert_eq!(shortcuts(&world), 1);
    }
}

#[tokio::test]
async fn a_changed_extra_cell_or_file_version_wins_over_validation() {
    for runtime in ["rust", "node"] {
        let world = running_with(runtime, &fields()).await;
        let mut raw = json!({"rules":original()});
        let before = seed(&world, &raw).await;
        let path = world.inside(FILE);
        let time = path.metadata().unwrap().modified().unwrap();
        raw["rules"][0]["legacy"]["nested"][1] = json!(8);
        fs::write(&path, serde_json::to_vec(&raw).unwrap()).unwrap();
        let set_time = |stamp| {
            fs::OpenOptions::new()
                .write(true)
                .open(&path)
                .unwrap()
                .set_modified(stamp)
                .unwrap();
        };
        set_time(time);
        let edits = json!({"rules":original(), "take":true});
        let changed = save(&world, &before, edits.clone()).await;
        assert_eq!(changed.unwrap_err(), SettingsError::Conflict);
        let current = world.kernel.settings_snapshot(ID).await.unwrap();
        set_time(time - Duration::from_secs(3600));
        let retouched = save(&world, &current, edits).await;
        assert_eq!(retouched.unwrap_err(), SettingsError::Conflict);
        assert_eq!(stored(&world), raw);
        assert_eq!(shortcuts(&world), 0);
        assert!(notifications(&world).await.is_empty());
    }
}

#[tokio::test]
async fn size_is_checked_after_restoring_omitted_cells_before_notifying_anyone() {
    for runtime in ["rust", "node"] {
        let world = running_with(runtime, &fields()).await;
        let mut raw = json!({"rules":original()});
        raw["rules"][0]["legacy"]["data"] = json!("a".repeat(300 << 10));
        let before = seed(&world, &raw).await;
        let edits = json!({"rules":[row("a", 4)], "take":true, "screen":"b".repeat(240 << 10)});
        let limit = 512 << 10;
        let size = |value: &Value| serde_json::to_vec_pretty(value).unwrap().len();
        assert!(size(&raw) < limit && size(&edits) < limit);
        let mut merged = edits.clone();
        merged["rules"][0]["legacy"] = raw["rules"][0]["legacy"].clone();
        let bytes = size(&merged);
        assert!(bytes > limit);
        assert_eq!(
            save(&world, &before, edits).await.unwrap_err(),
            SettingsError::TooLarge { bytes, limit }
        );
        assert!(stored(&world) == raw);
        assert_eq!(shortcuts(&world), 0);
        assert!(notifications(&world).await.is_empty());
    }
}
