mod providers;
mod receipt;
mod seconds;

use std::sync::mpsc;

use app_kernel::Preferences;
use app_shell_core::arbiter::notices::{DEMOTIONS, Mode, NOTICES, Notices};
use serde_json::{Value, json};

use crate::{
    Desk, NoticeEdit,
    NoticeSave::{Saved, Unchanged},
    NoticeSaveError::{Conflict, InvalidData, Unavailable, WriteFailed},
    NoticeSourceEdit, NoticeSwitchEdit, Source, tests::source::Told,
};

fn setup() -> (tempfile::TempDir, Preferences, Desk) {
    let home = tempfile::tempdir().unwrap();
    let kept = Preferences::open(home.path().join("settings.json")).0;
    let desk = Desk::new(kept.clone());
    (home, kept, desk)
}

fn stored(kept: &Preferences) -> Value {
    kept.get(NOTICES).unwrap().unwrap()
}

fn listen(kept: &Preferences) -> mpsc::Receiver<String> {
    let (send, heard) = mpsc::channel();
    kept.on_change(move |part| send.send(part.to_owned()).unwrap());
    heard
}

fn chat(change: NoticeSourceEdit) -> NoticeEdit {
    NoticeEdit {
        sources: [(("rust".into(), "chat".into()), change)].into(),
        ..NoticeEdit::default()
    }
}

fn merge(
    parts: &mut Value,
    original: &super::Fields,
    edit: &NoticeEdit,
) -> Result<crate::NoticeSave, crate::NoticeSaveError> {
    super::merge(parts.as_object_mut().unwrap(), original, edit).map(|(result, _)| result)
}

#[test]
fn a_stale_page_keeps_the_islands_pause_and_notifies_once_per_save() {
    let (home, kept, desk) = setup();
    let island = json!({"scenes":{"quiet_in_fullscreen":true}});
    let limits = json!({"away":{"at":5,"dismissals":3}});
    kept.set("island", &island).unwrap();
    kept.set(DEMOTIONS, &limits).unwrap();
    let source: &dyn Source = &desk;
    let original = source.notices().0;
    desk.toggle_notices().unwrap();
    let heard = listen(&kept);
    let edit = NoticeEdit {
        mode: Some(Mode::Panel),
        panel_seconds: Some(10),
        quiet_button: Some(false),
        pulse: Some(false),
        ..NoticeEdit::default()
    };
    assert_eq!(source.edit_notices(&original, &edit), Ok(Saved));
    assert_eq!(source.edit_notices(&original, &edit), Ok(Unchanged));
    assert_eq!(heard.try_iter().collect::<Vec<_>>(), [NOTICES]);
    let again = Preferences::open(home.path().join("settings.json")).0;
    assert_eq!(stored(&again), json!({
        "paused":true, "mode":"panel", "panel_seconds":10, "quiet_button":false, "pulse":false
    }));
    assert_eq!(again.get::<Value>("island").unwrap(), Some(island));
    assert_eq!(again.get::<Value>(DEMOTIONS).unwrap(), Some(limits));
    let resume = NoticeEdit { paused: Some(false), panel_seconds: Some(3), ..Default::default() };
    assert_eq!(source.edit_notices(&source.notices().0, &resume), Ok(Saved));
    let now = source.notices().0;
    assert!(!now.paused);
    assert_eq!((now.mode, now.panel_seconds), (Mode::Panel, 3));
}

#[test]
fn same_named_sources_keep_separate_overrides_lights_and_unknown_fields() {
    let (_home, kept, desk) = setup();
    let mut raw = json!({
        "future":{"flags":[1,2]},
        "wishes":{
            "sources_on":[["away","mail"],["away","mail"],["a","news"]],
            "sources_off":[["node","chat"],["rust","chat"]],
            "future":17
        },
        "routes":{
            "node#chat":{"mode":"panel","glow":true},
            "rust#chat":{"mode":"banner","extra":{"strength":2}},
            "away#mail":{"flash":true}
        }
    });
    kept.set(NOTICES, &raw).unwrap();
    let original = desk.notices().0;
    let same = chat(NoticeSourceEdit { enabled: Some(Some(false)), ..Default::default() });
    let heard = listen(&kept);
    assert_eq!(desk.edit_notices(&original, &same), Ok(Unchanged));
    assert_eq!(stored(&kept), raw);
    assert!(heard.try_recv().is_err());
    raw["routes"]["rust#chat"]["tint"] = json!(true);
    raw["routes"]["rust#chat"]["extra"]["strength"] = json!(3);
    kept.set(NOTICES, &raw).unwrap();
    let edit = chat(NoticeSourceEdit {
        enabled: Some(Some(true)),
        mode: Some(Some(Mode::Line)),
        glow: Some(true),
        flash: Some(true),
        ..Default::default()
    });
    assert_eq!(desk.edit_notices(&original, &edit), Ok(Saved));
    assert_eq!(desk.edit_notices(&original, &edit), Ok(Unchanged));
    raw["routes"]["rust#chat"] = json!({
        "mode":"line","glow":true,"flash":true,"tint":true,"extra":{"strength":3}
    });
    raw["wishes"]["sources_on"] = json!([["away","mail"],["away","mail"],["a","news"],["rust","chat"]]);
    raw["wishes"]["sources_off"] = json!([["node","chat"]]);
    assert_eq!(stored(&kept), raw);
    let follow = chat(NoticeSourceEdit {
        enabled: Some(None),
        mode: Some(None),
        ..Default::default()
    });
    assert_eq!(desk.edit_notices(&desk.notices().0, &follow), Ok(Saved));
    raw["wishes"]["sources_on"] = json!([["away","mail"],["away","mail"],["a","news"]]);
    raw["routes"]["rust#chat"]["mode"] = Value::Null;
    assert_eq!(stored(&kept), raw);
    let off = chat(NoticeSourceEdit { enabled: Some(Some(false)), ..Default::default() });
    assert_eq!(desk.edit_notices(&desk.notices().0, &off), Ok(Saved));
    raw["wishes"]["sources_off"] = json!([["node","chat"],["rust","chat"]]);
    assert_eq!(stored(&kept), raw);
}

#[test]
fn a_batch_moves_only_selected_sources_between_lists_and_keeps_uncleaned_values() {
    let (_home, kept, desk) = setup();
    let island = json!({"wishes":{
        "order":["away","away","rust"],
        "sources_on":[["rust","chat"],["away","other"]],
        "sources_off":[["node","chat"]],
        "future":42
    }});
    kept.set("island", &island).unwrap();
    kept.set(NOTICES, &json!({"panel_seconds":12})).unwrap();
    let old = desk.notices().0;
    let mut edit = chat(NoticeSourceEdit { enabled: Some(None), ..Default::default() });
    edit.mode = Some(Mode::Line);
    edit.sources.insert(("node".into(), "chat".into()), NoticeSourceEdit {
        enabled: Some(Some(true)),
        mode: Some(Some(Mode::Panel)),
        ..Default::default()
    });
    edit.sources.insert(("node".into(), "news".into()), NoticeSourceEdit {
        enabled: Some(Some(false)),
        ..Default::default()
    });
    edit.switches.insert("rust".into(), NoticeSwitchEdit {
        interrupts: Some(false),
        busy: Some(false),
        holds: Some(true),
        ..Default::default()
    });
    let heard = listen(&kept);
    assert_eq!(desk.edit_notices(&old, &edit), Ok(Saved));
    assert_eq!(desk.edit_notices(&old, &edit), Ok(Unchanged));
    assert_eq!(heard.try_iter().collect::<Vec<_>>(), [NOTICES]);
    assert_eq!(stored(&kept), json!({
        "mode":"line", "panel_seconds":12,
        "routes":{"node#chat":{"mode":"panel"}},
        "wishes":{
            "order":["away","away","rust"],
            "sources_on":[["away","other"],["node","chat"]],
            "sources_off":[["node","news"]],
            "switches":{"rust":{"interrupts":false,"busy":false,"holds":true}},
            "future":42
        }
    }));
    assert_eq!(kept.get::<Value>("island").unwrap(), Some(island));
}

#[test]
fn conflicting_mode_route_source_or_order_rejects_the_whole_group() {
    let (_home, kept, desk) = setup();
    let old = desk.notices().0;
    let latest = json!({
        "mode":"line",
        "routes":{"rust#chat":{"mode":"banner"}},
        "wishes":{"sources_on":[["rust","chat"]], "order":["away","node"]}
    });
    kept.set(NOTICES, &latest).unwrap();
    let heard = listen(&kept);
    for mut edit in [
        NoticeEdit { mode: Some(Mode::Panel), ..Default::default() },
        chat(NoticeSourceEdit { mode: Some(Some(Mode::Panel)), ..Default::default() }),
        chat(NoticeSourceEdit { enabled: Some(Some(false)), glow: Some(true), ..Default::default() }),
        NoticeEdit { order: Some(vec!["node".into(), "away".into()]), ..Default::default() },
    ] {
        edit.paused = Some(true);
        edit.switches.entry("node".into()).or_default().lights = Some(false);
        assert_eq!(desk.edit_notices(&old, &edit), Err(Conflict));
        assert_eq!(stored(&kept), latest);
    }
    assert!(heard.try_recv().is_err());
}

#[test]
fn only_a_real_wish_change_copies_the_latest_legacy_values_even_with_no_plugins() {
    let (_home, kept, desk) = setup();
    let mut island = json!({
        "wishes":{
            "order":["rust","away","node"],
            "sources_on":[["node","chat"]],
            "switches":{"rust":{"busy":false,"extra":3},"away":{"lights":false}},
            "future":{"value":4}
        }
    });
    kept.set("island", &island).unwrap();
    assert!(desk.notice_sources().is_empty());
    let old = desk.notices().0;
    let route = chat(NoticeSourceEdit { tint: Some(true), ..Default::default() });
    assert_eq!(desk.edit_notices(&old, &route), Ok(Saved));
    let same = NoticeEdit {
        switches: [("rust".into(), NoticeSwitchEdit { busy: Some(false), ..Default::default() })].into(),
        ..Default::default()
    };
    assert_eq!(desk.edit_notices(&old, &same), Ok(Unchanged));
    assert_eq!(stored(&kept), json!({"routes":{"rust#chat":{"tint":true}}}));
    island["wishes"]["sources_off"] = json!([["away","mail"]]);
    island["wishes"]["switches"]["rust"]["busy"] = json!(true);
    kept.set("island", &island).unwrap();
    let heard = listen(&kept);
    let edit = NoticeEdit {
        switches: [("rust".into(), NoticeSwitchEdit { lights: Some(false), ..Default::default() })].into(),
        ..Default::default()
    };
    assert_eq!(desk.edit_notices(&old, &edit), Ok(Saved));
    let mut wishes = island["wishes"].clone();
    wishes["switches"]["rust"]["lights"] = json!(false);
    assert_eq!(stored(&kept)["wishes"], wishes);
    assert_eq!(kept.get::<Value>("island").unwrap(), Some(island));
    let order = NoticeEdit {
        order: Some(vec!["node".into(), "rust".into()]),
        ..Default::default()
    };
    assert_eq!(desk.edit_notices(&old, &order), Ok(Saved));
    wishes["order"] = json!(["node","away","rust"]);
    let empty = NoticeEdit { order: Some(Vec::new()), ..Default::default() };
    assert_eq!(desk.edit_notices(&old, &empty), Ok(Unchanged));
    assert_eq!(stored(&kept)["wishes"], wishes);
    assert_eq!(heard.try_iter().collect::<Vec<_>>(), [NOTICES, NOTICES]);
}

#[test]
fn damaged_targets_are_refused_and_other_fields_can_still_change() {
    let (_home, kept, desk) = setup();
    let edit = NoticeEdit { pulse: Some(false), ..Default::default() };
    let heard = listen(&kept);
    for bad in [Value::Null, json!([]), json!({"pulse":null})] {
        kept.set(NOTICES, &bad).unwrap();
        assert_eq!(desk.edit_notices(&desk.notices().0, &edit), Err(InvalidData));
        assert_eq!(stored(&kept), bad);
        assert_eq!(heard.try_iter().collect::<Vec<_>>(), [NOTICES]);
    }
    let route = chat(NoticeSourceEdit { mode: Some(None), ..Default::default() });
    let on = chat(NoticeSourceEdit { enabled: Some(Some(true)), ..Default::default() });
    let switch = NoticeEdit {
        switches: [("away".into(), NoticeSwitchEdit { lights: Some(false), ..Default::default() })].into(),
        ..Default::default()
    };
    for (mut bad, mut target) in [
        (json!({"paused":"private"}), NoticeEdit { paused: Some(false), ..Default::default() }),
        (json!({"panel_seconds":"3"}), NoticeEdit { panel_seconds: Some(7), ..Default::default() }),
        (json!({"mode":{"line":null}}), NoticeEdit { mode: Some(Mode::Line), ..Default::default() }),
        (json!({"routes":[]}), route.clone()),
        (json!({"routes":{"rust#chat":[]}}), route.clone()),
        (json!({"routes":{"rust#chat":{"mode":"future"}}}), route),
        (json!({"wishes":null}), on.clone()),
        (json!({"wishes":{"sources_on":[["a","b","c"]]}}), on),
        (json!({"wishes":{"switches":{"away":[]}}}), switch),
        (json!({"wishes":{"order":[false]}}), NoticeEdit { order: Some(vec!["a".into()]), ..Default::default() }),
    ] {
        kept.set(NOTICES, &bad).unwrap();
        let old = desk.notices().0;
        target.pulse = Some(false);
        assert_eq!(desk.edit_notices(&old, &target), Err(InvalidData));
        assert_eq!(stored(&kept), bad);
        assert_eq!(heard.try_iter().collect::<Vec<_>>(), [NOTICES]);
        assert_eq!(desk.edit_notices(&old, &edit), Ok(Saved));
        bad["pulse"] = json!(false);
        assert_eq!(stored(&kept), bad);
        assert_eq!(heard.try_iter().collect::<Vec<_>>(), [NOTICES]);
    }
    kept.set(NOTICES, &json!({})).unwrap();
    kept.set("island", &json!({"wishes":{"sources_off":false}})).unwrap();
    let change = chat(NoticeSourceEdit { enabled: Some(None), ..Default::default() });
    assert_eq!(desk.edit_notices(&Notices::default(), &change), Err(InvalidData));
    assert_eq!(stored(&kept), json!({}));
    kept.set(NOTICES, &json!({"wishes":{}})).unwrap();
    assert_eq!(desk.edit_notices(&Notices::default(), &change), Ok(Unchanged));
    assert_eq!(desk.edit_notices(&Notices::default(), &edit), Ok(Saved));
}

#[test]
fn invalid_input_and_write_failures_leave_memory_and_listeners_untouched() {
    let (home, kept, desk) = setup();
    let heard = listen(&kept);
    let old = desk.notices().0;
    let path = home.path().join("settings.json");
    for mut edit in [
        NoticeEdit { panel_seconds: Some(2), ..Default::default() },
        NoticeEdit { panel_seconds: Some(11), ..Default::default() },
        NoticeEdit { order: Some(vec!["a".into(), "a".into()]), ..Default::default() },
        NoticeEdit {
            sources: [(("rust#part".into(), "chat".into()), NoticeSourceEdit::default())].into(),
            ..Default::default()
        },
    ] {
        edit.paused = Some(true);
        assert_eq!(desk.edit_notices(&old, &edit), Err(InvalidData));
    }
    assert_eq!(desk.edit_notices(&old, &NoticeEdit::default()), Ok(Unchanged));
    assert!(!path.exists());
    std::fs::create_dir(path).unwrap();
    let edit = chat(NoticeSourceEdit { enabled: Some(Some(true)), ..Default::default() });
    let unsupported: &dyn Source = &Told::default();
    assert_eq!(unsupported.edit_notices(&old, &edit), Err(Unavailable));
    assert_eq!(desk.edit_notices(&old, &edit), Err(WriteFailed));
    assert_eq!(kept.get::<Value>(NOTICES).unwrap(), None);
    assert!(heard.try_recv().is_err());
}

#[test]
fn cleaned_panel_times_cannot_hide_an_intervening_edit_or_claim_a_valid_target() {
    let (_home, kept, desk) = setup();
    let source: &dyn Source = &desk;
    kept.set(NOTICES, &json!({"panel_seconds":12})).unwrap();
    let snapshot = source.notice_snapshot().unwrap();
    let old = source.notices().0;
    assert_eq!(snapshot.notices(), (old.clone(), None));
    assert_eq!(old.panel_seconds, 10);
    kept.set(NOTICES, &json!({"panel_seconds":11})).unwrap();
    let heard = listen(&kept);
    let eleven = source.notice_snapshot().unwrap();
    for seconds in [9, 10] {
        let edit = NoticeEdit { panel_seconds: Some(seconds), ..Default::default() };
        assert_eq!(source.edit_notices_from(&snapshot, &edit), Err(Conflict));
        assert_eq!(source.edit_notices(&old, &edit), Err(Conflict));
        assert_eq!(snapshot.check_applied(&eleven, &edit), Err(Conflict));
        assert_eq!(source.edit_notices_from(&eleven, &edit), Err(InvalidData));
    }
    assert_eq!(stored(&kept), json!({"panel_seconds":11}));
    assert!(heard.try_recv().is_err());
    let edit = NoticeEdit { panel_seconds: Some(9), ..Default::default() };
    kept.set(NOTICES, &json!({"panel_seconds":10})).unwrap();
    assert_eq!(source.edit_notices_from(&snapshot, &edit), Err(Conflict));
    let confirmed = source.notice_snapshot().unwrap();
    assert_eq!(source.edit_notices_from(&confirmed, &edit), Ok(Saved));
    assert_eq!(source.edit_notices_from(&snapshot, &edit), Ok(Unchanged));
    assert_eq!(heard.try_iter().collect::<Vec<_>>(), [NOTICES, NOTICES]);
}

#[test]
fn absent_defaults_are_distinct_from_a_new_explicit_value_but_valid_targets_do_not_write() {
    let (_home, kept, desk) = setup();
    let original = desk.notice_snapshot().unwrap();
    let pause = NoticeEdit { paused: Some(true), ..Default::default() };
    let mode = NoticeEdit { mode: Some(Mode::Banner), ..Default::default() };
    let heard = listen(&kept);
    assert_eq!(desk.edit_notices_from(&original, &mode), Ok(Unchanged));
    assert!(kept.get::<Value>(NOTICES).unwrap().is_none());
    kept.set(NOTICES, &json!({"paused":false})).unwrap();
    assert_eq!(desk.edit_notices_from(&original, &pause), Err(Conflict));
    desk.toggle_notices().unwrap();
    assert_eq!(desk.edit_notices_from(&original, &pause), Ok(Unchanged));
    let change = NoticeEdit { mode: Some(Mode::Line), ..Default::default() };
    assert_eq!(desk.edit_notices_from(&original, &change), Ok(Saved));
    let after = desk.notice_snapshot().unwrap();
    assert_eq!(original.check_applied(&after, &change), Ok(()));
    assert_eq!(stored(&kept), json!({"paused":true,"mode":"line"}));
    assert_eq!(heard.try_iter().collect::<Vec<_>>(), [NOTICES, NOTICES, NOTICES]);
    kept.set(NOTICES, &json!({"paused":true,"mode":"panel"})).unwrap();
    let changed = desk.notice_snapshot().unwrap();
    assert_eq!(original.check_applied(&changed, &change), Err(Conflict));
    assert_eq!(desk.edit_notices_from(&after, &mode), Err(Conflict));
    assert_eq!(desk.notices().0.mode, Mode::Panel);
}

#[test]
fn bad_pause_does_not_turn_into_an_island_toggle_or_prevent_independent_changes() {
    let (_home, kept, desk) = setup();
    let raw = json!({"paused":"no","routes":{"bad":null},"future":{"flag":0}});
    kept.set(NOTICES, &raw).unwrap();
    let old = desk.notice_snapshot().unwrap();
    let heard = listen(&kept);
    assert!(old.notices().1.is_some());
    assert!(desk.toggle_notices().is_err());
    for paused in [false, true] {
        let edit = NoticeEdit { paused: Some(paused), pulse: Some(false), ..Default::default() };
        assert_eq!(desk.edit_notices_from(&old, &edit), Err(InvalidData));
    }
    assert_eq!(stored(&kept), raw);
    assert!(heard.try_recv().is_err());
    let mode = NoticeEdit { mode: Some(Mode::Panel), ..Default::default() };
    assert_eq!(desk.edit_notices_from(&old, &mode), Ok(Saved));
    let mut expected = raw;
    expected["mode"] = json!("panel");
    assert_eq!(stored(&kept), expected);
    assert_eq!(heard.try_iter().collect::<Vec<_>>(), [NOTICES]);
}

#[test]
fn an_ambiguous_source_or_order_cannot_be_rewritten_from_a_cleaned_view() {
    let (_home, kept, desk) = setup();
    let raw = json!({"wishes":{
        "order":["rust","node","rust"],
        "sources_on":[["rust","chat"],["rust","chat"]],
        "sources_off":[["rust","chat"]]
    }});
    kept.set(NOTICES, &raw).unwrap();
    let old = desk.notices().0;
    assert_eq!(old.wishes.order, ["rust", "node"]);
    assert!(old.wishes.sources_on.is_empty());
    let heard = listen(&kept);
    for enabled in [Some(false), Some(true), None] {
        let edit = chat(NoticeSourceEdit { enabled: Some(enabled), glow: Some(true), ..Default::default() });
        assert_eq!(desk.edit_notices(&old, &edit), Err(Conflict));
    }
    let order = NoticeEdit { order: Some(vec!["node".into(), "rust".into()]), ..Default::default() };
    assert_eq!(desk.edit_notices(&old, &order), Err(Conflict));
    assert_eq!(stored(&kept), raw);
    assert!(heard.try_recv().is_err());
    let other = chat(NoticeSourceEdit { flash: Some(true), ..Default::default() });
    assert_eq!(desk.edit_notices(&old, &other), Ok(Saved));
    assert_eq!(stored(&kept)["wishes"], raw["wishes"]);
}

#[test]
fn inherited_choices_are_read_with_their_notice_fields_and_only_missing_wishes_inherit() {
    let (_home, kept, desk) = setup();
    let island = json!({"wishes":{"order":["node","rust"],"future":5}});
    kept.set("island", &island).unwrap();
    kept.set(NOTICES, &json!({"mode":"line"})).unwrap();
    let old = desk.notice_snapshot().unwrap();
    for own in [json!({}), Value::Null] {
        kept.set(NOTICES, &json!({"mode":"panel","wishes":own})).unwrap();
        let next = desk.notice_snapshot().unwrap();
        let (shown, trouble) = next.notices();
        assert_eq!(shown.mode, Mode::Panel);
        assert!(shown.wishes.order.is_empty());
        assert_eq!(trouble.is_some(), own.is_null());
        assert_eq!(desk.notices(), (shown, trouble));
    }
    assert_eq!(old.notices().0.mode, Mode::Line);
    assert_eq!(old.notices().0.wishes.order, ["node", "rust"]);
    assert_eq!(kept.get::<Value>("island").unwrap(), Some(island));
}

#[test]
fn unsupported_sources_and_an_unready_kernel_cannot_authorize_a_source_edit() {
    let (_home, kept, desk) = setup();
    let source: &dyn Source = &desk;
    let old = source.notice_snapshot().unwrap();
    assert!(old.sources().is_none());
    assert_eq!(old.source_state("rust", "chat"), crate::NoticeSourceState::NoKernel);
    let mut edit = chat(NoticeSourceEdit { enabled: Some(Some(false)), ..Default::default() });
    edit.paused = Some(true);
    let unsupported: &dyn Source = &Told::default();
    assert!(unsupported.notice_snapshot().is_none());
    assert_eq!(unsupported.edit_notices_from(&old, &edit), Err(Unavailable));
    assert_eq!(source.edit_notices_from(&old, &edit), Err(Unavailable));
    assert!(kept.get::<Value>(NOTICES).unwrap().is_none());
}

#[test]
fn failed_and_superseded_guarded_writes_do_not_report_success() {
    let (home, kept, desk) = setup();
    let old = desk.notice_snapshot().unwrap();
    let path = home.path().join("settings.json");
    std::fs::create_dir(&path).unwrap();
    let heard = listen(&kept);
    let edit = NoticeEdit { mode: Some(Mode::Panel), ..Default::default() };
    assert_eq!(desk.edit_notices_from(&old, &edit), Err(WriteFailed));
    assert!(kept.get::<Value>(NOTICES).unwrap().is_none());
    assert!(heard.try_recv().is_err());
    std::fs::remove_dir(path).unwrap();
    let other = std::sync::Mutex::new(Some(kept.clone()));
    kept.on_change(move |_| {
        let kept = other.lock().unwrap().take();
        if let Some(kept) = kept {
            kept.set(NOTICES, &json!({"mode":"line"})).unwrap();
        }
    });
    assert_eq!(desk.edit_notices_from(&old, &edit), Err(Conflict));
    assert_eq!(stored(&kept), json!({"mode":"line"}));
    assert_eq!(heard.try_iter().collect::<Vec<_>>(), [NOTICES, NOTICES]);
}

#[test]
fn a_raw_edit_distinguishes_migration_from_an_unchanged_inherited_source() {
    let mut parts = json!({"island":{"wishes":{"sources_off":[["rust","chat"]],"future":7}}});
    let before = super::Fields::read(parts.as_object().unwrap());
    let edit = chat(NoticeSourceEdit { enabled: Some(Some(true)), ..Default::default() });
    let mut migrated = parts.clone();
    migrated[NOTICES] = json!({"wishes":{"sources_off":[["rust","chat"]]}});
    let unchanged = migrated.clone();
    assert_eq!(merge(&mut migrated, &before, &edit), Err(Conflict));
    assert_eq!(migrated, unchanged);
    parts["island"]["wishes"]["sources_on"] = json!([["node","chat"]]);
    parts["island"]["wishes"]["future"] = json!(8);
    let island = parts["island"].clone();
    assert_eq!(merge(&mut parts, &before, &edit), Ok(Saved));
    assert_eq!(parts[NOTICES], json!({"wishes":{
        "sources_off":[], "sources_on":[["node","chat"],["rust","chat"]], "future":8
    }}));
    assert_eq!(parts["island"], island);
    assert_eq!(merge(&mut parts, &before, &edit), Ok(Unchanged));
}

#[test]
fn uncleaned_source_counts_and_order_are_checked_before_any_member_of_a_batch_is_written() {
    let original = json!({"notices":{"wishes":{
        "order":["rust","node"],"sources_off":[["rust","chat"]]
    }}});
    let before = super::Fields::read(original.as_object().unwrap());
    let change = chat(NoticeSourceEdit { enabled: Some(Some(true)), ..Default::default() });
    let order = NoticeEdit { order: Some(vec!["node".into(),"rust".into()]), ..Default::default() };
    for (key, raw, mut edit) in [
        ("sources_on", json!([["rust","chat"]]), change.clone()),
        ("sources_off", json!([["rust","chat"],["rust","chat"]]), change),
        ("order", json!(["rust","rust","node"]), order),
    ] {
        let mut parts = original.clone();
        parts[NOTICES]["wishes"][key] = raw;
        let latest = super::Fields::read(parts.as_object().unwrap());
        assert_eq!(before.display(), latest.display());
        let saved = parts.clone();
        edit.mode = Some(Mode::Line);
        assert_eq!(merge(&mut parts, &before, &edit), Err(Conflict));
        assert_eq!(merge(&mut parts, &latest, &edit), Err(InvalidData));
        assert_eq!(parts, saved);
    }
}

#[test]
fn explicit_route_and_plugin_defaults_are_not_missing_and_unrelated_damage_stays_in_place() {
    let mut parts = json!({"notices":{
        "routes":{"rust#chat":{"extra":7,"glow":"bad"},"away#mail":false},
        "wishes":{"switches":{"rust":{"extra":9},"away":[]}}
    }});
    let old = super::Fields::read(parts.as_object().unwrap());
    parts[NOTICES]["routes"]["rust#chat"]["mode"] = Value::Null;
    parts[NOTICES]["wishes"]["switches"]["rust"]["busy"] = json!(true);
    let route = chat(NoticeSourceEdit { mode: Some(Some(Mode::Panel)), ..Default::default() });
    let switch = NoticeEdit {
        switches: [("rust".into(), NoticeSwitchEdit { busy: Some(false), ..Default::default() })].into(),
        ..Default::default()
    };
    let mut expected = parts.clone();
    for edit in [route, switch] {
        assert_eq!(merge(&mut parts, &old, &edit), Err(Conflict));
        assert_eq!(parts, expected);
    }
    let independent = chat(NoticeSourceEdit { tint: Some(true), ..Default::default() });
    assert_eq!(merge(&mut parts, &old, &independent), Ok(Saved));
    expected[NOTICES]["routes"]["rust#chat"]["tint"] = json!(true);
    assert_eq!(parts, expected);
}

#[test]
fn undo_uses_the_confirmed_post_save_snapshot_not_a_later_equal_default() {
    let (_home, kept, desk) = setup();
    kept.set(NOTICES, &json!({"paused":true})).unwrap();
    let original = desk.notice_snapshot().unwrap();
    let resume = NoticeEdit { paused: Some(false), ..Default::default() };
    let undo = NoticeEdit { paused: Some(original.notices().0.paused), ..Default::default() };
    assert_eq!(desk.edit_notices_from(&original, &resume), Ok(Saved));
    let after = desk.notice_snapshot().unwrap();
    assert_eq!(original.check_applied(&after, &resume), Ok(()));
    kept.set(NOTICES, &json!({})).unwrap();
    let later = desk.notice_snapshot().unwrap();
    assert_eq!(after.notices(), later.notices());
    assert_eq!(original.check_applied(&later, &resume), Err(Conflict));
    assert_eq!(desk.edit_notices_from(&after, &undo), Err(Conflict));
    assert_eq!(stored(&kept), json!({}));
}
