use serde_json::{Value, json};

use super::{
    Conflict, InvalidData, Mode, NOTICES, NoticeEdit, Saved, Source, Unchanged, listen, setup, stored,
};

fn duration(seconds: u8) -> NoticeEdit {
    NoticeEdit { panel_seconds: Some(seconds), ..Default::default() }
}

#[test]
fn leaving_panel_rejects_the_whole_edit_even_if_the_seconds_already_match() {
    let (_home, kept, desk) = setup();
    kept.set(NOTICES, &json!({"mode":"panel","panel_seconds":6})).unwrap();
    let original = desk.notice_snapshot().unwrap();
    let old = desk.notices().0;
    let edit = duration(4);
    let batch = NoticeEdit { paused: Some(true), ..duration(4) };
    let heard = listen(&kept);
    for current in [
        json!({"mode":"banner","panel_seconds":6,"routes":{"rust#chat":{"mode":"panel"}}}),
        json!({"mode":"line","panel_seconds":4}),
        json!({"panel_seconds":6}),
    ] {
        kept.set(NOTICES, &current).unwrap();
        let latest = desk.notice_snapshot().unwrap();
        assert_eq!(desk.edit_notices_from(&original, &edit), Err(Conflict));
        assert_eq!(desk.edit_notices(&old, &edit), Err(Conflict));
        assert_eq!(desk.edit_notices_from(&original, &batch), Err(Conflict));
        assert_eq!(original.check_applied(&latest, &edit), Err(Conflict));
        assert_eq!(stored(&kept), current);
        assert_eq!(heard.try_iter().collect::<Vec<_>>(), [NOTICES]);
    }
}

#[test]
fn retry_and_undo_depend_on_the_panel_seen_in_their_own_snapshot() {
    let (_home, kept, desk) = setup();
    kept.set(NOTICES, &json!({"mode":"panel","panel_seconds":6})).unwrap();
    let original = desk.notice_snapshot().unwrap();
    let edit = duration(4);
    let undo = duration(original.notices().0.panel_seconds);
    let mut current = json!({
        "mode":"panel","panel_seconds":6,"paused":true,"extra":7,
        "routes":{"node#chat":{"mode":"line"},"rust#chat":{"mode":"banner"}}
    });
    kept.set(NOTICES, &current).unwrap();
    let heard = listen(&kept);
    assert_eq!(desk.edit_notices_from(&original, &edit), Ok(Saved));
    let after = desk.notice_snapshot().unwrap();
    assert_eq!(original.check_applied(&after, &edit), Ok(()));
    assert_eq!(desk.edit_notices_from(&original, &edit), Ok(Unchanged));
    current["panel_seconds"] = json!(4);
    assert_eq!(stored(&kept), current);
    assert_eq!(heard.try_iter().collect::<Vec<_>>(), [NOTICES]);

    current["mode"] = json!("banner");
    kept.set(NOTICES, &current).unwrap();
    let latest = desk.notice_snapshot().unwrap();
    assert_eq!(original.check_applied(&latest, &edit), Err(Conflict));
    assert_eq!(desk.edit_notices_from(&original, &edit), Err(Conflict));
    assert_eq!(desk.edit_notices_from(&after, &undo), Err(Conflict));
    assert_eq!(stored(&kept), current);
    assert_eq!(heard.try_iter().collect::<Vec<_>>(), [NOTICES]);
}

#[test]
fn default_mode_allows_a_preset_and_an_explicit_panel_change_verifies_as_one_save() {
    let (_home, kept, desk) = setup();
    let island = json!({"wishes":{"order":["rust","node"],"extra":5}});
    kept.set("island", &island).unwrap();
    let original = desk.notice_snapshot().unwrap();
    let preset = duration(6);
    let heard = listen(&kept);
    assert_eq!(desk.edit_notices(&original.notices().0, &preset), Ok(Saved));
    let before = desk.notice_snapshot().unwrap();
    assert_eq!(original.check_applied(&before, &preset), Ok(()));
    assert_eq!(stored(&kept), json!({"panel_seconds":6}));
    assert_eq!(heard.try_iter().collect::<Vec<_>>(), [NOTICES]);

    let edit = NoticeEdit { mode: Some(Mode::Panel), ..duration(4) };
    assert_eq!(desk.edit_notices_from(&before, &edit), Ok(Saved));
    let after = desk.notice_snapshot().unwrap();
    assert_eq!(before.check_applied(&after, &edit), Ok(()));
    assert_eq!(desk.edit_notices_from(&before, &edit), Ok(Unchanged));
    assert_eq!(stored(&kept), json!({"mode":"panel","panel_seconds":4}));
    assert_eq!(heard.try_iter().collect::<Vec<_>>(), [NOTICES]);

    let restore = NoticeEdit { mode: Some(Mode::Banner), ..duration(6) };
    assert_eq!(desk.edit_notices_from(&after, &restore), Ok(Saved));
    assert_eq!(after.check_applied(&desk.notice_snapshot().unwrap(), &restore), Ok(()));
    assert_eq!(stored(&kept), json!({"mode":"banner","panel_seconds":6}));
    assert_eq!(kept.get::<Value>("island").unwrap(), Some(island));
    assert_eq!(heard.try_iter().collect::<Vec<_>>(), [NOTICES]);
}

#[test]
fn a_bad_mode_cannot_authorize_a_duration_change_but_does_not_block_pause() {
    let (_home, kept, desk) = setup();
    kept.set(NOTICES, &json!({"mode":"panel","panel_seconds":6})).unwrap();
    let original = desk.notice_snapshot().unwrap();
    let mut raw = json!({"mode":"future","panel_seconds":6,"routes":{"node#chat":false}});
    kept.set(NOTICES, &raw).unwrap();
    let bad = desk.notice_snapshot().unwrap();
    let heard = listen(&kept);
    let edit = duration(4);
    assert_eq!(desk.edit_notices_from(&original, &edit), Err(InvalidData));
    assert_eq!(desk.edit_notices_from(&bad, &edit), Err(InvalidData));
    assert_eq!(original.check_applied(&bad, &edit), Err(InvalidData));
    assert_eq!(stored(&kept), raw);
    assert!(heard.try_recv().is_err());

    let pause = NoticeEdit { paused: Some(true), ..Default::default() };
    assert_eq!(desk.edit_notices_from(&original, &pause), Ok(Saved));
    assert_eq!(original.check_applied(&desk.notice_snapshot().unwrap(), &pause), Ok(()));
    raw["paused"] = json!(true);
    assert_eq!(stored(&kept), raw);
    assert_eq!(heard.try_iter().collect::<Vec<_>>(), [NOTICES]);

    raw["mode"] = json!("panel");
    kept.set(NOTICES, &raw).unwrap();
    assert_eq!(desk.edit_notices_from(&bad, &edit), Err(InvalidData));
    assert_eq!(stored(&kept), raw);
    assert_eq!(heard.try_iter().collect::<Vec<_>>(), [NOTICES]);
}

#[test]
fn a_mode_change_after_the_write_reports_conflict_without_rolling_back() {
    let (_home, kept, desk) = setup();
    kept.set(NOTICES, &json!({"mode":"panel","panel_seconds":6})).unwrap();
    let original = desk.notice_snapshot().unwrap();
    let heard = listen(&kept);
    let other = std::sync::Mutex::new(Some(kept.clone()));
    kept.on_change(move |_| {
        let kept = other.lock().unwrap().take();
        if let Some(kept) = kept {
            let mut current = stored(&kept);
            assert_eq!(current, json!({"mode":"panel","panel_seconds":4}));
            current["mode"] = json!("line");
            kept.set(NOTICES, &current).unwrap();
        }
    });
    let edit = duration(4);
    assert_eq!(desk.edit_notices_from(&original, &edit), Err(Conflict));
    assert_eq!(stored(&kept), json!({"mode":"line","panel_seconds":4}));
    assert_eq!(heard.try_iter().collect::<Vec<_>>(), [NOTICES, NOTICES]);
}
