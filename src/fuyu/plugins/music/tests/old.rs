mod common;

use common::{NOW, World, session};
use fuyu_plugin::fake::Fake;
use music::Music;
use serde_json::{Value, json};

const HOME: &str = "C:/old";
const CUSTOM: &str = "C:/old/media-custom-players.json";
const NOTICES: &str = "C:/old/plugins-v3/data/@fuyu/now-playing/config.json";
const PLUGINS: &str = "C:/old/plugins-v3/plugins.yml";
const DAY: u64 = 24 * 60 * 60 * 1_000;

fn upgraded(fill: impl FnOnce(&World)) -> (World, Fake<Music>) {
    let world = World::default();
    world.legacy.set_home("C:\\old\\");
    fill(&world);
    let fake = world.builder().start();
    (world, fake)
}

fn carried(world: &World) -> Value {
    json!(world.legacy.carried())
}

fn apps(state: &Value) -> Vec<&str> {
    state["book"].as_array().into_iter().flatten().filter_map(|entry| entry["app"].as_str()).collect()
}

#[test]
fn the_order_the_added_players_and_the_last_one_come_along() {
    let (_, mut fake) = upgraded(|world| {
        let order = json!([
            { "id": "Spotify.exe", "label": "Spotify", "lastSeen": NOW - DAY },
            { "id": "gone.exe", "label": "Gone", "lastSeen": NOW - 61 * DAY },
            { "id": "SPOTIFY.EXE", "label": "again", "lastSeen": NOW },
            { "id": "", "label": "none" },
            { "label": "no id" },
            7,
            { "id": "cloudmusic.exe", "label": "NetEase", "lastSeen": NOW + DAY },
            { "id": "later.exe", "label": "no time" },
        ]);
        world.legacy.put("fuyu-music-sources", &order.to_string());
        world.legacy.put("fuyu-music-last-played", "cloudmusic.exe");
        let added = json!([{ "id": "C:\\Apps\\XtPlayer.exe", "label": " My player " }, { "id": "xtplayer.exe", "label": "twice" }, { "id": "bare.exe", "label": "" }, { "id": "  " }, null]);
        world.fs.put(CUSTOM, added.to_string());
    });
    let state = fake.stop();
    assert_eq!(apps(&state), ["spotify.exe", "cloudmusic.exe", "later.exe", "xtplayer.exe", "bare.exe"]);
    assert_eq!(state["book"][0]["seen_ms"], json!(NOW - DAY));
    assert_eq!(state["book"][1]["seen_ms"], json!(NOW), "a time to come is not believed");
    assert_eq!(state["custom"], json!([{ "id": "xtplayer.exe", "name": "My player" }, { "id": "bare.exe", "name": "Bare" }]));
    assert_eq!(state["last"], json!({ "id": "cloudmusic.exe", "app": "cloudmusic.exe" }));
    assert_eq!(state["imported"], json!(true));
}

#[test]
fn the_old_order_decides_who_is_shown() {
    let (world, mut fake) = upgraded(|world| {
        let order = json!([{ "id": "b.exe", "label": "B", "lastSeen": NOW }, { "id": "a.exe", "label": "A", "lastSeen": NOW }]);
        world.legacy.put("fuyu-music-sources", &order.to_string());
    });
    world.play(&mut fake, vec![session("a.exe", "Rain", true), session("b.exe", "Snow", true)]);
    assert_eq!(common::title(&fake).as_deref(), Some("Snow"));
}

#[test]
fn the_switches_come_from_both_places() {
    let (world, _) = upgraded(|world| {
        let island = json!({ "musicEnabled": false, "musicWheelReverse": true, "autoTuckHoldMusic": true, "lyricsEnabled": true });
        world.legacy.put("fuyu-settings", &island.to_string());
        let notices = json!({
            "version": 3, "autoNotify": true, "durationSec": 10, "content": "title", "showControls": false, "lastOnly": false,
            "skipFrontmost": true, "browsers": true, "appMode": "some", "apps": [" Spotify.exe ", "", 7], "seenApps": ["x"],
        });
        world.fs.put(NOTICES, format!("\u{feff}{notices}"));
    });
    let wanted = json!({
        "musicEnabled": false, "musicWheelReverse": true, "autoTuckHoldMusic": true, "autoNotify": true, "durationSec": 10, "content": "title",
        "showControls": false, "lastOnly": false, "skipFrontmost": true, "browsers": true, "appMode": "some", "apps": ["Spotify.exe"],
    });
    assert_eq!(carried(&world), wanted);
}

#[test]
fn early_versions_had_other_defaults() {
    let from = |notices: Value| {
        let (world, _) = upgraded(|world| world.fs.put(NOTICES, notices.to_string()));
        carried(&world)
    };
    assert_eq!(from(json!({ "durationSec": 6, "skipFrontmost": true, "browsers": false })), json!({ "browsers": false }));
    assert_eq!(from(json!({ "version": 2, "durationSec": 6, "skipFrontmost": true })), json!({ "durationSec": 6 }));
    assert_eq!(from(json!({ "version": 3, "durationSec": 7, "content": "all", "appMode": "none", "apps": "x", "lastOnly": 1 })), json!({}));
}

#[test]
fn notices_that_were_turned_off_stay_off() {
    let from = |plugins: &str| {
        let (world, _) = upgraded(|world| {
            world.fs.put(PLUGINS, plugins.to_owned());
            world.fs.put(NOTICES, json!({ "version": 3, "autoNotify": true }).to_string());
        });
        carried(&world)["autoNotify"].as_bool()
    };
    let off = "# mine\n- id: weather\n  disabled: false\n- id: \"@fuyu/now-playing\"\n  source: market\n  disabled: true # quiet\n- id: other\n";
    assert_eq!(from(off), Some(false));
    assert_eq!(from(&off.replace('\n', "\r\n")), Some(false));
    assert_eq!(from("- id: '@fuyu/now-playing'\n  disabled: True"), Some(false));
    assert_eq!(from("- id: '@fuyu/now-playing'\n  config:\n    disabled: true\n"), Some(true));
    assert_eq!(from("- id: other\n  disabled: true\n- id: '@fuyu/now-playing'\n- id: more\n  disabled: true\n"), Some(true));
}

#[test]
fn it_is_read_once_and_what_is_here_stays() {
    let world = World::default();
    world.legacy.set_home(HOME);
    world.legacy.put("fuyu-music-sources", &json!([{ "id": "old.exe", "label": "Old", "lastSeen": NOW }]).to_string());
    world.legacy.put("fuyu-music-last-played", "old.exe");
    world.fs.put(CUSTOM, json!([{ "id": "mine.exe", "label": "Old name" }]).to_string());
    let state = json!({
        "book": [{ "app": "mine.exe", "file": "mine.exe", "seen_ms": NOW }],
        "custom": [{ "id": "mine.exe", "name": "Mine" }],
        "last": { "id": "mine.exe", "app": "mine.exe" },
    });
    let state = world.builder().state(state).start().stop();
    assert_eq!(apps(&state), ["old.exe", "mine.exe"]);
    assert_eq!(state["custom"], json!([{ "id": "mine.exe", "name": "Mine" }]));
    assert_eq!(state["last"]["id"], "mine.exe");
    world.legacy.put("fuyu-music-sources", &json!([{ "id": "new.exe", "label": "New", "lastSeen": NOW }]).to_string());
    let mut fake = world.builder().state(state).start();
    assert!(fake.calls().iter().all(|call| call.service != "legacy/v1"));
    assert_eq!(apps(&fake.stop()), ["old.exe", "mine.exe"]);
}

#[test]
fn nothing_there_or_broken_files_do_no_harm() {
    let world = World::default();
    let state = world.builder().start().stop();
    assert_eq!(state.get("imported"), None, "an old version may still come");
    let (world, mut fake) = upgraded(|world| {
        world.legacy.put("fuyu-settings", "[1");
        world.legacy.put("fuyu-music-sources", "{\"id\":1}");
        world.legacy.put("fuyu-music-last-played", " ");
        world.fs.put(CUSTOM, "not json");
        world.fs.put(NOTICES, " ".repeat((1 << 20) + 1));
    });
    assert_eq!(carried(&world), json!({}));
    let state = fake.stop();
    assert_eq!((apps(&state).len(), &state["last"], &state["imported"]), (0, &Value::Null, &json!(true)));
}

#[test]
fn an_unfinished_answer_is_asked_for_again_next_time() {
    let (world, mut fake) = upgraded(|world| {
        world.legacy.put("fuyu-music-last-played", "old.exe");
        world.legacy.set_incomplete(true);
    });
    let state = fake.stop();
    assert_eq!((state.get("imported"), &state["last"]), (None, &Value::Null));
    world.legacy.set_incomplete(false);
    let state = world.builder().state(state).start().stop();
    assert_eq!(state["last"]["id"], "old.exe");
}

#[test]
fn a_thousand_old_players_are_cut() {
    let (_, mut fake) = upgraded(|world| {
        let many: Vec<Value> = (0..1_000).map(|n| json!({ "id": format!("p{n}.exe"), "label": "x", "lastSeen": NOW })).collect();
        world.legacy.put("fuyu-music-sources", &json!(many).to_string());
        world.fs.put(CUSTOM, json!(many).to_string());
    });
    let state = fake.stop();
    assert_eq!((apps(&state).len(), state["custom"].as_array().map(Vec::len)), (200, Some(200)));
}
