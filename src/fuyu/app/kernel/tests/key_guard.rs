mod fake;
#[path = "key_guard/lifecycle.rs"]
mod lifecycle;
#[path = "key_guard/receipt.rs"]
mod receipt;

use std::{
    fs,
    path::PathBuf,
    sync::{Barrier, atomic::Ordering},
    thread,
    time::Duration,
};

use app_kernel::{
    Brought, KeyError,
    KeyOutcome::{Saved, Unchanged},
    KeySnapshot, News, Patience, Why, same_key,
};
use fake::{World, lock, quiet};
use fuyu_api::{
    Command,
    PluginRuntime::{self, Node, Rust},
    Words,
};
use serde_json::{Value, json};
use tokio::{sync::oneshot, time::timeout};

const A: &str = "@a/keys";
const B: &str = "@b/keys";
const COMMANDS: &str = r#"
commands = [
  { id = "open", title = { zh = "打开", en = "Open" }, key = "Ctrl+K", mac_key = "Cmd+K" },
  { id = "list", title = { zh = "列出", en = "List" } }
]
"#;

fn package(world: &World, plugin: &str, runtime: PluginRuntime, commands: &str) -> PathBuf {
    world.fakes.script(runtime.as_str(), quiet);
    let manifest = format!("runtime = \"{}\"\n{commands}", runtime.as_str());
    let folder = world.package(plugin, "1.0.0", runtime.as_str(), &manifest);
    if runtime == Node {
        world.fakes.node.store(true, Ordering::SeqCst);
        fs::rename(folder.join("plugin.wasm"), folder.join("plugin.mjs")).unwrap();
    }
    folder
}

async fn install(world: &World, plugin: &str, runtime: PluginRuntime, commands: &str) {
    let folder = package(world, plugin, runtime, commands);
    world.kernel.install(folder, false, Patience::User).await.unwrap();
    world.up(plugin).await;
}

async fn running(runtime: PluginRuntime) -> World {
    let world = World::new();
    install(&world, A, runtime, COMMANDS).await;
    lock(&world.news).clear();
    world
}

async fn restart(world: World) -> World {
    let world = world.again().await;
    for plugin in world.kernel.plugins() {
        world.up(&plugin.id).await;
    }
    world
}

fn open(world: &World) -> KeySnapshot {
    world.kernel.key_snapshot(A, "open").unwrap()
}

fn notices(world: &World) -> usize {
    lock(&world.news).iter().filter(|n| matches!(n, News::Commands)).count()
}

fn saved(world: &World) -> Value {
    serde_json::from_slice(&fs::read(world.inside("keys.json")).unwrap()).unwrap()
}

fn write(world: &World, before: &KeySnapshot, key: Option<&str>) -> KeySnapshot {
    let k = &world.kernel;
    let count = notices(world);
    let (outcome, receipt) = k.set_key_if_with_receipt(before, key).unwrap();
    assert_eq!(outcome, Saved);
    let after = receipt.unwrap();
    assert_eq!(after, k.key_snapshot(before.plugin(), &before.command().id).unwrap());
    assert_ne!(&after, before);
    assert_eq!(after.override_key(), key);
    let stored = saved(world);
    let entry = stored["keys"][before.plugin()].get(before.command().id.as_str());
    assert_eq!(entry, key.map(Value::from).as_ref());
    assert_eq!(notices(world), count + 1);
    after
}

#[test]
fn only_equivalent_main_keys_share_a_shortcut() {
    for (name, alias) in [
        ("Enter", "Return"),
        ("Esc", "Escape"),
        ("Delete", "Del"),
        ("Insert", "Ins"),
        ("PageUp", "Page Up"),
        ("PageDown", "Page Down"),
        ("Up", "ArrowUp"),
        ("Down", "ArrowDown"),
        ("Left", "ArrowLeft"),
        ("Right", "ArrowRight"),
        ("PrintScreen", "Print Screen"),
        ("PrintScreen", "PrtSc"),
        ("PrintScreen", "PrtScr"),
        ("PrintScreen", "Snapshot"),
        ("Pause", "PauseBreak"),
        ("F1", "f01"),
        ("F24", "F0024"),
    ] {
        let key = same_key(&format!("Ctrl+Shift+{name}")).unwrap();
        let other = format!(" sHiFt + CONTROL + {alias} ");
        assert_eq!(same_key(&other), Some(key), "{alias}");
    }
    for (left, right) in [
        ("Ctrl+Enter", "Cmd+Return"),
        ("Ctrl+Backspace", "Ctrl+Del"),
        ("Ctrl+Left", "Ctrl+ArrowRight"),
        ("Ctrl+Page Up", "Ctrl+Up"),
        ("Ctrl+Y", "Ctrl+Z"),
        ("Ctrl+Spacebar", "Ctrl+Space"),
        ("Ctrl+F025", "Ctrl+F25"),
        ("Ctrl+V", "Win+V"),
    ] {
        assert_ne!(same_key(left).unwrap(), same_key(right).unwrap(), "{left}");
    }
    assert_eq!(same_key("Command + v").as_deref(), Some("win+v"));
    assert_eq!(same_key("Ctrl++Return"), None);
    assert_eq!(same_key("Enter+Return"), None);
}

async fn alias_pair(first: PluginRuntime) -> World {
    let world = World::new();
    let second = if first == Rust { Node } else { Rust };
    for (plugin, runtime) in [(A, first), (B, second)] {
        let key = if runtime == Rust { "+Enter" } else { "+Return" };
        install(&world, plugin, runtime, &COMMANDS.replace("+K", key)).await;
    }
    world
}

fn only_holder(world: &World, plugin: &str) {
    let listed = world.kernel.commands();
    let held = listed.iter().filter(|row| row.holds_key);
    let owners: Vec<_> = held.map(|row| (&*row.plugin, row.command.id.as_str())).collect();
    assert_eq!(owners, [(plugin, "open")]);
    let snapshots = world.kernel.key_snapshots();
    let held = snapshots.iter().filter(|row| row.holds_key());
    let owners: Vec<_> = held.map(|row| (row.plugin(), row.command().id.as_str())).collect();
    assert_eq!(owners, [(plugin, "open")]);
}

#[tokio::test]
async fn alias_conflicts_follow_the_platform_default_and_release_on_disable() {
    let (enter, return_key, manual) = if cfg!(target_os = "macos") {
        ("Shift+Cmd+Enter", "Shift+Cmd+Return", " command + SHIFT + reTurn ")
    } else {
        ("Shift+Ctrl+Enter", "Shift+Ctrl+Return", " control + SHIFT + reTurn ")
    };
    for first in [Rust, Node] {
        let world = alias_pair(first).await;
        let k = &world.kernel;
        k.set_usual_keys(|key| format!("Shift+{key}"));
        lock(&world.news).clear();
        let a = open(&world);
        let b = k.key_snapshot(B, "open").unwrap();
        let (one, two) = if first == Rust { (enter, return_key) } else { (return_key, enter) };
        assert_eq!(a.plugin_title(), b.plugin_title());
        assert_eq!(a.command().title, b.command().title);
        assert_eq!((a.default_key(), b.default_key()), (Some(one), Some(two)));
        assert_eq!((a.override_key(), b.override_key()), (None, None));
        let listed = k.commands();
        let keys: Vec<_> = listed.iter().filter_map(|row| row.key.as_deref()).collect();
        assert_eq!(keys, [one, two]);
        assert_eq!(b.held_by(), Some(&a.command().title));
        only_holder(&world, A);
        let occupied = |plugin: &str| KeyError::Occupied {
            plugin: plugin.into(),
            command: "open".into(),
        };
        assert_eq!(k.set_key_if(&b, Some(manual)), Err(occupied(A)));
        assert!(!world.inside("keys.json").exists());
        assert_eq!(notices(&world), 0);

        assert_eq!(k.set_key_if(&a, Some("")), Ok(Saved));
        only_holder(&world, B);
        let off = open(&world);
        assert_eq!(off.override_key(), Some(""));
        assert_eq!(off.key(), None);
        assert_eq!(k.set_key_if(&off, None), Err(occupied(B)));
        assert_eq!(saved(&world)["keys"], json!({ (A): { "open": "" } }));
        assert_eq!(notices(&world), 1);

        assert_eq!(k.set_key_if(&b, Some(manual)), Ok(Saved));
        assert_eq!(k.set_key_if(&b, Some(manual)), Ok(Unchanged));
        assert_eq!(k.set_key_if(&b, Some(two)), Err(KeyError::Conflict));
        let picked = k.key_snapshot(B, "open").unwrap();
        assert_eq!((picked.key(), picked.override_key()), (Some(manual), Some(manual)));
        assert_eq!(saved(&world)["keys"][B]["open"], manual);
        assert_eq!(notices(&world), 2);
        assert_eq!(k.set_key_if(&picked, Some(two)), Ok(Saved));
        assert_eq!(saved(&world)["keys"][B]["open"], two);
        assert_eq!(k.set_key_if(&picked, None), Err(KeyError::Conflict));
        assert_eq!(notices(&world), 3);
        assert_eq!(k.set_key_if(&k.key_snapshot(B, "open").unwrap(), None), Ok(Saved));
        assert!(saved(&world)["keys"].get(B).is_none());
        only_holder(&world, B);
        assert_eq!(notices(&world), 4);
    }
}

#[tokio::test]
async fn an_old_alias_yields_to_an_explicit_choice_even_after_reloading() {
    let (old, standard) = if cfg!(target_os = "macos") {
        ("win+return", "win+enter")
    } else {
        ("ctrl+return", "ctrl+enter")
    };
    let world = alias_pair(Node).await;
    let mut stored = json!({
        "keys": { "@other/keys": { "open": " Control + Esc " } },
        "chosen": { (old): [B, "open"], "win+v": ["@other/keys", "paste"] },
        "moved": ["@other/keys open"],
        "future": { "flag": true }
    });
    fs::write(world.inside("keys.json"), stored.to_string()).unwrap();
    let world = restart(world).await;
    lock(&world.news).clear();
    only_holder(&world, B);
    let previous = world.kernel.key_snapshot(B, "open").unwrap();
    assert_eq!(saved(&world), stored);
    assert_eq!(notices(&world), 0);
    world.kernel.prefer_key(A, "open").unwrap();
    assert_eq!(
        world.kernel.set_key_if(&previous, previous.default_key()),
        Err(KeyError::Occupied { plugin: A.into(), command: "open".into() })
    );
    stored["chosen"][standard] = json!([A, "open"]);
    assert_eq!(saved(&world), stored);
    only_holder(&world, A);
    assert_eq!(notices(&world), 1);

    let world = restart(world).await;
    only_holder(&world, A);
    lock(&world.news).clear();
    world.kernel.prefer_key(B, "open").unwrap();
    stored["chosen"][standard] = json!([B, "open"]);
    assert_eq!(saved(&world), stored);
    assert_eq!(notices(&world), 1);
    let world = restart(world).await;
    only_holder(&world, B);
}

#[tokio::test]
async fn merged_choices_fall_back_to_the_first_live_alias_then_the_first_command() {
    let world = alias_pair(Rust).await;
    let mut stored = json!({
        "keys": { (A): { "open": "Snapshot" }, (B): { "open": "Print Screen" } },
        "chosen": {
            "snapshot": [A, "open"],
            "print screen": [B, "open"],
            "printscreen": [A, "list"]
        }
    });
    fs::write(world.inside("keys.json"), stored.to_string()).unwrap();
    let world = restart(world).await;
    let k = &world.kernel;
    let mut host = Command::new("open".into(), Words::default());
    host.key = Some("PrtSc".into());
    k.set_own_commands("host", vec![host]);
    lock(&world.news).clear();
    only_holder(&world, B);
    k.prefer_key(A, "open").unwrap();
    stored["chosen"]["printscreen"] = json!([A, "open"]);
    assert_eq!(saved(&world), stored);
    only_holder(&world, A);
    assert_eq!(k.set_key_if(&open(&world), Some("")), Ok(Saved));
    only_holder(&world, B);
    let b = k.key_snapshot(B, "open").unwrap();
    assert_eq!(k.set_key_if(&b, Some("")), Ok(Saved));
    let listed = k.commands();
    let held = listed.iter().filter(|row| row.holds_key);
    assert_eq!(held.map(|row| &*row.plugin).collect::<Vec<_>>(), ["host"]);
    assert!(k.key_snapshots().iter().all(|row| !row.holds_key()));
    assert_eq!(saved(&world)["chosen"], stored["chosen"]);
    assert_eq!(notices(&world), 3);
}

#[tokio::test]
async fn the_declaration_platform_default_and_exact_override_remain_distinct() {
    for runtime in [Rust, Node] {
        let world = running(runtime).await;
        let k = &world.kernel;
        let original = open(&world);
        let usual = if cfg!(target_os = "macos") { "Cmd+K" } else { "Ctrl+K" };
        assert_eq!(original.runtime(), runtime);
        assert_eq!(original.plugin(), A);
        assert_eq!(original.plugin_title().en, "A");
        assert_eq!(original.command().key.as_deref(), Some("Ctrl+K"));
        assert_eq!(original.command().mac_key.as_deref(), Some("Cmd+K"));
        assert_eq!(original.default_key(), Some(usual));
        assert_eq!(original.override_key(), None);
        assert_eq!(original.key(), Some(usual));
        assert!(original.holds_key());
        assert_eq!(k.set_key_if(&original, None), Ok(Unchanged));
        assert!(!world.inside("keys.json").exists());
        assert_eq!(notices(&world), 0);

        let explicit = write(&world, &original, Some(usual));
        assert_eq!(explicit.override_key(), Some(usual));
        assert_eq!(explicit.key(), original.key());
        assert_eq!(k.set_key_if(&original, None), Err(KeyError::Conflict));
        let disabled = write(&world, &explicit, Some(""));
        assert_eq!(disabled.key(), None);
        assert!(!disabled.holds_key());
        assert_eq!(disabled.override_key(), Some(""));
        assert_eq!(saved(&world)["keys"][A]["open"], "");
        assert_eq!(k.set_key_if(&disabled, Some("")), Ok(Unchanged));
        let restored = write(&world, &disabled, None);
        assert_eq!(restored.key(), Some(usual));
        assert!(restored.holds_key());
        assert_ne!(restored, original);
        assert!(saved(&world)["keys"].get(A).is_none());
        assert_eq!(notices(&world), 3);

        let plain = k.key_snapshot(A, "list").unwrap();
        assert_eq!(plain.default_key(), None);
        let off = write(&world, &plain, Some(""));
        assert_eq!(plain.key(), off.key());
        assert_eq!(off.override_key(), Some(""));
        assert_eq!(k.set_key_if(&plain, Some("F8")), Err(KeyError::Conflict));
        let empty = write(&world, &off, None);
        assert_eq!(empty.key(), None);
        assert_ne!(plain, empty);
        assert_eq!(notices(&world), 5);
    }
}

#[tokio::test]
async fn only_the_default_is_moved_and_a_changed_default_requires_a_new_read() {
    for runtime in [Rust, Node] {
        let world = running(runtime).await;
        let k = &world.kernel;
        let initial = open(&world);
        k.set_usual_keys(|key| format!("Alt+{key}"));
        let moved = open(&world);
        let expected = if cfg!(target_os = "macos") { "Alt+Cmd+K" } else { "Alt+Ctrl+K" };
        assert_eq!(moved.default_key(), Some(expected));
        assert_eq!(moved.key(), Some(expected));
        assert_eq!(k.set_key_if(&initial, Some("F8")), Err(KeyError::Conflict));
        assert_eq!(k.set_key_if(&moved, Some("Cmd+F8")), Ok(Saved));
        let explicit = open(&world);
        assert_eq!(explicit.key(), Some("Cmd+F8"));
        assert_eq!(explicit.override_key(), Some("Cmd+F8"));
        assert_eq!(explicit.default_key(), Some(expected));
        assert_eq!(k.set_key_if(&explicit, None), Ok(Saved));
        assert_eq!(open(&world).key(), Some(expected));
    }
}

#[tokio::test]
async fn a_second_window_can_agree_but_cannot_replay_an_old_edit_even_after_a_round_trip() {
    for runtime in [Rust, Node] {
        let world = running(runtime).await;
        let k = &world.kernel;
        let first = k.key_snapshots().remove(0);
        let second = open(&world);
        assert_eq!(first, second);
        assert_eq!(k.set_key_if(&first, Some("F7")), Ok(Saved));
        assert_eq!(k.set_key_if(&second, Some("F7")), Ok(Unchanged));
        assert_eq!(k.set_key_if(&second, Some("F8")), Err(KeyError::Conflict));
        assert_eq!(notices(&world), 1);
        let next = open(&world);
        assert_eq!(k.set_key_if(&next, Some("F9")), Ok(Saved));
        assert_eq!(k.set_key_if(&first, Some("F7")), Err(KeyError::Conflict));
        assert_eq!(saved(&world)["keys"][A]["open"], "F9");
        assert_eq!(k.set_key_if(&open(&world), None), Ok(Saved));
        assert_eq!(k.set_key_if(&first, Some("F7")), Err(KeyError::Conflict));
        assert_eq!(k.set_key_if(&second, Some("F8")), Err(KeyError::Conflict));
        assert_eq!(notices(&world), 3);
        let fresh = open(&world);
        k.set_key(A, "open", Some("")).unwrap();
        k.set_key(A, "open", None).unwrap();
        assert_eq!(k.set_key_if(&fresh, Some("F8")), Err(KeyError::Conflict));
        assert_eq!(open(&world).override_key(), None);
        k.set_key(A, "open", Some("Ctrl+F7")).unwrap();
        let before = open(&world);
        k.set_key(A, "open", Some("Control + F7")).unwrap();
        assert_eq!(k.set_key_if(&before, None), Err(KeyError::Conflict));
        assert_eq!(open(&world).override_key(), Some("Control + F7"));
    }
}

#[tokio::test]
async fn simultaneous_writes_to_one_command_have_one_winner_and_one_notification() {
    for runtime in [Rust, Node] {
        let world = running(runtime).await;
        let k = &world.kernel;
        let left = open(&world);
        let right = open(&world);
        let start = Barrier::new(2);
        let (a, b) = thread::scope(|scope| {
            let one = scope.spawn(|| {
                start.wait();
                k.set_key_if(&left, Some("F7"))
            });
            start.wait();
            let two = k.set_key_if(&right, Some("F8"));
            (one.join().unwrap(), two)
        });
        let winner = match (a, b) {
            (Ok(Saved), Err(KeyError::Conflict)) => "F7",
            (Err(KeyError::Conflict), Ok(Saved)) => "F8",
            results => panic!("unexpected results {results:?}"),
        };
        assert_eq!(open(&world).override_key(), Some(winner));
        assert_eq!(saved(&world)["keys"][A]["open"], winner);
        assert_eq!(notices(&world), 1);
    }
}

#[tokio::test]
async fn identical_installs_replacements_and_changes_of_runtime_cannot_inherit_an_edit() {
    for (runtime, other) in [(Rust, Node), (Node, Rust)] {
        let world = running(runtime).await;
        let k = &world.kernel;
        let first = open(&world);
        install(&world, A, runtime, COMMANDS).await;
        assert_eq!(k.set_key_if(&first, Some("F7")), Err(KeyError::Conflict));
        assert_eq!(k.set_key_if(&first, None), Err(KeyError::Conflict));
        let second = open(&world);
        k.uninstall(A, true).await.unwrap();
        assert_eq!(k.set_key_if(&second, Some("F7")), Err(KeyError::Unavailable));
        install(&world, A, runtime, COMMANDS).await;
        assert_eq!(k.set_key_if(&second, Some("F7")), Err(KeyError::Conflict));
        let third = open(&world);
        install(&world, A, other, COMMANDS).await;
        assert_eq!(open(&world).runtime(), other);
        assert_eq!(k.set_key_if(&third, Some("F7")), Err(KeyError::Conflict));
        let fourth = open(&world);
        install(&world, A, other, &COMMANDS.replace("Open", "Expand")).await;
        assert_eq!(open(&world).command().title.en, "Expand");
        assert_eq!(k.set_key_if(&fourth, Some("F7")), Err(KeyError::Conflict));
        let last = open(&world);
        install(&world, A, other, "").await;
        assert_eq!(k.key_snapshot(A, "open"), Err(KeyError::Unavailable));
        assert_eq!(k.set_key_if(&last, Some("F7")), Err(KeyError::Unavailable));
        assert!(!world.inside("keys.json").exists());
    }
}

#[tokio::test]
async fn even_the_same_files_need_a_live_owner_matching_the_roster() {
    for runtime in [Rust, Node] {
        let world = running(runtime).await;
        let old = open(&world);
        let world = restart(world).await;
        let current = open(&world);
        assert_eq!(old.command(), current.command());
        assert_eq!(world.kernel.set_key_if(&old, Some("F7")), Err(KeyError::Conflict));
        let path = world.inside("roster.json");
        let mut roster: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        roster["plugins"][A]["version"] = json!("2.0.0");
        fs::write(path, roster.to_string()).unwrap();
        let world = restart(world).await;
        let k = &world.kernel;
        assert!(k.key_snapshots().is_empty());
        assert_eq!(k.key_snapshot(A, "open"), Err(KeyError::Unavailable));
        assert_eq!(k.set_key_if(&current, Some("F7")), Err(KeyError::Unavailable));
        assert!(!world.inside("keys.json").exists());
    }
}

#[tokio::test]
async fn other_commands_and_imported_keys_do_not_overwrite_each_other_or_unknown_data() {
    for (runtime, other) in [(Rust, Node), (Node, Rust)] {
        let world = running(runtime).await;
        install(&world, B, other, COMMANDS).await;
        let extra = json!({
            "keys": { "@absent/one": { "open": "F4" }, "@absent/empty": {} },
            "chosen": { "f4": ["@absent/one", "open"] },
            "future": { "data": [1, 2] }
        });
        fs::write(world.inside("keys.json"), extra.to_string()).unwrap();
        let world = restart(world).await;
        let k = &world.kernel;
        let first = open(&world);
        let list = k.key_snapshot(A, "list").unwrap();
        let second = k.key_snapshot(B, "open").unwrap();
        let import = Brought { plugin: A, command: "list", key: Some("F6".into()) };
        assert_eq!(k.bring_keys(&[import]).unwrap(), 1);
        assert_eq!(k.set_key_if(&list, Some("F5")), Err(KeyError::Conflict));
        assert_eq!(k.set_key_if(&second, Some("F7")), Ok(Saved));
        assert_eq!(k.set_key_if(&first, Some("F8")), Ok(Saved));
        let written = saved(&world);
        assert_eq!(written["keys"][A], json!({"open": "F8", "list": "F6"}));
        assert_eq!(written["keys"][B], json!({"open": "F7"}));
        assert_eq!(written["keys"]["@absent/one"], extra["keys"]["@absent/one"]);
        assert_eq!(written["keys"]["@absent/empty"], json!({}));
        assert_eq!(written["chosen"], extra["chosen"]);
        assert_eq!(written["future"], extra["future"]);
        let world = restart(world).await;
        assert!(world.kernel.key_brought(A, "list"));
        assert_eq!(open(&world).override_key(), Some("F8"));
        assert_eq!(world.kernel.key_snapshot(B, "open").unwrap().override_key(), Some("F7"));
    }
}

#[tokio::test]
async fn a_preference_or_an_occupied_alias_is_never_taken_over_by_an_edit_or_a_reset() {
    for (runtime, other) in [(Rust, Node), (Node, Rust)] {
        let world = running(runtime).await;
        install(&world, B, other, &COMMANDS.replace("Open", "Other")).await;
        let k = &world.kernel;
        let a = open(&world);
        assert!(a.holds_key());
        assert_eq!(k.key_snapshot(B, "open").unwrap().held_by().unwrap().en, "Open");
        k.prefer_key(B, "open").unwrap();
        assert!(k.key_snapshot(B, "open").unwrap().holds_key());
        assert_eq!(open(&world).held_by().unwrap().en, "Other");
        let moved = write(&world, &a, Some("F8"));
        assert!(moved.holds_key());
        assert_eq!(moved.held_by(), None);
        let occupied = KeyError::Occupied { plugin: B.into(), command: "open".into() };
        let alias = if cfg!(target_os = "macos") { "Command + k" } else { "control + k" };
        let before = saved(&world);
        lock(&world.news).clear();
        assert_eq!(k.set_key_if(&moved, Some(alias)), Err(occupied.clone()));
        assert_eq!(k.set_key_if_with_receipt(&moved, None), Err(occupied));
        assert_eq!(notices(&world), 0);
        assert_eq!(open(&world), moved);
        assert_eq!(saved(&world), before);
        assert_eq!(k.set_key_if(&k.key_snapshot(B, "open").unwrap(), Some("")), Ok(Saved));
        assert_eq!(k.set_key_if(&moved, None), Ok(Saved));
        assert!(open(&world).holds_key());
        assert_eq!(saved(&world)["chosen"], before["chosen"]);
    }
}

#[tokio::test]
async fn builtins_and_inactive_or_ambiguous_rows_have_no_plugin_edit_handle() {
    for runtime in [Rust, Node] {
        let world = running(runtime).await;
        let k = &world.kernel;
        let before = open(&world);
        let mut own = Command::new("open".into(), Words::default());
        own.key = Some("Ctrl+Alt+P".into());
        k.set_own_commands("host", vec![own.clone()]);
        assert_eq!(k.key_snapshot("host", "open"), Err(KeyError::Unavailable));
        assert_eq!(k.key_snapshot(A, "missing"), Err(KeyError::Unavailable));
        let all = k.key_snapshots();
        assert_eq!(all.len(), 2);
        assert!(all.iter().all(|one| one.plugin() == A));
        assert_eq!(all[0], before);
        assert_eq!(all[1].command().id, "list");
        assert_eq!(
            k.set_key_if(&before, Some("option+control+p")),
            Err(KeyError::Occupied { plugin: "host".into(), command: "open".into() })
        );
        k.set_own_commands(A, vec![own]);
        assert_eq!(k.key_snapshot(A, "open"), Err(KeyError::Unavailable));
        assert_eq!(k.set_key_if(&before, Some("F9")), Err(KeyError::Unavailable));
        k.set_own_commands("host", Vec::new());
        k.turn_off(A, Why::User).await.unwrap();
        assert!(k.key_snapshots().is_empty());
        assert_eq!(k.set_key_if(&before, Some("F9")), Err(KeyError::Unavailable));
        assert!(!world.inside("keys.json").exists());
    }
}

#[tokio::test]
async fn validation_backup_and_save_errors_leave_the_snapshot_and_notifications_untouched() {
    for runtime in [Rust, Node] {
        let world = running(runtime).await;
        let k = &world.kernel;
        let initial = open(&world);
        for invalid in ["Ctrl", "Ctrl++", "X+Y", " "] {
            assert_eq!(k.set_key_if(&initial, Some(invalid)), Err(KeyError::Invalid));
        }
        let backup = k.prepare_backup().await.unwrap().unwrap();
        assert_eq!(k.set_key_if(&initial, Some("F5")), Err(KeyError::Busy));
        drop(backup);
        let path = world.inside("keys.json");
        fs::create_dir(&path).unwrap();
        assert_eq!(k.set_key_if(&initial, Some("F5")), Err(KeyError::SaveFailed));
        assert_eq!(k.set_key_if_with_receipt(&initial, Some("F5")), Err(KeyError::SaveFailed));
        assert_eq!(initial, open(&world));
        assert_eq!(notices(&world), 0);
        fs::remove_dir(&path).unwrap();
        write(&world, &initial, Some("F5"));
        assert_eq!(notices(&world), 1);
        assert_eq!(saved(&world)["keys"][A]["open"], "F5");
    }
}

#[tokio::test]
async fn updating_one_plugin_does_not_hold_up_another_plugins_keys() {
    for (runtime, other) in [(Rust, Node), (Node, Rust)] {
        let world = World::new();
        let (entered, waiting) = oneshot::channel();
        let (release, ready) = oneshot::channel();
        *lock(&world.fakes.leaving) = Some(Box::pin(async move {
            entered.send(()).unwrap();
            ready.await.unwrap();
        }));
        install(&world, A, runtime, COMMANDS).await;
        install(&world, B, other, COMMANDS).await;
        let k = &world.kernel;
        lock(&world.news).clear();
        let a = write(&world, &open(&world), Some("F8"));
        let b = k.key_snapshot(B, "open").unwrap();
        let folder = package(&world, A, runtime, COMMANDS);
        let update = k.install(folder, false, Patience::User);
        let during = async {
            waiting.await.unwrap();
            assert_eq!(k.key_snapshot(A, "open"), Err(KeyError::Busy));
            assert_eq!(k.set_key_if(&a, Some("F8")), Err(KeyError::Busy));
            assert_eq!(k.set_key_if_with_receipt(&a, None), Err(KeyError::Busy));
            assert_eq!(notices(&world), 1);
            write(&world, &b, Some("F9"));
            release.send(()).unwrap();
        };
        timeout(Duration::from_secs(10), async { tokio::join!(update, during) })
            .await.unwrap().0.unwrap();
        lock(&world.news).clear();
        assert_eq!(k.set_key_if(&a, Some("F8")), Err(KeyError::Conflict));
        assert_eq!(k.set_key_if_with_receipt(&a, None), Err(KeyError::Conflict));
        let replacement = open(&world);
        assert_eq!(a.override_key(), replacement.override_key());
        assert_ne!(a, replacement);
        assert_eq!(saved(&world)["keys"], json!({ (A): { "open": "F8" }, (B): { "open": "F9" } }));
        assert_eq!(k.key_snapshot(B, "open").unwrap().override_key(), Some("F9"));
        assert_eq!(notices(&world), 0);
    }
}
