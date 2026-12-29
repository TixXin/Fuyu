use std::sync::Mutex;

use app_kit::form::Value::{Flag, Number, Text};
use app_shell_core::settings::{LookSettings, PRESETS, Side::{Closed, Open, Peek}};
use serde_json::json;

use super::{
    Dress, FadePreset, FormValue, LOOK, LookError, Material, Preferences, SideReceipt, SideUndo, Source, Value,
    SideAction::{Fade, Follow, Set},
    SideSave::{ChangedAfterWrite, Rejected, Saved, Unchanged, Undone, Unverified, WriteFailed},
};
use crate::{Desk, tests::source::Told};

const BASE: &str = "look/base";
const FADE: &str = "look/fade";
const OPACITY: &str = "look/opacity";

fn color(value: u32) -> FormValue {
    Text(format!("#{value:06X}").into())
}

fn setup(initial: Option<Value>) -> (tempfile::TempDir, Desk) {
    let home = tempfile::tempdir().unwrap();
    let kept = Preferences::open(home.path().join("settings.json")).0;
    if let Some(value) = initial {
        kept.set(LOOK, &value).unwrap();
    }
    (home, Desk::new(kept))
}

fn stored(desk: &Desk) -> Option<Value> {
    desk.kept.get(LOOK).unwrap()
}

fn saved(receipt: SideReceipt) -> SideUndo {
    let Saved(undo) = receipt.result else { panic!("expected a verified change") };
    let latest = receipt.latest.unwrap();
    assert!(undo.is_current(&latest));
    assert!(!undo.is_current(&latest.on(Peek)));
    undo
}

#[test]
fn colors_check_inherited_shade_and_preserve_explicit_equals_other_sides_and_unknowns() {
    let initial = json!({
        "font":"A", "face":"mono", "shade":"light", "ink":12, "fade_bar":false,
        "when_peek":{"accent":3,"fade":true,"material":"liquid","opacity":0.7319,"extra":1}
    });
    let (_home, desk) = setup(Some(initial.clone()));
    let snapshot = desk.read_look().unwrap();
    let dress = Dress::Colors(&PRESETS[1]);
    let plan = snapshot.plan_side(Peek, dress.into()).unwrap();
    let mut now = initial.clone();
    now["shade"] = json!("dark");
    desk.kept.set(LOOK, &now).unwrap();
    assert!(matches!(plan.save(&desk).result, Rejected(LookError::Conflict)));
    assert_eq!(stored(&desk), Some(now));

    let mut before = initial;
    before["font"] = json!("B");
    before["when_closed"] = json!({"opacity":0.6397});
    before["when_peek"]["extra"] = json!({"new":true});
    before["when_peek"]["fade_start"] = json!(0.2137);
    desk.kept.set(LOOK, &before).unwrap();
    desk.kept.set("island", &json!({"corner_radius":17})).unwrap();
    let undo = saved(snapshot.plan_side(Peek, dress.into()).unwrap().save(&desk));
    let mut expected = before.clone();
    expected["when_peek"]["base"] = json!(PRESETS[1].base);
    expected["when_peek"]["accent"] = json!(PRESETS[1].accent);
    expected["when_peek"]["ink"] = Value::Null;
    assert_eq!(stored(&desk), Some(expected.clone()));
    assert_eq!(desk.kept.get::<Value>("island").unwrap(), Some(json!({"corner_radius":17})));
    expected["when_peek"]["extra"] = json!(3);
    before["when_peek"]["extra"] = json!(3);
    desk.kept.set(LOOK, &expected).unwrap();
    assert!(matches!(undo.undo().result, Undone));
    assert_eq!(stored(&desk), Some(before));
}

#[test]
fn a_missing_closed_table_keeps_the_shipped_overrides_but_an_existing_empty_one_follows() {
    for initial in [None, Some(json!({})), Some(json!({"when_closed":{}}))] {
        let (_home, desk) = setup(initial.clone());
        let old = desk.read_look().unwrap();
        let follows = initial.as_ref().is_some_and(|look| look.get("when_closed").is_some());
        let plan = old.plan_side(Closed, Set(BASE, &color(0x11_22_33))).unwrap();
        let undo = saved(plan.save(&desk));
        let expected = if follows {
            json!({"base":0x11_22_33})
        } else {
            json!({"material":"solid","opacity":1.0,"fade":false,"base":0x11_22_33})
        };
        assert_eq!(stored(&desk), Some(json!({"when_closed":expected})));
        assert!(matches!(undo.undo().result, Undone));
        assert_eq!(stored(&desk), initial);
    }
}

#[test]
fn following_a_shipped_value_does_not_drop_other_defaults_or_later_additions() {
    let (_home, desk) = setup(None);
    let old = desk.read_look().unwrap();
    let plan = old.plan_side(Closed, Follow("look/material")).unwrap();
    let undo = saved(plan.save(&desk));
    assert_eq!(stored(&desk), Some(json!({"when_closed":{"opacity":1.0,"fade":false}})));
    let mut other = stored(&desk).unwrap();
    other["when_closed"]["future"] = json!([1, 2]);
    other["when_closed"]["fade"] = json!(true);
    desk.kept.set(LOOK, &other).unwrap();
    assert!(matches!(undo.undo().result, Undone));
    other["when_closed"]["material"] = json!("solid");
    assert_eq!(stored(&desk), Some(other));

    let (_home, desk) = setup(None);
    let plan = desk.read_look().unwrap().plan_side(Closed, Follow(OPACITY)).unwrap();
    desk.kept.set(LOOK, &json!({"when_closed":{}})).unwrap();
    assert!(matches!(plan.save(&desk).result, Rejected(LookError::Conflict)));
}

#[test]
fn following_the_last_closed_override_leaves_an_empty_table_and_restores_null_exactly() {
    let initial = json!({"when_closed":{"material":null},"opacity":0.71});
    let (_home, desk) = setup(Some(initial.clone()));
    let old = desk.read_look().unwrap();
    let undo = saved(old.plan_side(Closed, Follow("look/material")).unwrap().save(&desk));
    assert_eq!(stored(&desk), Some(json!({"when_closed":{},"opacity":0.71})));
    let latest = desk.read_look().unwrap();
    let closed = latest.settings().on(Closed);
    assert_eq!(closed.material(), Material::Liquid);
    assert!(closed.fade);
    assert!(matches!(latest.plan_side(Closed, Follow("look/material")).unwrap().save(&desk).result, Unchanged));
    assert!(matches!(undo.undo().result, Undone));
    assert_eq!(stored(&desk), Some(initial));
}

#[test]
fn a_table_created_by_another_window_before_the_write_survives_undo_even_when_empty() {
    for other in [json!({"when_peek":{}}), json!({"when_peek":{"future":{"n":3}},"font":"B"})] {
        let (_home, desk) = setup(None);
        let old = desk.read_look().unwrap();
        let plan = old.plan_side(Peek, Set(BASE, &color(17))).unwrap();
        desk.kept.set(LOOK, &other).unwrap();
        let undo = saved(plan.save(&desk));
        let mut expected = other.clone();
        expected["when_peek"]["base"] = json!(17);
        assert_eq!(stored(&desk), Some(expected));
        assert!(matches!(undo.undo().result, Undone));
        assert_eq!(stored(&desk), Some(other));
    }
}

#[test]
fn only_a_card_changes_both_material_fields_and_an_unchanged_slider_preserves_precision() {
    let initial = json!({"when_peek":{"material":"solid","opacity":0.73192,"base":null,"keep":1}});
    let (_home, desk) = setup(Some(initial.clone()));
    let old = desk.read_look().unwrap();
    let plan = old.plan_side(Peek, Set(OPACITY, &Number(73.0))).unwrap();
    assert!(matches!(plan.save(&desk).result, Unchanged));
    assert_eq!(stored(&desk), Some(initial.clone()));
    let plan = old.plan_side(Peek, Set("look/material", &Text("clear".into()))).unwrap();
    let undo = saved(plan.save(&desk));
    let mut expected = initial.clone();
    expected["when_peek"]["material"] = json!("clear");
    assert_eq!(stored(&desk), Some(expected.clone()));
    assert!(matches!(undo.undo().result, Undone));
    let plan = old.plan_side(Peek, Dress::Material(Material::Clear).into()).unwrap();
    let undo = saved(plan.save(&desk));
    expected["when_peek"]["opacity"] = json!(0.55);
    assert_eq!(stored(&desk), Some(expected));
    assert!(matches!(undo.undo().result, Undone));
    assert_eq!(stored(&desk), Some(initial));
}

#[test]
fn follow_removes_explicit_null_or_exact_equals_and_undo_checks_the_written_absence() {
    let initial = json!({"when_peek":{"base":null,"shade":"dark","opacity":1}});
    let (_home, desk) = setup(Some(initial.clone()));
    let old = desk.read_look().unwrap();
    let undo = saved(old.plan_side(Peek, Follow(BASE)).unwrap().save(&desk));
    assert_eq!(stored(&desk), Some(json!({"when_peek":{"shade":"dark","opacity":1}})));
    assert!(matches!(undo.undo().result, Undone));
    assert_eq!(stored(&desk), Some(initial));
    let undo = saved(old.plan_side(Peek, Follow("look/shade")).unwrap().save(&desk));
    let other = json!({"when_peek":{"base":null,"shade":"light","opacity":1}});
    desk.kept.set(LOOK, &other).unwrap();
    assert!(!undo.is_current(&desk.read_look().unwrap()));
    assert!(matches!(undo.undo().result, Rejected(LookError::Conflict)));
    assert_eq!(stored(&desk), Some(other));
}

#[test]
fn picking_the_open_value_follows_and_rejects_a_stale_equal_looking_number() {
    let initial = json!({"opacity":0.5,"when_peek":{"opacity":1,"extra":3}});
    let (_home, desk) = setup(Some(initial.clone()));
    let old = desk.read_look().unwrap();
    let plan = old.plan_side(Peek, Set(OPACITY, &Number(50.0))).unwrap();
    let mut decimal = initial.clone();
    decimal["when_peek"]["opacity"] = json!(1.0);
    desk.kept.set(LOOK, &decimal).unwrap();
    assert!(matches!(plan.save(&desk).result, Rejected(LookError::Conflict)));
    desk.kept.set(LOOK, &initial).unwrap();
    let undo = saved(old.plan_side(Peek, Set(OPACITY, &Number(50.0))).unwrap().save(&desk));
    assert_eq!(stored(&desk), Some(json!({"opacity":0.5,"when_peek":{"extra":3}})));
    assert!(matches!(undo.undo().result, Undone));
    assert_eq!(stored(&desk), Some(initial));
}

#[test]
fn legacy_fade_only_changes_for_closed_fade_and_returns_exactly_on_undo() {
    let initial = json!({
        "fade_bar":false, "fade":true, "when_closed":{"fade_toward":"up","fade_color":1,"future":true}
    });
    let (_home, desk) = setup(Some(initial.clone()));
    let old = desk.read_look().unwrap();
    for (side, action) in [(Peek, Fade(FadePreset::Off)), (Closed, Set(BASE, &color(1)))] {
        let undo = saved(old.plan_side(side, action).unwrap().save(&desk));
        assert_eq!(stored(&desk).unwrap()["fade_bar"], json!(false));
        assert!(matches!(undo.undo().result, Undone));
        assert_eq!(stored(&desk), Some(initial.clone()));
    }
    for action in [Follow(FADE), Set(FADE, &Flag(true)), Fade(FadePreset::Airy)] {
        let undo = saved(old.plan_side(Closed, action).unwrap().save(&desk));
        let written = stored(&desk).unwrap();
        assert!(written.get("fade_bar").is_none());
        assert_eq!(written["when_closed"]["fade_toward"], "up");
        assert_eq!(written["when_closed"]["fade_color"], 1);
        assert!(desk.read_look().unwrap().settings().on(Closed).fade);
        assert!(matches!(undo.undo().result, Undone));
        assert_eq!(stored(&desk), Some(initial.clone()));
    }
}

#[test]
fn fade_off_preserves_the_shape_and_enabling_a_preset_checks_even_unchanged_parts() {
    let initial = json!({"when_peek":{
        "fade_start":0.351234, "fade_end":0.87, "fade_color":null, "fade_toward":"down","fade_floor":0.2
    }});
    let (_home, desk) = setup(Some(initial.clone()));
    let old = desk.read_look().unwrap();
    let undo = saved(old.plan_side(Peek, Fade(FadePreset::Off)).unwrap().save(&desk));
    let mut expected = initial.clone();
    expected["when_peek"]["fade"] = json!(false);
    assert_eq!(stored(&desk), Some(expected));
    assert!(matches!(undo.undo().result, Undone));
    let plan = old.plan_side(Peek, Fade(FadePreset::Medium)).unwrap();
    let mut other = initial.clone();
    other["fade_curve"] = json!("late");
    desk.kept.set(LOOK, &other).unwrap();
    assert!(matches!(plan.save(&desk).result, Rejected(LookError::Conflict)));
    assert_eq!(stored(&desk), Some(other));
    desk.kept.set(LOOK, &initial).unwrap();
    let undo = saved(old.plan_side(Peek, Fade(FadePreset::Medium)).unwrap().save(&desk));
    assert_eq!(stored(&desk), Some(json!({"when_peek":{"fade_color":null,"fade_toward":"down"}})));
    assert!(matches!(undo.undo().result, Undone));
    assert_eq!(stored(&desk), Some(initial));
}

#[test]
fn form_dependencies_use_the_side_override_and_detect_changes_before_writing() {
    let (_home, desk) = setup(Some(json!({"fade":false,"when_peek":{"fade":true}})));
    let old = desk.read_look().unwrap();
    let plan = old.plan_side(Peek, Set("look/fade_start", &Number(42.0))).unwrap();
    desk.kept.set(LOOK, &json!({"fade":true,"when_peek":{"fade":true}})).unwrap();
    let undo = saved(plan.save(&desk));
    assert_eq!(stored(&desk).unwrap()["when_peek"]["fade_start"], 0.42);
    desk.kept.set(LOOK, &json!({"when_peek":{"fade":false,"fade_start":0.42}})).unwrap();
    assert!(matches!(undo.undo().result, Rejected(LookError::Conflict)));
    let old = desk.read_look().unwrap();
    let plan = old.plan_side(Peek, Set("look/accent", &color(0x123))).unwrap();
    desk.kept.set(LOOK, &json!({"accent_from_system":true,"when_peek":{"fade":false,"fade_start":0.42}})).unwrap();
    assert!(matches!(plan.save(&desk).result, Rejected(LookError::Conflict)));
}

#[test]
fn a_preview_a_composed_snapshot_a_bad_value_and_an_unsupported_source_cannot_write() {
    let (_home, desk) = setup(None);
    let mut old = desk.read_look().unwrap();
    for key in ["look/font", "look/when_closed", "look/fade_bar", "look/island_opacity", "island/base", "base"] {
        assert!(matches!(old.plan_side(Peek, Follow(key)), Err(LookError::InvalidKey)));
    }
    assert!(matches!(old.plan_side(Open, Follow(BASE)), Err(LookError::InvalidKey)));
    assert!(matches!(old.plan_side(Peek, Set(BASE, &Text("#111".into()))), Err(LookError::InvalidColor)));
    assert!(matches!(old.plan_side(Peek, Set(OPACITY, &Number(f64::NAN))), Err(LookError::NonFinite)));
    assert!(matches!(old.plan_side(Peek, Set(OPACITY, &Number(19.0))), Err(LookError::OutOfRange)));
    assert!(matches!(old.plan_side(Peek, Set(BASE, &Flag(true))), Err(LookError::InvalidInput)));
    let fake = Told::default();
    let receipt = old.plan_side(Closed, Follow(FADE)).unwrap().save(&fake);
    assert!(matches!(receipt.result, Rejected(LookError::Unavailable)));
    assert!(fake.take().is_empty());
    assert!(old.on(Peek).plan_side(Peek, Follow(BASE)).is_err());
    let next = LookSettings { base: Some(3), ..LookSettings::default() };
    old.preview(&LookSettings::default(), &next);
    assert!(old.plan_side(Peek, Follow(BASE)).is_err());
    let mut cleared = desk.read_look().unwrap();
    cleared.preview_clear(&[BASE.to_owned()]);
    assert!(cleared.plan_side(Peek, Follow(BASE)).is_err());
    assert_eq!(stored(&desk), None);
    for broken in [
        json!({"when_peek":null}), json!({"when_peek":[]}), json!({"when_peek":{"base":"3"}}),
        json!({"when_peek":{"opacity":"bad","base":4}}),
        json!({"when_peek":{"shade":null}}), json!({"base":"unreadable"}), json!({"shade":{"dark":null}}),
    ] {
        desk.kept.set(LOOK, &broken).unwrap();
        assert!(matches!(desk.read_look().unwrap().plan_side(Peek, Follow(BASE)), Err(LookError::InvalidData)));
        assert_eq!(stored(&desk), Some(broken));
    }
}

#[test]
fn a_bad_other_side_and_an_unreadable_font_do_not_block_a_valid_side_row() {
    let initial = json!({"font":false,"when_closed":null,"fade_bar":"old","when_peek":{"other":null}});
    let (_home, desk) = setup(Some(initial.clone()));
    let old = desk.read_look().unwrap();
    let undo = saved(old.plan_side(Peek, Set(FADE, &Flag(false))).unwrap().save(&desk));
    let mut expected = initial.clone();
    expected["when_peek"]["fade"] = json!(false);
    assert_eq!(stored(&desk), Some(expected));
    assert!(matches!(undo.undo().result, Undone));
    assert_eq!(stored(&desk), Some(initial));
}

fn replace_once(desk: &Desk, next: Value) {
    let once = Mutex::new(Some(desk.kept.clone()));
    desk.kept.on_change(move |_| {
        let kept = once.lock().unwrap().take();
        if let Some(kept) = kept {
            kept.set(LOOK, &next).unwrap();
        }
    });
}

#[test]
fn a_write_replaced_during_notification_never_offers_undo_or_writes_again() {
    for replacement in [json!({"when_peek":{"base":9}}), json!({"when_peek":false}), Value::Null] {
        let (_home, desk) = setup(None);
        let old = desk.read_look().unwrap();
        replace_once(&desk, replacement.clone());
        let plan = old.plan_side(Peek, Set(BASE, &color(2))).unwrap();
        let receipt = plan.save(&desk);
        if replacement["when_peek"].is_object() {
            assert!(matches!(receipt.result, ChangedAfterWrite));
            assert_eq!(receipt.latest.unwrap().settings().on(Peek).base, Some(9));
        } else {
            assert!(matches!(receipt.result, Unverified(LookError::InvalidData)));
        }
        assert_eq!(stored(&desk), Some(replacement));
    }
    let (_home, desk) = setup(None);
    let old = desk.read_look().unwrap();
    let undo = saved(old.plan_side(Closed, Follow(FADE)).unwrap().save(&desk));
    replace_once(&desk, json!({"when_closed":{}}));
    assert!(matches!(undo.undo().result, ChangedAfterWrite));
}

#[test]
fn readback_checks_an_external_change_and_distinguishes_an_unreadable_file() {
    for readable in [true, false] {
        let (home, desk) = setup(None);
        let path = home.path().join("settings.json");
        let bytes = if readable { r#"{"look":{"when_peek":{"base":7}}}"# } else { "{" };
        let once = Mutex::new(Some(path.clone()));
        desk.kept.on_change(move |_| {
            if let Some(file) = once.lock().unwrap().take() {
                std::fs::write(file, bytes).unwrap();
            }
        });
        let old = desk.read_look().unwrap();
        let receipt = old.plan_side(Peek, Set(BASE, &color(1))).unwrap().save(&desk);
        if readable {
            assert!(matches!(receipt.result, ChangedAfterWrite));
            assert_eq!(receipt.latest.unwrap().settings().on(Peek).base, Some(7));
        } else {
            assert!(matches!(receipt.result, Unverified(LookError::Unavailable)));
            assert!(matches!(receipt.latest, Err(LookError::Unavailable)));
        }
        assert_eq!(std::fs::read_to_string(path).unwrap(), bytes);
    }
}

#[test]
fn refusing_the_file_rejects_both_directions_without_claiming_a_successful_write() {
    let (home, desk) = setup(None);
    let old = desk.read_look().unwrap();
    let undo = saved(old.plan_side(Peek, Set(FADE, &Flag(false))).unwrap().save(&desk));
    let plan = desk.read_look().unwrap().plan_side(Peek, Follow(FADE)).unwrap();
    let path = home.path().join("settings.json");
    std::fs::rename(&path, home.path().join("previous.json")).unwrap();
    std::fs::create_dir(path).unwrap();
    assert!(matches!(plan.save(&desk).result, WriteFailed));
    assert!(matches!(undo.undo().result, WriteFailed));
    assert_eq!(stored(&desk), Some(json!({"when_peek":{"fade":false}})));
}
