use std::{
    fs,
    path::PathBuf,
    sync::{Arc, Mutex},
};

use app_kernel::{
    KeyError::Conflict,
    KeyOutcome::{Saved, Unchanged},
};
use fuyu_api::PluginRuntime::{Node, Rust};
use serde_json::{Value, json};

use super::{A, lock, notices, open, running, saved, write};

#[tokio::test]
async fn the_receipt_undoes_just_its_write_and_restores_the_missing_override() {
    for runtime in [Rust, Node] {
        let world = running(runtime).await;
        let k = &world.kernel;
        let before = open(&world);
        let mine = write(&world, &before, Some("F8"));
        assert_eq!(mine.key(), Some("F8"));
        assert!(mine.holds_key());
        assert_eq!(k.set_key_if_with_receipt(&before, Some("F8")), Ok((Unchanged, None)));
        assert_eq!(k.set_key_if_with_receipt(&mine, Some("F8")), Ok((Unchanged, None)));
        assert_eq!(notices(&world), 1);
        let restored = write(&world, &mine, before.override_key());
        assert_eq!(restored.key(), before.default_key());
        assert_ne!(restored, before);
        assert_eq!(k.set_key_if(&before, Some("F8")), Err(Conflict));
        assert_eq!(saved(&world)["keys"], json!({}));
        assert_eq!(notices(&world), 2);
    }
}

#[tokio::test]
async fn a_second_editor_can_change_and_restore_the_key_before_the_first_save_returns() {
    for runtime in [Rust, Node] {
        let world = running(runtime).await;
        let k = &world.kernel;
        let before = open(&world);
        let observed = Arc::new(Mutex::new(Vec::new()));
        let record = Arc::clone(&observed);
        let other = k.downgrade();
        let path = world.inside("keys.json");
        k.system("editor", |_| {}, |ctx| {
            ctx.holders_changed(move || {
                let k = other.upgrade().unwrap();
                let current = k.key_snapshot(A, "open").unwrap();
                let disk: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
                assert_eq!(disk["keys"][A]["open"].as_str(), current.override_key());
                let count = {
                    let mut seen = lock(&record);
                    seen.push(current.clone());
                    seen.len()
                };
                let next = match count {
                    1 => "F9",
                    2 => "F8",
                    _ => return,
                };
                assert_eq!(k.set_key_if(&current, Some(next)), Ok(Saved));
            });
            Ok(())
        }).unwrap();

        let (outcome, receipt) = k.set_key_if_with_receipt(&before, Some("F8")).unwrap();
        assert_eq!(outcome, Saved);
        let mine = receipt.unwrap();
        let seen = lock(&observed).clone();
        assert_eq!(seen.len(), 3);
        assert_eq!(mine, seen[0]);
        assert_eq!(mine.override_key(), Some("F8"));
        assert_eq!(seen[1].override_key(), Some("F9"));
        assert_eq!(seen[2].override_key(), Some("F8"));
        assert_ne!(mine, seen[2]);
        assert_eq!(k.set_key_if_with_receipt(&mine, before.override_key()), Err(Conflict));
        assert_eq!(k.set_key_if(&mine, before.override_key()), Err(Conflict));
        assert_eq!(k.set_key_if_with_receipt(&mine, Some("F8")), Ok((Unchanged, None)));
        assert_eq!(open(&world), seen[2]);
        assert_eq!(saved(&world)["keys"], json!({ (A): { "open": "F8" } }));
        assert_eq!(notices(&world), 3);
        assert_eq!(lock(&observed).len(), 3);
    }
}

#[tokio::test]
async fn a_sibling_command_keeps_its_own_version_when_undo_restores_an_empty_override() {
    for runtime in [Rust, Node] {
        let world = running(runtime).await;
        let k = &world.kernel;
        let list = k.key_snapshot(A, "list").unwrap();
        let disabled = write(&world, &open(&world), Some(""));
        let mine = write(&world, &disabled, Some("F8"));
        let other = write(&world, &list, Some("F9"));
        assert_eq!(mine, open(&world));
        let undone = write(&world, &mine, disabled.override_key());
        assert_eq!(undone.key(), None);
        assert!(!undone.holds_key());
        assert_ne!(undone, disabled);
        assert_eq!(k.key_snapshot(A, "list").unwrap(), other);
        assert_eq!(saved(&world)["keys"], json!({ (A): { "open": "", "list": "F9" } }));
        assert_eq!(notices(&world), 4);
    }
}

#[tokio::test]
async fn a_default_that_changes_at_commit_leaves_a_saved_edit_without_an_undo_receipt() {
    tokio::task_local! {
        static KEY_FILE: PathBuf;
    }

    for runtime in [Rust, Node] {
        let world = running(runtime).await;
        let k = &world.kernel;
        KEY_FILE.sync_scope(world.inside("keys.json"), || {
            k.set_usual_keys(|key| {
                if KEY_FILE.with(|file| file.is_file()) {
                    format!("Shift+{key}")
                } else {
                    key.to_owned()
                }
            });
            lock(&world.news).clear();
            let before = open(&world);
            assert_eq!(k.set_key_if_with_receipt(&before, Some("F8")), Ok((Saved, None)));
            let latest = open(&world);
            assert_ne!(before.default_key(), latest.default_key());
            assert_eq!(latest.override_key(), Some("F8"));
            assert_eq!(saved(&world)["keys"][A]["open"], "F8");
            assert_eq!(k.set_key_if(&before, None), Err(Conflict));
            assert_eq!(notices(&world), 1);
        });
    }
}
