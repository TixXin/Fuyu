#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::{fs, path::PathBuf, sync::Arc};

use serde_json::{json, Value};

use fuyu_kernel::{
    events::RecordedEvents,
    media_control::{players::CUSTOM_PLAYERS_FILE, PLUGIN_ID},
    reminders::RecordedReminders,
    runtime::{Kernel, KernelEnv},
    settings::MemorySettings,
};

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "fuyu-kernel-media-control-{name}-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

#[test]
fn headless_kernel_manages_custom_players_and_enforces_music_builtin_switch() {
    let dir = temp_dir("commands");
    let events = Arc::new(RecordedEvents::default());
    let env = KernelEnv::headless(
        events,
        Arc::new(MemorySettings::new()),
        Arc::new(RecordedReminders::default()),
    );
    let builtins = Arc::clone(&env.builtins);
    let kernel = Kernel::headless(dir.clone(), env).expect("create headless kernel");

    let initial = kernel
        .call("get_custom_media_players", Value::Null)
        .expect("read initial custom players");
    assert_eq!(initial, json!([]));

    let added = kernel
        .call(
            "add_custom_media_player",
            json!({ "id": "C:\\Players\\MyBox.exe", "label": "MyBox Music" }),
        )
        .expect("add custom player");
    assert_eq!(
        added,
        json!([{ "id": "mybox.exe", "label": "MyBox Music" }])
    );
    assert!(dir.join(CUSTOM_PLAYERS_FILE).is_file());

    let updated = kernel
        .call(
            "add_custom_media_player",
            json!({ "id": "mybox.exe", "label": "" }),
        )
        .expect("update custom player label");
    assert_eq!(
        updated,
        json!([{ "id": "mybox.exe", "label": "MyBox Music" }])
    );

    let removed = kernel
        .call("remove_custom_media_player", json!({ "id": "MYBOX.EXE" }))
        .expect("remove custom player");
    assert_eq!(removed, json!([]));

    builtins.switch(PLUGIN_ID, false).expect("disable music");

    let state = kernel
        .call("get_media_state", Value::Null)
        .expect("get_media_state while music off");
    assert_eq!(state["available"], false);
    assert_eq!(state["playbackStatus"], "unavailable");

    let level = kernel
        .call("get_audio_level", Value::Null)
        .expect("get_audio_level while music off");
    assert_eq!(level["active"], false);
    assert_eq!(level["peak"], 0.0);

    let source = kernel
        .call("get_media_source_app", json!({ "source": "Spotify.exe" }))
        .expect("get_media_source_app while music off");
    assert_eq!(source, json!({ "icon": null, "name": null }));

    let front = kernel
        .call("is_media_source_frontmost", json!({ "source": "Spotify.exe" }))
        .expect("is_media_source_frontmost while music off");
    assert_eq!(front, json!(false));

    let play_err = kernel
        .call("media_play_pause", Value::Null)
        .expect_err("media_play_pause fails while music off");
    assert_eq!(play_err.message, "Music is switched off in Fuyu.");

    let host_err = kernel
        .call("media.nowPlaying", Value::Null)
        .expect_err("media.nowPlaying fails with inactive while music off");
    assert_eq!(host_err.code, "inactive");
    assert_eq!(host_err.status, Some(503));

    let bad_session = kernel
        .call("media.next", json!({ "sessionId": "   " }))
        .expect_err("blank sessionId fails with bad-params");
    assert_eq!(bad_session.code, "bad-params");
    assert_eq!(bad_session.status, Some(400));

    let _ = fs::remove_dir_all(&dir);
}
