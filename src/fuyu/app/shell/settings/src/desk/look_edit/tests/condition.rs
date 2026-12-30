use super::*;

const IDLE: &str = "look/idle_dim";
const TARGET: &str = "look/idle_dim_opacity";

struct Case {
    key: &'static str,
    parent: &'static str,
    required: bool,
    edit: FormValue,
    written: Value,
}

fn cases() -> [Case; 3] {
    [
        Case { key: SECONDS, parent: IDLE, required: true, edit: Number(45.0), written: json!(45.0) },
        Case { key: TARGET, parent: IDLE, required: true, edit: Number(50.0), written: json!(0.5) },
        Case { key: ACCENT, parent: FOLLOW, required: false, edit: color(9), written: json!(9) },
    ]
}

fn initial() -> Value {
    json!({
        "idle_dim":true, "idle_dim_seconds":30.4, "idle_dim_opacity":0.354,
        "accent_from_system":false, "accent":7, "future":{"keep":1}
    })
}

fn name(key: &str) -> &str {
    key.strip_prefix("look/").unwrap()
}

impl Case {
    fn send(&self, source: &dyn Source, original: &LookSnapshot, reset: bool) -> LookReceipt {
        if reset {
            source.reset_look(original, self.key)
        } else {
            source.edit_look(original, self.key, &self.edit)
        }
    }

    fn target(&self, mut raw: Value, reset: bool) -> Value {
        if reset {
            raw.as_object_mut().unwrap().remove(name(self.key));
        } else {
            raw[name(self.key)] = self.written.clone();
        }
        raw
    }
}

#[test]
fn either_snapshot_can_block_a_change_even_when_the_target_has_been_reached() {
    for row in cases() {
        assert_eq!(LookSnapshot::prerequisite(row.key), Some((row.parent, row.required)));
        for (parent, error) in [(json!(!row.required), Conflict), (Value::Null, InvalidData)] {
            let (_home, kept, desk) = setup();
            kept.set("look", &initial()).unwrap();
            let start = desk.read_look().unwrap().requiring_enabled();
            let mut blocked = initial();
            blocked[name(row.parent)] = parent;
            kept.set("look", &blocked).unwrap();
            let disabled = desk.read_look().unwrap().requiring_enabled();
            let heard = listen(&kept);
            for reset in [false, true] {
                let rejected = row.send(&desk, &start, reset);
                assert!(!rejected.written);
                assert_eq!(rejected.result.err(), Some(error));
                assert_eq!(rejected.latest.unwrap().same_raw(row.key, &start), Ok(true));
            }
            assert_eq!(stored(&kept), Some(blocked.clone()));
            assert!(heard.try_recv().is_err());

            kept.set("look", &initial()).unwrap();
            for reset in [false, true] {
                assert_eq!(row.send(&desk, &disabled, reset).result.err(), Some(error));
                let reached = row.target(blocked.clone(), reset);
                kept.set("look", &reached).unwrap();
                let skipped = row.send(&desk, &start, reset);
                assert!(!skipped.written);
                assert_eq!(skipped.result.err(), Some(error));
                assert_eq!(stored(&kept), Some(reached));
                kept.set("look", &initial()).unwrap();
            }
            assert_eq!(heard.try_iter().collect::<Vec<_>>(), ["look"; 5]);
        }
    }
}

#[test]
fn guarded_writes_keep_other_fields_and_undo_the_exact_row() {
    for row in cases() {
        for reset in [false, true] {
            let (_home, kept, desk) = setup();
            kept.set("look", &initial()).unwrap();
            let start = desk.read_look().unwrap().requiring_enabled();
            let mut before = initial();
            let other = if row.parent == IDLE { FOLLOW } else { IDLE };
            before[name(other)] = json!("bad");
            before["future"]["keep"] = json!(2);
            kept.set("look", &before).unwrap();
            let heard = listen(&kept);
            let (latest, undo) = saved(row.send(&desk, &start, reset));
            assert_eq!(stored(&kept), Some(row.target(before.clone(), reset)));
            assert_eq!(latest.is_explicit(row.key), Ok(!reset));
            let unchanged = row.send(&desk, &start, reset);
            assert!(!unchanged.written);
            assert!(matches!(unchanged.result, Ok(Unchanged)));
            assert_eq!(heard.try_iter().collect::<Vec<_>>(), ["look"]);
            assert!(matches!(undo.undo().result, Ok(Undone)));
            assert_eq!(stored(&kept), Some(before));
            assert_eq!(heard.try_iter().collect::<Vec<_>>(), ["look"]);
        }
    }
}

#[test]
fn a_switched_or_invalid_parent_stops_undo_even_if_the_child_was_restored() {
    for row in cases() {
        for reset in [false, true] {
            for (parent, error, restored) in [
                (json!(!row.required), Conflict, false),
                (json!(1), InvalidData, false),
                (json!(!row.required), Conflict, true),
            ] {
                let (_home, kept, desk) = setup();
                kept.set("look", &initial()).unwrap();
                let original = desk.read_look().unwrap().requiring_enabled();
                let (_, undo) = saved(row.send(&desk, &original, reset));
                let mut now = if restored { initial() } else { stored(&kept).unwrap() };
                now[name(row.parent)] = parent;
                kept.set("look", &now).unwrap();
                assert!(!undo.is_current(&desk.read_look().unwrap()));
                let heard = listen(&kept);
                assert_eq!(undo.undo().result.err(), Some(error));
                assert_eq!(stored(&kept), Some(now));
                assert!(heard.try_recv().is_err());
            }
        }
    }
}

#[test]
fn a_switch_during_notification_keeps_both_writes_without_reporting_success() {
    for row in cases() {
        for reset in [false, true] {
            for undoing in [false, true] {
                let (_home, kept, desk) = setup();
                kept.set("look", &initial()).unwrap();
                let start = desk.read_look().unwrap().requiring_enabled();
                let undo = undoing.then(|| saved(row.send(&desk, &start, reset)).1);
                let mut after = if undoing { initial() } else { row.target(initial(), reset) };
                after[name(row.parent)] = json!(!row.required);
                let heard = listen(&kept);
                replace_on_change(&kept, after.clone());
                let receipt = match undo {
                    Some(undo) => undo.undo(),
                    None => row.send(&desk, &start, reset),
                };
                assert!(receipt.written);
                assert!(matches!(receipt.result, Err(Conflict)));
                assert_eq!(receipt.latest.unwrap().value(row.parent), Ok(Flag(!row.required)));
                assert_eq!(stored(&kept), Some(after));
                assert_eq!(heard.try_iter().collect::<Vec<_>>(), ["look", "look"]);
            }
        }
    }
}

#[test]
fn a_malformed_switch_is_reported_before_and_after_writing() {
    let (_home, kept, desk) = setup();
    let original = desk.read_look().unwrap().requiring_enabled();
    kept.set("look", &json!({"accent_from_system":true})).unwrap();
    let blocked = desk.read_look().unwrap().requiring_enabled();
    kept.set("look", &json!({"accent_from_system":"false"})).unwrap();
    let heard = listen(&kept);
    assert!(matches!(desk.reset_look(&blocked, ACCENT).result, Err(InvalidData)));
    assert!(heard.try_recv().is_err());
    kept.set("look", &json!({})).unwrap();
    let broken = json!({"accent":9,"accent_from_system":null});
    replace_on_change(&kept, broken.clone());
    let receipt = desk.edit_look(&original, ACCENT, &color(9));
    assert!(receipt.written);
    assert!(matches!(receipt.result, Err(InvalidData)));
    assert_eq!(receipt.latest.unwrap().value(FOLLOW), Err(InvalidData));
    assert_eq!(stored(&kept), Some(broken));
    assert_eq!(heard.try_iter().collect::<Vec<_>>(), ["look"; 3]);
}

#[test]
fn a_plain_snapshot_and_the_returned_snapshot_still_allow_presets() {
    for row in cases() {
        let (_home, kept, desk) = setup();
        let mut blocked = initial();
        blocked[name(row.parent)] = json!(!row.required);
        kept.set("look", &blocked).unwrap();
        let original = desk.read_look().unwrap();
        let guarded = original.requiring_enabled();
        let value = original.value(row.key).unwrap();
        let rejected = desk.edit_look(&guarded, row.key, &value);
        assert!(matches!(rejected.result, Err(Conflict)));
        let heard = listen(&kept);
        assert!(matches!(desk.edit_look(&rejected.latest.unwrap(), row.key, &value).result, Ok(Unchanged)));
        let (now, undo) = saved(desk.edit_look(&original, row.key, &row.edit));
        assert_eq!(stored(&kept), Some(row.target(blocked.clone(), false)));
        let (_, restore) = saved(desk.reset_look(&now, row.key));
        assert!(matches!(restore.undo().result, Ok(Undone)));
        assert!(undo.is_current(&desk.read_look().unwrap()));
        assert!(matches!(undo.undo().result, Ok(Undone)));
        assert_eq!(stored(&kept), Some(blocked));
        assert_eq!(heard.try_iter().collect::<Vec<_>>(), ["look"; 4]);
    }
}

#[test]
fn retrying_the_original_request_after_a_write_failure_checks_the_switch_again() {
    let (home, kept, desk) = setup();
    kept.set("look", &initial()).unwrap();
    let original = desk.read_look().unwrap();
    let heard = listen(&kept);
    let path = home.path().join("settings.json");
    let previous = home.path().join("previous.json");
    std::fs::rename(&path, &previous).unwrap();
    std::fs::create_dir(&path).unwrap();
    for row in cases() {
        for reset in [false, true] {
            let failed = row.send(&desk, &original.requiring_enabled(), reset);
            assert!(!failed.written);
            assert!(matches!(failed.result, Err(WriteFailed)));
            assert_eq!(failed.latest.unwrap().same_raw(row.key, &original), Ok(true));
        }
    }
    assert!(heard.try_recv().is_err());
    std::fs::remove_dir(&path).unwrap();
    std::fs::rename(previous, path).unwrap();
    let mut changed = initial();
    changed["idle_dim"] = json!(false);
    changed["accent_from_system"] = json!(true);
    kept.set("look", &changed).unwrap();
    for row in cases() {
        for reset in [false, true] {
            let retry = row.send(&desk, &original.requiring_enabled(), reset);
            assert!(matches!(retry.result, Err(Conflict)));
        }
    }
    assert_eq!(stored(&kept), Some(changed));
    assert_eq!(heard.try_iter().collect::<Vec<_>>(), ["look"]);
}

#[test]
fn missing_switches_use_their_defaults_without_creating_look_or_copying_the_switch() {
    let (_home, kept, desk) = setup();
    let empty = desk.read_look().unwrap().requiring_enabled();
    let heard = listen(&kept);
    for key in [SECONDS, TARGET] {
        assert!(matches!(desk.edit_look(&empty, key, &Number(45.0)).result, Err(Conflict)));
        assert!(matches!(desk.reset_look(&empty, key).result, Err(Conflict)));
    }
    assert_eq!(stored(&kept), None);
    assert!(heard.try_recv().is_err());
    let (_, undo) = saved(desk.edit_look(&empty, ACCENT, &color(9)));
    assert_eq!(stored(&kept), Some(json!({"accent":9})));
    assert!(matches!(undo.undo().result, Ok(Undone)));
    assert_eq!(stored(&kept), None);
    assert_eq!(heard.try_iter().collect::<Vec<_>>(), ["look", "look"]);

    kept.set("look", &initial()).unwrap();
    let start = desk.read_look().unwrap().requiring_enabled();
    let (_, undo) = saved(desk.reset_look(&start, SECONDS));
    let mut without_switch = stored(&kept).unwrap();
    without_switch.as_object_mut().unwrap().remove("idle_dim");
    kept.set("look", &without_switch).unwrap();
    assert!(!undo.is_current(&desk.read_look().unwrap()));
    assert!(matches!(undo.undo().result, Err(Conflict)));
    assert!(matches!(desk.reset_look(&start, TARGET).result, Err(Conflict)));
    assert_eq!(stored(&kept), Some(without_switch));
    assert_eq!(heard.try_iter().collect::<Vec<_>>(), ["look"; 3]);
}

#[test]
fn an_explicit_false_and_a_missing_follow_switch_agree_for_reset_and_undo() {
    let implicit = json!({"accent":null});
    let explicit = json!({"accent":null,"accent_from_system":false});
    for (first, next) in [(&implicit, &explicit), (&explicit, &implicit)] {
        let (_home, kept, desk) = setup();
        kept.set("look", first).unwrap();
        let original = desk.read_look().unwrap().requiring_enabled();
        kept.set("look", next).unwrap();
        let heard = listen(&kept);
        let (latest, undo) = saved(desk.reset_look(&original, ACCENT));
        flags(&latest, ACCENT, false, false);
        let without_accent = |raw: &Value| {
            let mut other = raw.clone();
            other.as_object_mut().unwrap().remove("accent");
            other
        };
        assert_eq!(stored(&kept), Some(without_accent(next)));
        kept.set("look", &without_accent(first)).unwrap();
        assert!(undo.is_current(&desk.read_look().unwrap()));
        assert!(matches!(undo.undo().result, Ok(Undone)));
        assert_eq!(stored(&kept).as_ref(), Some(first));
        assert_eq!(heard.try_iter().collect::<Vec<_>>(), ["look"; 3]);
    }
}

#[test]
fn opting_in_still_compares_raw_children_and_only_their_own_fields() {
    let (_home, kept, desk) = setup();
    kept.set("look", &initial()).unwrap();
    let original = desk.read_look().unwrap().requiring_enabled();
    let mut newer = initial();
    newer["idle_dim_seconds"] = json!(30.1);
    newer["idle_dim_opacity"] = json!(0.351);
    kept.set("look", &newer).unwrap();
    let latest = desk.read_look().unwrap();
    let heard = listen(&kept);
    for key in [SECONDS, TARGET] {
        assert_eq!(latest.value(key), original.value(key));
        assert!(matches!(desk.edit_look(&original, key, &Number(45.0)).result, Err(Conflict)));
        assert!(matches!(desk.reset_look(&original, key).result, Err(Conflict)));
    }
    assert!(heard.try_recv().is_err());
    for key in [IDLE, FOLLOW, SIZE, FONT, "look/opacity", "look/ink"] {
        assert_eq!(LookSnapshot::prerequisite(key), None);
    }
    newer["idle_dim"] = Value::Null;
    newer["accent_from_system"] = json!("false");
    newer["font"] = json!("Missing");
    newer["face"] = json!("mono");
    kept.set("look", &newer).unwrap();
    let broken = desk.read_look().unwrap().requiring_enabled();
    assert!(matches!(desk.reset_look(&broken, "look/face").result, Err(InvalidKey)));
    let (_, undo) = saved(desk.reset_look(&broken, FONT));
    let mut cleared = newer.clone();
    for field in ["font", "face"] {
        cleared.as_object_mut().unwrap().remove(field);
    }
    assert_eq!(stored(&kept), Some(cleared));
    assert!(matches!(undo.undo().result, Ok(Undone)));
    assert_eq!(stored(&kept), Some(newer));
    assert_eq!(heard.try_iter().collect::<Vec<_>>(), ["look"; 3]);
}
