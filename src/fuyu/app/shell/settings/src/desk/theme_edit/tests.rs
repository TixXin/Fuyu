use std::{
    fs,
    sync::{Barrier, Mutex, mpsc},
};

use app_kernel::Preferences;
use app_shell_core::{
    bar::items::{Placement, Zone},
    settings::{IslandSettings, LookSettings, MAX_CORNER_RADIUS, PRESETS, Preset},
};
use serde_json::{Value, json};

use crate::{
    BarItemsSave, Desk, Source, ThemeReceipt, ThemeSnapshot, ThemeUndo,
    ThemeError::{ChangedAfterWrite, Conflict, InvalidData, InvalidPreset, WriteFailed},
    ThemeSave::{Saved, Unchanged, Undone},
};

fn setup(initial: Value) -> (tempfile::TempDir, Preferences, Desk) {
    let home = tempfile::tempdir().unwrap();
    let path = home.path().join("settings.json");
    if initial != json!({}) {
        fs::write(&path, initial.to_string()).unwrap();
    }
    let (kept, trouble) = Preferences::open(path);
    assert_eq!(trouble, None);
    let desk = Desk::new(kept.clone());
    (home, kept, desk)
}

fn preset(id: &str) -> Preset {
    PRESETS.into_iter().find(|one| one.id == id).unwrap()
}

fn stored(kept: &Preferences) -> Value {
    kept.edit(|parts| Ok(Value::Object(parts.clone()))).unwrap()
}

fn listen(kept: &Preferences) -> mpsc::Receiver<String> {
    let (send, heard) = mpsc::channel();
    kept.on_change(move |part| send.send(part.to_owned()).unwrap());
    heard
}

fn saved(receipt: ThemeReceipt) -> (ThemeSnapshot, ThemeUndo) {
    let Saved(undo) = receipt.result.unwrap() else { panic!("expected a theme change") };
    let latest = receipt.latest.unwrap();
    assert!(undo.is_current(&latest));
    (latest, undo)
}

#[test]
fn both_sections_are_on_disk_at_the_first_notification_and_only_theme_fields_change() {
    let initial = json!({
        "look": {
            "shade":"system", "accent_from_system":true, "accent":1, "base":2,
            "ink":3, "face":"pixel", "font":"Old", "custom_font":"Remember",
            "font_scale":1.1, "opacity":0.7, "island_opacity":0.8, "corner_radius":11,
            "future":{"items":[1,2]}
        },
        "island": {
            "corner_radius":13, "layout":{"order":["later"]}, "gestures":{"future":1},
            "bar_items":[{"id":"clock","zone":"right","extra":1}], "font":"Elsewhere"
        },
        "settings-ground":"light", "plugins":{"sample":{"size":5}}
    });
    let (home, kept, desk) = setup(initial.clone());
    let path = home.path().join("settings.json");
    let (send, heard) = mpsc::channel();
    kept.on_change(move |part| {
        let disk: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        send.send((part.to_owned(), disk)).unwrap();
    });
    let paper = preset("paper");
    let original = desk.read_theme().unwrap();
    let (current, undo) = saved(desk.edit_theme(original.request(&paper)));
    let mut expected = initial.clone();
    expected["look"]["shade"] = json!("light");
    expected["look"]["accent_from_system"] = json!(false);
    expected["look"]["accent"] = json!(paper.accent);
    expected["look"]["base"] = json!(paper.base);
    expected["look"]["ink"] = Value::Null;
    expected["look"]["face"] = json!("serif");
    expected["look"]["font"] = Value::Null;
    expected["island"]["corner_radius"] = json!(paper.radius);
    assert_eq!(stored(&kept), expected);
    let mut look = LookSettings { font_scale: 1.2, ..LookSettings::default() };
    let mut island = IslandSettings { bar_height: 40.0, ..IslandSettings::default() };
    current.show(&mut look, &mut island);
    assert!(current.wears(&paper) && look.wears(&paper));
    assert_eq!((island.corner_radius, island.bar_height, look.font_scale), (paper.radius, 40.0, 1.2));
    let result = undo.undo();
    assert!(matches!(result.result, Ok(Undone)));
    assert_eq!(result.latest, Ok(original));
    assert_eq!(stored(&kept), initial);
    let events: Vec<_> = heard.try_iter().collect();
    assert_eq!(events.len(), 4);
    for (pair, state) in events.as_chunks::<2>().0.iter().zip([expected, initial]) {
        let mut parts = [pair[0].0.as_str(), pair[1].0.as_str()];
        parts.sort();
        assert_eq!(parts, ["island", "look"]);
        assert_eq!(pair[0].1, state);
        assert_eq!(pair[1].1, state);
    }
}

#[test]
fn missing_empty_and_explicit_defaults_round_trip_without_no_op_writes() {
    for initial in [
        json!({}),
        json!({"look":{},"island":{}}),
        json!({"look":{"shade":"dark","face":"usual","accent":null,"font":null},"island":{"corner_radius":24}}),
    ] {
        let (home, kept, desk) = setup(initial.clone());
        let heard = listen(&kept);
        let original = desk.read_theme().unwrap();
        assert!(matches!(desk.edit_theme(original.request(&preset("obsidian"))).result, Ok(Unchanged)));
        assert_eq!(home.path().join("settings.json").exists(), initial != json!({}));
        assert!(heard.try_recv().is_err());
        let paper = preset("paper");
        let (latest, undo) = saved(desk.edit_theme(original.request(&paper)));
        assert!(matches!(desk.edit_theme(latest.request(&paper)).result, Ok(Unchanged)));
        assert!(matches!(undo.undo().result, Ok(Undone)));
        assert_eq!(stored(&kept), initial);
        assert_eq!(heard.try_iter().count(), 4);
    }
}

#[test]
fn a_half_saved_theme_needs_only_the_radius_and_undo_leaves_a_later_font() {
    let paper = preset("paper");
    let mut look = LookSettings::default();
    look.wear(&paper);
    let initial = json!({"look":look, "island":{"corner_radius":16,"layout":{"new":7}}});
    let (_home, kept, desk) = setup(initial.clone());
    let heard = listen(&kept);
    let original = desk.read_theme().unwrap();
    assert!(!original.wears(&paper));
    let (current, undo) = saved(desk.edit_theme(original.request(&paper)));
    assert!(current.wears(&paper));
    assert_eq!(heard.try_iter().collect::<Vec<_>>(), ["island"]);
    let mut expected = initial;
    expected["look"]["font"] = json!("New");
    kept.set("look", &expected["look"]).unwrap();
    assert!(undo.is_current(&desk.read_theme().unwrap()));
    assert!(matches!(undo.undo().result, Ok(Undone)));
    assert_eq!(stored(&kept), expected);
    assert_eq!(heard.try_iter().collect::<Vec<_>>(), ["look", "island"]);
}

#[test]
fn a_section_created_before_the_lock_or_filled_after_saving_is_kept() {
    let (_home, kept, desk) = setup(json!({}));
    let start = desk.read_theme().unwrap();
    kept.set("look", &json!({})).unwrap();
    let (_, undo) = saved(desk.edit_theme(start.request(&preset("paper"))));
    let other = Desk::new(kept.clone());
    let items = [Placement::new("clock", Zone::Left)];
    assert!(matches!(other.set_bar_items(&[], &items), Ok(BarItemsSave::Saved)));
    assert!(matches!(undo.undo().result, Ok(Undone)));
    assert_eq!(stored(&kept), json!({"look":{}, "island":{"bar_items":items}}));
}

#[test]
fn a_sparse_look_keeps_untouched_defaults_and_later_choices_in_the_same_section() {
    let initial = json!({
        "look":{"ink":null, "opacity":"future", "custom_font":"Remember"},
        "island":{"corner_radius":20, "layout":"future"}
    });
    let (_home, kept, desk) = setup(initial.clone());
    let paper = preset("paper");
    let heard = listen(&kept);
    let (_, undo) = saved(desk.edit_theme(desk.read_theme().unwrap().request(&paper)));
    let mut expected = initial.clone();
    expected["look"]["shade"] = json!("light");
    expected["look"]["base"] = json!(paper.base);
    expected["look"]["accent"] = json!(paper.accent);
    expected["look"]["face"] = json!("serif");
    assert_eq!(stored(&kept), expected);
    assert_eq!(heard.try_iter().collect::<Vec<_>>(), ["look"]);
    expected["look"]["font"] = json!("Added");
    expected["look"]["accent_from_system"] = json!(true);
    kept.set("look", &expected["look"]).unwrap();
    kept.set("island", &json!({"corner_radius":15,"layout":"future"})).unwrap();
    let mut restored = initial;
    restored["look"]["font"] = json!("Added");
    restored["look"]["accent_from_system"] = json!(true);
    restored["island"]["corner_radius"] = json!(15);
    assert!(undo.is_current(&desk.read_theme().unwrap()));
    assert!(matches!(undo.undo().result, Ok(Undone)));
    assert_eq!(stored(&kept), restored);
}

#[test]
fn the_old_window_can_change_size_and_arrangement_but_a_font_conflict_blocks_all_of_undo() {
    let (_home, kept, desk) = setup(json!({"look":LookSettings::default()}));
    let other = Desk::new(kept.clone());
    let original = desk.read_theme().unwrap();
    let mut look = other.look().0;
    look.font_scale = 1.1;
    assert_eq!(other.set_look(&look), Ok(None));
    let (_, undo) = saved(desk.edit_theme(original.request(&preset("paper"))));
    let mut look = other.look().0;
    assert_eq!(look.font_scale, 1.1);
    look.font_scale = 1.2;
    assert_eq!(other.set_look(&look), Ok(None));
    let items = [Placement::new("clock", Zone::Right)];
    assert!(matches!(other.set_bar_items(&[], &items), Ok(BarItemsSave::Saved)));
    assert!(matches!(undo.undo().result, Ok(Undone)));
    assert_eq!(other.look().0.font_scale, 1.2);
    assert_eq!(other.island().0.bar_items, items);

    let mut look = other.look().0;
    look.font = Some("First".into());
    assert_eq!(other.set_look(&look), Ok(None));
    let original = desk.read_theme().unwrap();
    let (_, undo) = saved(desk.edit_theme(original.request(&preset("paper"))));
    let mut look = other.look().0;
    look.font = Some("Later".into());
    assert_eq!(other.set_look(&look), Ok(None));
    let current = desk.read_theme().unwrap();
    let before = stored(&kept);
    let heard = listen(&kept);
    assert!(!undo.is_current(&current));
    let receipt = undo.undo();
    assert!(matches!(receipt.result, Err(Conflict)));
    assert_eq!(receipt.latest, Ok(current));
    assert_eq!(stored(&kept), before);
    assert!(heard.try_recv().is_err());
}

#[test]
fn a_stale_request_cannot_overwrite_a_new_explicit_default_or_an_altered_radius() {
    for (part, replacement) in [
        ("look", json!({"font":null})),
        ("look", json!({"shade":"dark"})),
        ("look", json!({"font":"New"})),
        ("island", json!({"corner_radius":24})),
        ("island", json!({"corner_radius":15})),
    ] {
        let (_home, kept, desk) = setup(json!({}));
        let original = desk.read_theme().unwrap();
        kept.set(part, &replacement).unwrap();
        let heard = listen(&kept);
        for choice in [preset("paper"), preset("obsidian")] {
            let receipt = desk.edit_theme(original.request(&choice));
            assert!(matches!(receipt.result, Err(Conflict)));
            assert_eq!(receipt.latest, desk.read_theme());
        }
        assert_eq!(stored(&kept), json!({(part):replacement}));
        assert!(heard.try_recv().is_err());
    }
}

#[test]
fn a_radius_rewritten_as_an_integer_rejects_the_entire_undo() {
    let (_home, kept, desk) = setup(json!({}));
    let paper = preset("paper");
    let (_, undo) = saved(desk.edit_theme(desk.read_theme().unwrap().request(&paper)));
    kept.set("island", &json!({"corner_radius":paper.radius as u32})).unwrap();
    let current = desk.read_theme().unwrap();
    assert!(current.wears(&paper));
    assert!(!undo.is_current(&current));
    let before = stored(&kept);
    assert!(matches!(undo.undo().result, Err(Conflict)));
    assert_eq!(stored(&kept), before);
}

#[test]
fn two_requests_from_one_display_cannot_mix_themes_or_undo_a_newer_choice() {
    let (_home, kept, desk) = setup(json!({}));
    let other = Desk::new(kept.clone());
    let original = desk.read_theme().unwrap();
    let (paper, pixel) = (preset("paper"), preset("pixel"));
    let start = Barrier::new(2);
    let (first, second) = std::thread::scope(|scope| {
        let first = scope.spawn(|| {
            start.wait();
            desk.edit_theme(original.request(&paper))
        });
        start.wait();
        let second = other.edit_theme(original.request(&pixel));
        (first.join().unwrap(), second)
    });
    let (winner, loser, worn, next) = if first.result.is_ok() {
        (first, second, paper, pixel)
    } else {
        (second, first, pixel, paper)
    };
    let (current, undo) = saved(winner);
    assert!(current.wears(&worn));
    assert!(matches!(loser.result, Err(Conflict)));
    assert_eq!(loser.latest.as_ref(), Ok(&current));
    let (latest, recent) = saved(desk.edit_theme(current.request(&next)));
    assert!(latest.wears(&next));
    assert!(matches!(undo.undo().result, Err(Conflict)));
    assert_eq!(desk.read_theme(), Ok(latest));
    let restored = recent.undo();
    assert!(matches!(restored.result, Ok(Undone)));
    assert_eq!(restored.latest, Ok(current));
}

fn replace_once(kept: &Preferences, part: &'static str, replacement: Value) {
    let once = Mutex::new(Some(kept.clone()));
    kept.on_change(move |_| {
        let other = once.lock().unwrap().take();
        if let Some(other) = other {
            other.set(part, &replacement).unwrap();
        }
    });
}

#[test]
fn notification_writes_are_distinct_from_rejection_even_when_radius_was_already_right() {
    let paper = preset("paper");
    for initial in [json!({}), json!({"island":{"corner_radius":paper.radius}})] {
        let (_home, kept, desk) = setup(initial);
        let original = desk.read_theme().unwrap();
        replace_once(&kept, "island", json!({"corner_radius":17}));
        let receipt = desk.edit_theme(original.request(&paper));
        assert!(matches!(receipt.result, Err(ChangedAfterWrite)));
        assert_eq!(receipt.latest, desk.read_theme());
        assert!(desk.look().0.wears(&paper));
        assert_eq!(desk.island().0.corner_radius, 17.0);
        let (_, undo) = saved(desk.edit_theme(receipt.latest.unwrap().request(&paper)));
        replace_once(&kept, "island", json!({"corner_radius":18}));
        let receipt = undo.undo();
        assert!(matches!(receipt.result, Err(ChangedAfterWrite)));
        assert_eq!(receipt.latest, desk.read_theme());
        assert_eq!(desk.island().0.corner_radius, 18.0);
    }
}

#[test]
fn a_malformed_target_during_notification_never_returns_an_undo() {
    let (_home, kept, desk) = setup(json!({}));
    let original = desk.read_theme().unwrap();
    replace_once(&kept, "look", json!({"face":"new-face"}));
    let receipt = desk.edit_theme(original.request(&preset("paper")));
    assert!(matches!(receipt.result, Err(ChangedAfterWrite)));
    assert_eq!(receipt.latest, Err(InvalidData));
    assert_eq!(stored(&kept)["look"], json!({"face":"new-face"}));
}

#[test]
fn invalid_fields_and_invalid_proposals_never_commit_either_section() {
    for (part, replacement) in [
        ("look", Value::Null),
        ("look", json!({"shade":{"dark":null}})),
        ("look", json!({"face":"later"})),
        ("look", json!({"accent_from_system":0})),
        ("look", json!({"base":16777216})),
        ("look", json!({"accent":"auto"})),
        ("look", json!({"ink":-1})),
        ("look", json!({"font":"  "})),
        ("look", json!({"font":"face:usual"})),
        ("island", json!([])),
        ("island", json!({"corner_radius":null})),
        ("island", json!({"corner_radius":"20"})),
        ("island", json!({"corner_radius":MAX_CORNER_RADIUS + 1.0})),
    ] {
        let (_home, kept, desk) = setup(json!({}));
        let original = desk.read_theme().unwrap();
        kept.set(part, &replacement).unwrap();
        let heard = listen(&kept);
        assert_eq!(desk.read_theme(), Err(InvalidData));
        let receipt = desk.edit_theme(original.request(&preset("paper")));
        assert!(matches!(receipt.result, Err(InvalidData)));
        assert_eq!(receipt.latest, Err(InvalidData));
        assert_eq!(stored(&kept), json!({(part):replacement}));
        assert!(heard.try_recv().is_err());
    }
    let (home, kept, desk) = setup(json!({}));
    let original = desk.read_theme().unwrap();
    let heard = listen(&kept);
    for bad in [
        Preset { radius: f64::NAN, ..preset("paper") },
        Preset { radius: -1.0, ..preset("paper") },
        Preset { accent: Some(u32::MAX), ..preset("paper") },
    ] {
        assert!(matches!(desk.edit_theme(original.request(&bad)).result, Err(InvalidPreset)));
    }
    assert!(!home.path().join("settings.json").exists());
    assert!(heard.try_recv().is_err());
}

#[test]
fn failed_saves_and_undo_leave_both_sections_and_notifications_alone() {
    let (home, kept, desk) = setup(json!({}));
    let (current, undo) = saved(desk.edit_theme(desk.read_theme().unwrap().request(&preset("paper"))));
    let before = stored(&kept);
    let heard = listen(&kept);
    let path = home.path().join("settings.json");
    fs::rename(&path, home.path().join("prior.json")).unwrap();
    fs::create_dir(path).unwrap();
    for receipt in [desk.edit_theme(current.request(&preset("pixel"))), undo.undo()] {
        assert!(matches!(receipt.result, Err(WriteFailed)));
        assert_eq!(receipt.latest.as_ref(), Ok(&current));
    }
    assert_eq!(stored(&kept), before);
    assert!(heard.try_recv().is_err());
}
