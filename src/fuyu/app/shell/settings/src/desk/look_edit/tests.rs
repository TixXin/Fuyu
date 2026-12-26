use std::sync::{Barrier, Mutex, mpsc};

use app_kernel::Preferences;
use app_kit::{
    Lang,
    form::{
        Control, Value as FormValue,
        Value::{Flag, Number, Text},
    },
};
use app_shell_core::settings::LookSettings;
use serde_json::{Value, json};

use crate::{
    Desk, LookReceipt, LookSnapshot, LookUndo, Source,
    LookError::{
        Conflict, InvalidColor, InvalidData, InvalidInput, InvalidKey, NonFinite, OutOfRange,
        Unavailable, WriteFailed,
    },
    LookSave::{Saved, Unchanged, Undone},
    tests::source::Told,
};

const SIZE: &str = "look/font_scale";
const FONT: &str = "look/font";
const ACCENT: &str = "look/accent";
const FOLLOW: &str = "look/accent_from_system";

fn setup() -> (tempfile::TempDir, Preferences, Desk) {
    let home = tempfile::tempdir().unwrap();
    let kept = Preferences::open(home.path().join("settings.json")).0;
    let desk = Desk::new(kept.clone());
    (home, kept, desk)
}

fn listen(kept: &Preferences) -> mpsc::Receiver<String> {
    let (send, heard) = mpsc::channel();
    kept.on_change(move |part| send.send(part.to_owned()).unwrap());
    heard
}

fn text(value: &'static str) -> FormValue {
    Text(value.into())
}

fn color(value: u32) -> FormValue {
    Text(format!("#{value:06X}").into())
}

fn stored(kept: &Preferences) -> Option<Value> {
    kept.get("look").unwrap()
}

fn saved(receipt: LookReceipt) -> (LookSnapshot, LookUndo) {
    let Saved(undo) = receipt.result.unwrap() else { panic!("expected one change") };
    let latest = receipt.latest.unwrap();
    assert!(undo.is_current(&latest));
    (latest, undo)
}

#[test]
fn all_rows_use_the_form_units_and_can_reset_independently() {
    let (_home, kept, desk) = setup();
    let source: &dyn Source = &desk;
    let start = source.read_look().unwrap();
    let changes = [
        ("look/shade", text("system")),
        (FOLLOW, Flag(true)),
        (ACCENT, color(1)),
        ("look/pulse", color(2)),
        ("look/pulse_brightness", Number(50.0)),
        ("look/base", color(3)),
        ("look/ink", color(4)),
        (FONT, text("Lost family")),
        (SIZE, Number(125.0)),
        ("look/opacity", Number(50.0)),
        ("look/island_opacity", Number(20.0)),
        ("look/idle_dim", Flag(true)),
        ("look/idle_dim_seconds", Number(3600.0)),
        ("look/idle_dim_opacity", Number(5.0)),
    ];
    for (key, value) in &changes {
        let (now, undo) = saved(source.edit_look(&start, key, value));
        assert_eq!(undo.key(), *key);
        assert_eq!(now.value(key).as_ref(), Ok(value));
    }
    assert_eq!(stored(&kept), Some(json!({
        "shade":"system", "accent_from_system":true, "accent":1, "pulse":2, "pulse_brightness":0.5,
        "base":3, "ink":4, "font":"Lost family", "font_scale":1.25, "opacity":0.5,
        "island_opacity":0.2, "idle_dim":true, "idle_dim_seconds":3600.0, "idle_dim_opacity":0.05
    })));
    let changed = source.read_look().unwrap();
    for (key, _) in &changes {
        let (now, _) = saved(source.reset_look(&changed, key));
        assert_eq!(now.value(key), start.value(key));
        assert!(matches!(source.reset_look(&changed, key).result, Ok(Unchanged)));
    }
    assert_eq!(source.read_look().unwrap().settings(), &LookSettings::default());
}

#[test]
fn zoom_and_accent_from_the_same_snapshot_keep_opacity_and_other_parts() {
    let (home, kept, desk) = setup();
    let other = Desk::new(kept.clone());
    let old = desk.read_look().unwrap();
    let mut raw = json!({"opacity":0.784,"future":{"list":[1,2]},"custom_font":"saved"});
    kept.set("look", &raw).unwrap();
    kept.set("settings-ground", &"light").unwrap();
    kept.set("notices", &json!({"mode":"panel"})).unwrap();
    let heard = listen(&kept);
    let start = Barrier::new(3);
    let (size, accent) = std::thread::scope(|scope| {
        let size = scope.spawn(|| {
            start.wait();
            desk.edit_look(&old, SIZE, &Number(115.0))
        });
        let accent = scope.spawn(|| {
            start.wait();
            other.edit_look(&old, ACCENT, &color(0xAB_CD_EF))
        });
        start.wait();
        kept.set("island", &json!({"bar_fixed_width":634})).unwrap();
        (size.join().unwrap(), accent.join().unwrap())
    });
    let (_, undo) = saved(size);
    let _ = saved(accent);
    raw["accent"] = json!(0xAB_CD_EF);
    raw["font_scale"] = json!(1.15);
    let disk = Preferences::open(home.path().join("settings.json")).0;
    assert_eq!(stored(&disk), Some(raw.clone()));
    assert_eq!(disk.get::<Value>("island").unwrap(), Some(json!({"bar_fixed_width":634})));
    assert_eq!(disk.get::<Value>("notices").unwrap(), Some(json!({"mode":"panel"})));
    assert_eq!(disk.get::<Value>("settings-ground").unwrap(), Some(json!("light")));
    assert!(matches!(undo.undo().result, Ok(Undone)));
    raw.as_object_mut().unwrap().remove("font_scale");
    assert_eq!(stored(&kept), Some(raw));
    let mut events: Vec<_> = heard.try_iter().collect();
    events.sort();
    assert_eq!(events, ["island", "look", "look", "look"]);
}

#[test]
fn missing_and_explicit_values_survive_one_undo_and_repeats_do_not_notify() {
    for before in [None, Some(json!({})), Some(json!({"font_scale":1,"ink":null}))] {
        let (home, kept, desk) = setup();
        if let Some(raw) = &before {
            kept.set("look", raw).unwrap();
        }
        let old = desk.read_look().unwrap();
        let heard = listen(&kept);
        assert!(matches!(desk.edit_look(&old, SIZE, &Number(100.0)).result, Ok(Unchanged)));
        assert!(matches!(desk.reset_look(&old, "look/ink").result, Ok(Unchanged)));
        assert_eq!(home.path().join("settings.json").exists(), before.is_some());
        let (_, undo) = saved(desk.edit_look(&old, SIZE, &Number(85.0)));
        assert!(matches!(desk.edit_look(&old, SIZE, &Number(85.0)).result, Ok(Unchanged)));
        assert!(matches!(undo.undo().result, Ok(Undone)));
        assert_eq!(stored(&kept), before);
        assert_eq!(heard.try_iter().collect::<Vec<_>>(), ["look", "look"]);
    }
}

#[test]
fn conflict_and_undo_check_raw_values_even_when_the_form_rounds_them_alike() {
    let (_home, kept, desk) = setup();
    let empty = desk.read_look().unwrap();
    kept.set("look", &json!({"font_scale":1.0})).unwrap();
    assert!(matches!(desk.edit_look(&empty, SIZE, &Number(110.0)).result, Err(Conflict)));
    let old = desk.read_look().unwrap();
    let (written, undo) = saved(desk.edit_look(&old, SIZE, &Number(115.0)));
    kept.set("look", &json!({"font_scale":1.151})).unwrap();
    let heard = listen(&kept);
    let stale = desk.edit_look(&written, SIZE, &Number(120.0));
    assert!(matches!(stale.result, Err(Conflict)));
    let now = stale.latest.unwrap();
    assert_eq!(now.value(SIZE), written.value(SIZE));
    assert_eq!(now.settings().font_scale, 1.151);
    assert!(matches!(desk.edit_look(&now, SIZE, &Number(115.0)).result, Ok(Unchanged)));
    assert!(!undo.is_current(&now));
    assert!(matches!(undo.undo().result, Err(Conflict)));
    assert!(heard.try_recv().is_err());
    assert_eq!(stored(&kept), Some(json!({"font_scale":1.151})));
}

#[test]
fn following_the_system_and_clearing_an_accent_are_separate_choices() {
    let (_home, kept, desk) = setup();
    let raw = json!({"accent":7,"base":8,"ink":9,"pulse":10});
    kept.set("look", &raw).unwrap();
    let (on, _) = saved(desk.edit_look(&desk.read_look().unwrap(), FOLLOW, &Flag(true)));
    assert_eq!(on.value(ACCENT), Ok(color(7)));
    let (off, _) = saved(desk.edit_look(&on, FOLLOW, &Flag(false)));
    assert_eq!(stored(&kept), Some(raw.clone()));
    let (clear, undo) = saved(desk.edit_look(&off, ACCENT, &text("")));
    assert_eq!(clear.settings().accent, None);
    assert!(matches!(undo.undo().result, Ok(Undone)));
    assert_eq!(stored(&kept), Some(raw));
}

#[test]
fn an_uninstalled_font_stays_selected_and_both_font_fields_are_guarded() {
    let (_home, kept, desk) = setup();
    let raw = json!({"font":"Missing", "custom_font":"original"});
    kept.set("look", &raw).unwrap();
    let old = desk.read_look().unwrap();
    let font = old.sections(&[], Lang::En).into_iter().flat_map(|s| s.fields)
        .find(|f| f.key == FONT).unwrap();
    let Control::Select { value, options, .. } = font.control else { panic!("font list") };
    assert_eq!(value, "Missing");
    assert!(options.iter().any(|opt| opt.id == value));
    assert!(matches!(desk.edit_look(&old, FONT, &text("Missing")).result, Ok(Unchanged)));
    let (larger, _) = saved(desk.edit_look(&old, SIZE, &Number(110.0)));
    assert_eq!(larger.value(FONT), Ok(text("Missing")));

    let mut other = stored(&kept).unwrap();
    other["face"] = json!("mono");
    kept.set("look", &other).unwrap();
    assert!(matches!(desk.reset_look(&old, FONT).result, Err(Conflict)));
    let current = desk.read_look().unwrap();
    let (serif, undo) = saved(desk.edit_look(&current, FONT, &text("face:serif")));
    assert_eq!(serif.value(FONT), Ok(text("face:serif")));
    assert_eq!(serif.settings().font, None);
    assert_eq!(serif.settings().custom_font.as_deref(), Some("original"));
    let mut installed = stored(&kept).unwrap();
    installed["font"] = json!("New");
    kept.set("look", &installed).unwrap();
    assert!(matches!(undo.undo().result, Err(Conflict)));
    assert_eq!(stored(&kept), Some(installed));

    let (usual, undo) = saved(desk.reset_look(&desk.read_look().unwrap(), FONT));
    assert_eq!(usual.value(FONT), Ok(text("")));
    assert_eq!(usual.settings().custom_font.as_deref(), Some("original"));
    let mut newer = stored(&kept).unwrap();
    newer["custom_font"] = json!("newer");
    kept.set("look", &newer).unwrap();
    let restored = undo.undo();
    assert!(matches!(restored.result, Ok(Undone)));
    assert_eq!(restored.latest.unwrap().value(FONT), Ok(text("New")));
    assert_eq!(stored(&kept), Some(json!({
        "font":"New", "face":"serif", "custom_font":"newer", "font_scale":1.1
    })));
}

#[test]
fn invalid_input_never_reaches_storage_and_old_sources_do_not_claim_success() {
    let (home, kept, desk) = setup();
    let old = desk.read_look().unwrap();
    let heard = listen(&kept);
    for (key, value, error) in [
        ("island/font_scale", Number(110.0), InvalidKey),
        ("look/custom_font", text("other"), InvalidKey),
        ("look/face", text("mono"), InvalidKey),
        ("look/shade", text("other"), InvalidInput),
        (FONT, text("face:wavy"), InvalidInput),
        (FONT, text("   "), InvalidInput),
        (FOLLOW, text("true"), InvalidInput),
        (SIZE, text("110"), InvalidInput),
        (SIZE, Number(f64::NAN), NonFinite),
        ("look/opacity", Number(f64::INFINITY), NonFinite),
        ("look/pulse_brightness", Number(161.0), OutOfRange),
        (SIZE, Number(84.9), OutOfRange),
        ("look/idle_dim_seconds", Number(0.0), OutOfRange),
        ("look/idle_dim_seconds", Number(3601.0), OutOfRange),
        ("look/island_opacity", Number(19.9), OutOfRange),
        ("look/idle_dim_opacity", Number(91.0), OutOfRange),
        (ACCENT, text(" "), InvalidColor),
        (ACCENT, text("#123"), InvalidColor),
        ("look/ink", text("#+12345"), InvalidColor),
        ("look/pulse", text("##123456"), InvalidColor),
        ("look/base", color(0x11_22_33_44), InvalidColor),
        (ACCENT, text("#GGHHII"), InvalidColor),
    ] {
        assert_eq!(desk.edit_look(&old, key, &value).result.err(), Some(error), "{key}");
    }
    let fake = Told::default();
    let source: &dyn Source = &fake;
    assert!(matches!(source.read_look(), Err(Unavailable)));
    assert!(matches!(source.reset_look(&old, SIZE).result, Err(Unavailable)));
    assert!(matches!(source.edit_look(&old, SIZE, &Number(115.0)).result, Err(Unavailable)));
    assert!(fake.take().is_empty());
    assert!(!home.path().join("settings.json").exists());
    assert!(heard.try_recv().is_err());
}

#[test]
fn invalid_fields_block_only_their_own_rows_and_distinct_bad_values_conflict() {
    let (_home, kept, desk) = setup();
    let mut raw = json!({
        "accent":16777216, "shade":{"dark":null}, "face":false,
        "opacity":3, "ink":"invalid", "idle_dim":null, "future":{"sizes":[1,2]}
    });
    kept.set("look", &raw).unwrap();
    let old = desk.read_look().unwrap();
    let heard = listen(&kept);
    for key in [ACCENT, "look/shade", FONT, "look/opacity", "look/ink", "look/idle_dim"] {
        assert_eq!(old.value(key), Err(InvalidData));
        assert!(matches!(desk.reset_look(&old, key).result, Err(InvalidData)));
    }
    let sections = old.sections(&[], Lang::Zh);
    let blocked = |key: &str| sections.iter().flat_map(|s| &s.fields)
        .any(|field| field.key == key && !field.blocked.is_empty());
    assert!(blocked(ACCENT) && blocked(FONT) && !blocked(SIZE));
    assert!(heard.try_recv().is_err());
    raw["accent"] = json!(16777217);
    raw["opacity"] = json!(4);
    kept.set("look", &raw).unwrap();
    assert!(matches!(desk.edit_look(&old, ACCENT, &text("")).result, Err(Conflict)));
    assert!(matches!(desk.edit_look(&old, "look/opacity", &Number(95.0)).result, Err(Conflict)));
    let (now, _) = saved(desk.edit_look(&old, SIZE, &Number(105.0)));
    assert_eq!(now.value(ACCENT), Err(InvalidData));
    raw["font_scale"] = json!(1.05);
    assert_eq!(stored(&kept), Some(raw));
    assert_eq!(heard.try_iter().collect::<Vec<_>>(), ["look", "look"]);
    for broken in [Value::Null, json!([]), json!("unreadable")] {
        kept.set("look", &broken).unwrap();
        assert!(matches!(desk.read_look(), Err(InvalidData)));
        let failed = desk.reset_look(&now, SIZE);
        assert!(matches!(failed.result, Err(InvalidData)));
        assert!(matches!(failed.latest, Err(InvalidData)));
        assert_eq!(stored(&kept), Some(broken));
        assert_eq!(heard.try_iter().collect::<Vec<_>>(), ["look"]);
    }
}

fn replace_on_change(kept: &Preferences) {
    let once = Mutex::new(Some(kept.clone()));
    kept.on_change(move |_| {
        let other = once.lock().unwrap().take();
        if let Some(other) = other {
            other.set("look", &json!({"font_scale":1.2})).unwrap();
        }
    });
}

#[test]
fn a_new_choice_during_notification_is_returned_without_an_obsolete_undo() {
    let (_home, kept, desk) = setup();
    replace_on_change(&kept);
    let result = desk.edit_look(&desk.read_look().unwrap(), SIZE, &Number(110.0));
    assert!(matches!(result.result, Err(Conflict)));
    assert_eq!(result.latest.unwrap().value(SIZE), Ok(Number(120.0)));

    let (_, undo) = saved(desk.edit_look(&desk.read_look().unwrap(), SIZE, &Number(115.0)));
    let (_, next) = saved(desk.edit_look(&desk.read_look().unwrap(), SIZE, &Number(110.0)));
    replace_on_change(&kept);
    let result = next.undo();
    assert!(matches!(result.result, Err(Conflict)));
    let latest = result.latest.unwrap();
    assert_eq!(latest.value(SIZE), Ok(Number(120.0)));
    assert!(!undo.is_current(&latest));
}

#[test]
fn failed_writes_keep_the_previous_snapshot_and_do_not_notify() {
    let (home, kept, desk) = setup();
    let (old, undo) = saved(desk.edit_look(&desk.read_look().unwrap(), SIZE, &Number(115.0)));
    let heard = listen(&kept);
    let path = home.path().join("settings.json");
    std::fs::rename(&path, home.path().join("previous.json")).unwrap();
    std::fs::create_dir(path).unwrap();
    for failed in [desk.edit_look(&old, SIZE, &Number(110.0)), undo.undo()] {
        assert!(matches!(failed.result, Err(WriteFailed)));
        assert_eq!(failed.latest.unwrap().value(SIZE), Ok(Number(115.0)));
    }
    assert_eq!(stored(&kept), Some(json!({"font_scale":1.15})));
    assert!(heard.try_recv().is_err());
}
