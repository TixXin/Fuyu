use std::sync::{Arc, atomic::{AtomicUsize, Ordering}};

use app_kernel::Preferences;
use app_kit::form::Value::{Flag, Many, Number, Text};
use serde_json::json;

use super::*;
use crate::{island, tests::source::offer};

fn setup(initial: Value) -> (tempfile::TempDir, Preferences, Desk) {
    let home = tempfile::tempdir().unwrap();
    let kept = Preferences::open(home.path().join("settings.json")).0;
    kept.set(ISLAND, &initial).unwrap();
    let desk = Desk::new(kept.clone());
    (home, kept, desk)
}

fn plan(desk: &Desk, path: &str, input: Input) -> Result<IslandEdit, IslandError> {
    let snapshot = desk.island_snapshot();
    let mut next = snapshot.shown.clone();
    let key = format!("island/{path}");
    let rust = offer("rust#page");
    let mut node = offer("node/more#page.1/a");
    node.title.clone_from(&rust.title);
    let facts = Facts {
        pages: vec![rust, node],
        bar: vec![offer("node/more#bar.1/a"), offer("rust#bar")],
        ..Facts::default()
    };
    assert!(island::store(&mut next, &facts, &key, &input));
    let wings = desk.wings().0;
    let sides = [wings.left.on, wings.right.on];
    IslandEdit::plan(&snapshot.raw?, &snapshot.shown, &mut next, &facts, &key, &input, sides)
}

#[test]
fn delay_keeps_a_new_order_sizes_tray_state_missing_keys_and_unknown_values() {
    let initial = json!({"open_delay_ms":25,"bar_items":[
        {"id":"rust#bar","zone":"left"},{"id":"node/more#bar.1/a","zone":"right","extra":7}
    ]});
    let (home, kept, desk) = setup(initial.clone());
    let delay = plan(&desk, "open_delay_ms", Number(500.0)).unwrap();
    let mut latest = initial;
    latest["bar_items"].as_array_mut().unwrap().reverse();
    latest["page_sizes"] = json!({"node/more#page.1/a":{"width":840,"height":418,"extra":true}});
    latest["scenes"] = json!({"quiet_in_fullscreen":false,"extra":{}});
    latest["wishes"] = json!({"order":["other/plugin"],"future":1});
    latest["future"] = json!(null);
    latest["panel"] = json!({"width":-6,"height":"bad"});
    kept.set(ISLAND, &latest).unwrap();
    assert_eq!(desk.edit_island(&delay), Ok(None));
    latest["open_delay_ms"] = json!(500.0);
    let disk = Preferences::open(home.path().join("settings.json")).0;
    assert_eq!(disk.get::<Value>(ISLAND).unwrap(), Some(latest.clone()));
    let clear = plan(&desk, "open_delay_ms", Number(0.0)).unwrap();
    assert_eq!(desk.edit_island(&clear), Ok(None));
    latest.as_object_mut().unwrap().remove("open_delay_ms");
    assert_eq!(raw(&desk), Ok(latest));
}

#[test]
fn standard_row_only_touches_its_leaf_even_when_another_value_was_mended() {
    let original = json!({"tuck":{"style":"edge","lip_width":3,"idle_seconds":-42,"future":2},
        "scenes":{"apps":null},"gestures":{"double_click":"command:node/p:run","wheel_up":"future"},
        "panel":{"width":777,"height":"bad","future":true},"bar_height":60});
    let (_home, kept, desk) = setup(original.clone());
    let width = plan(&desk, "panel.width", Number(910.0)).unwrap();
    let mut latest = original;
    latest["tuck"]["style"] = json!("line");
    latest["scenes"]["quiet_in_fullscreen"] = json!(true);
    kept.set(ISLAND, &latest).unwrap();
    assert_eq!(desk.edit_island(&width), Ok(None));
    latest["panel"]["width"] = json!(910.0);
    assert_eq!(raw(&desk), Ok(latest.clone()));
    for (path, input) in [
        ("tuck.narrow", Flag(false)), ("panel.height", Number(450.0)),
        ("bar_height", Number(40.0)), ("gestures.wheel_up", Text("toggle-expand".into())),
        ("scenes.apps", Many(vec!["more.exe".into()])),
    ] {
        assert!(matches!(plan(&desk, path, input), Err(Invalid)));
    }
    assert_eq!(raw(&desk), Ok(latest));
}

#[test]
fn same_key_dependencies_and_missing_versus_explicit_defaults_are_checked() {
    let (_home, kept, desk) = setup(json!({}));
    let delay = plan(&desk, "open_delay_ms", Number(500.0)).unwrap();
    let name = plan(&desk, "shows_name", Flag(true)).unwrap();
    let corner = plan(&desk, "corner_radius", Number(4.0)).unwrap();
    let latest = json!({"trigger":"preview","shows_text":false,"corner_radius":24});
    kept.set(ISLAND, &latest).unwrap();
    for edit in [delay, name, corner] {
        assert_eq!(desk.edit_island(&edit), Err(Conflict));
    }
    assert_eq!(raw(&desk), Ok(latest));
    let delay = plan(&desk, "open_delay_ms", Number(500.0)).unwrap();
    kept.set(ISLAND, &json!({"trigger":"preview","open_delay_ms":200})).unwrap();
    assert_eq!(desk.edit_island(&delay), Err(Conflict));
    assert_eq!(raw(&desk).unwrap()["open_delay_ms"], 200);
}

#[test]
fn rules_follow_processes_across_reorders_and_keep_other_attributes() {
    let mut latest = json!({"scenes":{"apps":[
        {"process":"C:\\Games\\game.foo.exe","action":"tuck","future":1},
        {"process":"other","action":"both"}
    ]}});
    let (_home, kept, desk) = setup(latest.clone());
    let action = plan(&desk, "scenes.apps.action.game.foo.exe", Text("quiet".into())).unwrap();
    let filled = plan(&desk, "scenes.apps.filled.game.foo.exe", Flag(true)).unwrap();
    latest["scenes"]["apps"][1]["action"] = json!("quiet");
    latest["scenes"]["apps"][0]["future"] = json!({"new":true});
    latest["scenes"]["apps"][0]["only_when_filled"] = json!(false);
    latest["scenes"]["apps"].as_array_mut().unwrap().reverse();
    kept.set(ISLAND, &latest).unwrap();
    assert_eq!(desk.edit_island(&action), Ok(None));
    latest["scenes"]["apps"][1]["action"] = json!("quiet");
    assert_eq!(desk.edit_island(&filled), Err(Conflict));
    assert_eq!(raw(&desk), Ok(latest));
}

#[test]
fn list_changes_retain_raw_entries_and_refuse_ambiguous_removals() {
    let mut latest = json!({"scenes":{"apps":[{"process":"Game.exe","custom":true}],
        "never_fullscreen":[{"process":"other","name":"Old","extra":1}]}});
    let (_home, kept, desk) = setup(latest.clone());
    let add = plan(&desk, "scenes.apps", Many(vec!["Game.exe".into(), "player".into()])).unwrap();
    let except = plan(&desk, "scenes.never_fullscreen", Many(vec![])).unwrap();
    latest["scenes"]["apps"][0]["action"] = json!("tuck");
    kept.set(ISLAND, &latest).unwrap();
    assert_eq!(desk.edit_island(&add), Ok(None));
    assert_eq!(desk.edit_island(&except), Err(Conflict));
    let saved = raw(&desk).unwrap();
    assert_eq!(saved["scenes"]["apps"][0], latest["scenes"]["apps"][0]);
    assert_eq!(saved["scenes"]["never_fullscreen"], latest["scenes"]["never_fullscreen"]);
    let remove = plan(&desk, "scenes.apps", Many(vec!["Game.exe".into()])).unwrap();
    let mut changed = saved;
    changed["scenes"]["apps"].as_array_mut().unwrap().reverse();
    kept.set(ISLAND, &changed).unwrap();
    assert_eq!(desk.edit_island(&remove), Err(Conflict));
    assert_eq!(raw(&desk), Ok(changed));
}

#[test]
fn literal_page_keys_merge_with_other_pages_and_follow_global_removes_one_override() {
    let mut latest = json!({"layout":{"docks":{"rust#page":"left"},"future":7},
        "collapse_by_page":{"rust#page":"manual","node/more#page.1/a":"outside"}});
    let (_home, kept, desk) = setup(latest.clone());
    let close = plan(&desk, "collapse_by_page.node/more#page.1/a", Text("".into())).unwrap();
    let dock = plan(&desk, "wing_page/node/more#page.1/a", Text("right".into())).unwrap();
    latest["layout"]["docks"]["rust#page"] = json!("right");
    latest["collapse_by_page"]["another#page"] = json!("outside");
    kept.set(ISLAND, &latest).unwrap();
    assert_eq!(desk.edit_island(&close), Ok(None));
    assert_eq!(desk.edit_island(&dock), Ok(None));
    latest["layout"]["docks"]["node/more#page.1/a"] = json!("right");
    latest["collapse_by_page"].as_object_mut().unwrap().remove("node/more#page.1/a");
    assert_eq!(raw(&desk), Ok(latest.clone()));
    let dock = plan(&desk, "wing_page/node/more#page.1/a", Text("top".into())).unwrap();
    kept.set(WINGS, &json!({"left":{"on":true}})).unwrap();
    assert_eq!(desk.edit_island(&dock), Err(Conflict));
    assert_eq!(raw(&desk), Ok(latest));
}

#[test]
fn only_one_page_can_take_the_last_dock_in_either_save_order() {
    let rust = ("rust#page", "left");
    let node = ("node/more#page.1/a", "right");
    for (prefix, first, last) in [("z", rust, node), ("a", node, rust), ("a", rust, node)] {
        let mut expected = json!({"layout":{"docks":{},"future":7},"other":[1,2]});
        for i in 0..63 {
            expected["layout"]["docks"][format!("{prefix}/offline#{i}")] = json!("left");
        }
        let (home, kept, desk) = setup(expected.clone());
        kept.set(WINGS, &json!({"left":{"on":true},"right":{"on":true}})).unwrap();
        let writes = Arc::new(AtomicUsize::new(0));
        let count = writes.clone();
        kept.on_change(move |_| {
            count.fetch_add(1, Ordering::Relaxed);
        });
        let dock = |page: &str, side: &'static str| {
            plan(&desk, &format!("wing_page/{page}"), Text(side.into())).unwrap()
        };
        let winner = dock(first.0, first.1);
        let loser = dock(last.0, last.1);
        let repeat = dock(first.0, first.1);
        assert_eq!(desk.edit_island(&winner), Ok(None));
        assert_eq!(desk.edit_island(&loser), Err(Conflict));
        assert_eq!(desk.edit_island(&repeat), Err(Conflict));
        assert_eq!(desk.edit_island(&dock(first.0, first.1)), Ok(None));
        assert_eq!(writes.load(Ordering::Relaxed), 1);
        expected["layout"]["docks"][first.0] = json!(first.1);
        assert_eq!(raw(&desk), Ok(expected.clone()));
        let reopen = || Desk::new(Preferences::open(home.path().join("settings.json")).0);
        assert_eq!(json!(reopen().island().0.layout.docks), expected["layout"]["docks"]);

        assert_eq!(desk.edit_island(&dock(first.0, last.1)), Ok(None));
        assert_eq!(json!(reopen().island().0.layout.docks)[first.0], last.1);
        assert_eq!(desk.edit_island(&dock(first.0, "top")), Ok(None));
        expected["layout"]["docks"].as_object_mut().unwrap().remove(first.0);
        assert_eq!(json!(reopen().island().0.layout.docks), expected["layout"]["docks"]);
        assert_eq!(desk.edit_island(&loser), Ok(None));
        assert_eq!(writes.load(Ordering::Relaxed), 4);
        expected["layout"]["docks"][last.0] = json!(last.1);
        let again = reopen();
        assert_eq!(raw(&again), Ok(expected.clone()));
        assert_eq!(json!(again.island().0.layout.docks), expected["layout"]["docks"]);
    }
}

#[test]
fn old_docks_do_not_hide_a_moved_page_or_block_unrelated_edits() {
    let mut visible = json!({});
    for i in 0..63 {
        visible[format!("a/offline#{i}")] = json!("right");
    }
    let mut expected = json!({"layout":{"docks":visible}});
    expected["layout"]["docks"][""] = json!("right");
    expected["layout"]["docks"]["old"] = json!("top");
    expected["layout"]["docks"]["rust#page"] = json!("left");
    let (home, kept, desk) = setup(expected.clone());
    let move_page = plan(&desk, "wing_page/rust#page", Text("right".into())).unwrap();
    expected["layout"]["docks"]["another"] = json!("left");
    visible["another"] = json!("left");
    kept.set(ISLAND, &expected).unwrap();
    assert_eq!(desk.edit_island(&move_page), Err(Conflict));
    assert_eq!(raw(&desk), Ok(expected.clone()));
    expected["layout"]["docks"]["unknown"] = json!("future");
    kept.set(ISLAND, &expected).unwrap();
    assert_eq!(desk.edit_island(&move_page), Err(Invalid));
    for (path, on) in [("hover_takes_keyboard", true), ("opens_for_files", false)] {
        assert_eq!(desk.edit_island(&plan(&desk, path, Flag(on)).unwrap()), Ok(None));
        expected[path] = json!(on);
    }
    let again = Desk::new(Preferences::open(home.path().join("settings.json")).0);
    assert_eq!(raw(&again), Ok(expected));
    assert_eq!(json!(again.island().0.layout.docks), visible);
}

#[test]
fn bar_edits_use_the_checked_list_and_never_reset_an_unknown_attribute() {
    let mut latest = json!({"bar_items":[
        {"id":"node/more#bar.1/a","zone":"left","future":7},
        {"id":"rust#bar","zone":"center"}
    ]});
    let (_home, kept, desk) = setup(latest.clone());
    let path = "bar_items.node/more#bar.1/a";
    let hidden = plan(&desk, path, Text("hidden".into())).unwrap();
    latest["bar_items"].as_array_mut().unwrap().reverse();
    kept.set(ISLAND, &latest).unwrap();
    assert_eq!(desk.edit_island(&hidden), Err(Conflict));
    let hidden = plan(&desk, path, Text("hidden".into())).unwrap();
    assert_eq!(desk.edit_island(&hidden), Ok(None));
    latest["bar_items"][1]["hidden"] = json!(true);
    let reset = plan(&desk, path, Text("".into())).unwrap();
    assert_eq!(desk.edit_island(&reset), Err(Conflict));
    assert_eq!(raw(&desk), Ok(latest.clone()));
    let reset = plan(&desk, "bar_items.rust#bar", Text("".into())).unwrap();
    assert_eq!(desk.edit_island(&reset), Ok(None));
    latest["bar_items"].as_array_mut().unwrap().remove(0);
    assert_eq!(raw(&desk), Ok(latest));
}

#[test]
fn choosing_tuck_mode_is_atomic_and_does_not_expand_defaults() {
    let (_home, kept, desk) = setup(json!({"scenes":{"future":true}}));
    let never = plan(&desk, "scenes.when", Text("never".into())).unwrap();
    let changed = json!({"scenes":{"future":true,"kept":["browser"]}});
    kept.set(ISLAND, &changed).unwrap();
    assert_eq!(desk.edit_island(&never), Err(Conflict));
    assert_eq!(raw(&desk), Ok(changed));
    let idle = plan(&desk, "scenes.when", Text("idle".into())).unwrap();
    assert_eq!(desk.edit_island(&idle), Ok(None));
    assert_eq!(raw(&desk), Ok(json!({"scenes":{"future":true,"kept":["browser"],"when_idle":true}})));
}

#[test]
fn hiding_a_page_keeps_a_sparse_order_and_unlisted_pages_but_rejects_a_concurrent_move() {
    let initial = json!({"layout":{
        "order":["gone#z","node/more#page.1/a"],"hidden":["gone#z"],"icons":{"gone#z":"clock"}
    }});
    let (_home, kept, desk) = setup(initial.clone());
    let hide = plan(&desk, "layout.pages", Many(vec!["rust#page".into()])).unwrap();
    assert_eq!(desk.edit_island(&hide), Ok(None));
    let mut expected = initial;
    expected["layout"]["hidden"] = json!(["gone#z","node/more#page.1/a"]);
    assert_eq!(raw(&desk), Ok(expected.clone()));
    let show = plan(&desk, "layout.pages", Many(vec![
        "node/more#page.1/a".into(), "rust#page".into(),
    ])).unwrap();
    expected["layout"]["order"] = json!(["node/more#page.1/a","rust#page","gone#z"]);
    kept.set(ISLAND, &expected).unwrap();
    assert_eq!(desk.edit_island(&show), Err(Conflict));
    assert_eq!(raw(&desk), Ok(expected));
}

#[test]
fn invalid_parents_and_duplicate_identities_are_never_repaired_by_a_write() {
    for (initial, path, input) in [
        (json!({"scenes":"bad"}), "scenes.quiet_in_fullscreen", Flag(false)),
        (json!({"open_delay_ms":1001}), "open_delay_ms", Number(50.0)),
        (json!({"collapse_by_page":{"node/more#page.1/a":12}}),
            "collapse_by_page.node/more#page.1/a", Text("outside".into())),
        (json!({"bar_items":[{"id":"rust#bar","zone":"left"},{"id":"rust#bar","zone":"right"}]}),
            "bar_items.rust#bar", Text("hidden".into())),
        (json!({"scenes":{"apps":[{"process":"foo.exe"},{"process":"FOO"}]}}),
            "scenes.apps.action.foo.exe", Text("quiet".into())),
    ] {
        let (_home, _, desk) = setup(initial.clone());
        assert!(matches!(plan(&desk, path, input), Err(Invalid)));
        assert_eq!(raw(&desk), Ok(initial));
    }
}
