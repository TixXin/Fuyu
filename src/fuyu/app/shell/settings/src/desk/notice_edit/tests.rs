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
            "sources_on":[["away","mail"],["rust","chat"],["rust","chat"],["a","news"]],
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
    raw["wishes"]["sources_on"] = json!([["away","mail"],["rust","chat"],["a","news"]]);
    raw["wishes"]["sources_off"] = json!([["node","chat"]]);
    assert_eq!(stored(&kept), raw);
    let follow = chat(NoticeSourceEdit {
        enabled: Some(None),
        mode: Some(None),
        ..Default::default()
    });
    assert_eq!(desk.edit_notices(&desk.notices().0, &follow), Ok(Saved));
    raw["wishes"]["sources_on"] = json!([["away","mail"],["a","news"]]);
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
fn damaged_data_is_never_overwritten_with_cleaned_defaults() {
    let (_home, kept, desk) = setup();
    let edit = NoticeEdit { pulse: Some(false), ..Default::default() };
    let heard = listen(&kept);
    for bad in [
        Value::Null, json!([]), json!({"paused":"private"}), json!({"panel_seconds":"3"}),
        json!({"mode":{"line":null}}), json!({"routes":[]}),
        json!({"routes":{"rust#chat":[]}}), json!({"routes":{"away#mail":{"mode":"future"}}}),
        json!({"wishes":null}), json!({"wishes":{"sources_on":[["a","b","c"]]}}),
        json!({"wishes":{"switches":{"away":[]}}}), json!({"wishes":{"order":[false]}}),
    ] {
        kept.set(NOTICES, &bad).unwrap();
        assert_eq!(desk.edit_notices(&desk.notices().0, &edit), Err(InvalidData));
        assert_eq!(stored(&kept), bad);
        assert_eq!(heard.try_iter().collect::<Vec<_>>(), [NOTICES]);
    }
    kept.set(NOTICES, &json!({})).unwrap();
    kept.set("island", &json!({"wishes":{"sources_off":false}})).unwrap();
    assert_eq!(desk.edit_notices(&Notices::default(), &edit), Err(InvalidData));
    assert_eq!(stored(&kept), json!({}));
    kept.set(NOTICES, &json!({"wishes":{}})).unwrap();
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
