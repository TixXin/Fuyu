use std::{fs, sync::Mutex};

use serde_json::{Value, json};

use super::{
    Conflict, InvalidData, NOTICES, NoticeEdit, NoticeSourceEdit, Notices, Saved, Source, Unavailable,
    Unchanged, WriteFailed, chat, listen, setup, stored,
};
use crate::{
    NoticeReceipt::{self, Rejected, Unknown, Written},
    NoticeSeconds::{Defaulted, Invalid, Stored, Unreadable},
};

fn seconds(value: u8) -> NoticeEdit {
    NoticeEdit { panel_seconds: Some(value), ..Default::default() }
}

#[test]
fn a_mode_change_before_the_write_rejects_even_a_matching_duration() {
    let (_home, kept, desk) = setup();
    kept.set(NOTICES, &json!({"mode":"panel","panel_seconds":6})).unwrap();
    let original = desk.notice_snapshot().unwrap();
    let heard = listen(&kept);
    for current in [
        json!({"mode":"banner","panel_seconds":6}),
        json!({"mode":"line","panel_seconds":4}),
    ] {
        kept.set(NOTICES, &current).unwrap();
        assert_eq!(heard.try_recv().unwrap(), NOTICES);
        let receipt = desk.edit_notices_with_receipt(&original, &seconds(4));
        assert_eq!(receipt, Rejected(Conflict));
        assert_eq!(receipt.result(), Err(Conflict));
        assert_eq!(stored(&kept), current);
        assert!(heard.try_recv().is_err());
    }
}

#[test]
fn a_callback_can_invalidate_verification_but_cannot_erase_the_write() {
    for (replacement, reason, duration) in [
        (json!({"mode":"line","panel_seconds":4}), Conflict, Stored(4)),
        (json!({"mode":"panel","panel_seconds":6}), Conflict, Stored(6)),
        (json!({"mode":"panel","panel_seconds":null}), InvalidData, Invalid),
    ] {
        let (home, kept, desk) = setup();
        kept.set(NOTICES, &json!({"mode":"panel","panel_seconds":6})).unwrap();
        let original = desk.notice_snapshot().unwrap();
        let heard = listen(&kept);
        let other = Mutex::new(Some((kept.clone(), replacement.clone())));
        let path = home.path().join("settings.json");
        kept.on_change(move |_| {
            let once = other.lock().unwrap().take();
            if let Some((kept, next)) = once {
                let disk: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
                assert_eq!(disk[NOTICES], json!({"mode":"panel","panel_seconds":4}));
                kept.set(NOTICES, &next).unwrap();
            }
        });
        let receipt = desk.edit_notices_with_receipt(&original, &seconds(4));
        assert_eq!(receipt, Written(Err(reason)));
        assert_eq!(receipt.result(), Err(reason));
        assert_eq!(desk.notice_snapshot().unwrap().panel_seconds(), duration);
        assert_eq!(stored(&kept), replacement);
        assert_eq!(heard.try_iter().collect::<Vec<_>>(), [NOTICES, NOTICES]);
    }
}

#[test]
fn a_pause_merges_once_and_an_already_matching_target_does_not_write() {
    let (_home, kept, desk) = setup();
    kept.set(NOTICES, &json!({"mode":"panel","panel_seconds":6})).unwrap();
    let original = desk.notice_snapshot().unwrap();
    let edit = seconds(4);
    kept.set(NOTICES, &json!({"mode":"panel","panel_seconds":6,"paused":true})).unwrap();
    let heard = listen(&kept);
    let receipt = desk.edit_notices_with_receipt(&original, &edit);
    assert_eq!(receipt, Written(Ok(())));
    assert_eq!(receipt.result(), Ok(Saved));
    assert_eq!(stored(&kept), json!({"mode":"panel","panel_seconds":4,"paused":true}));
    let after = desk.notice_snapshot().unwrap();
    assert_eq!(original.check_applied(&after, &edit), Ok(()));
    assert_eq!(after.panel_seconds(), Stored(4));
    assert_eq!(heard.try_iter().collect::<Vec<_>>(), [NOTICES]);
    assert_eq!(desk.edit_notices_with_receipt(&original, &edit), NoticeReceipt::Unchanged);
    assert!(heard.try_recv().is_err());
}

#[test]
fn a_missing_default_stays_absent_and_is_distinct_from_an_explicit_default() {
    let (home, kept, desk) = setup();
    let default = Notices::default().panel_seconds;
    let original = desk.notice_snapshot().unwrap();
    assert_eq!(original.panel_seconds(), Defaulted(default));
    let heard = listen(&kept);
    assert_eq!(desk.edit_notices_with_receipt(&original, &seconds(default)), NoticeReceipt::Unchanged);
    assert!(!home.path().join("settings.json").exists());
    kept.set(NOTICES, &json!({"panel_seconds":default})).unwrap();
    assert_eq!(desk.notice_snapshot().unwrap().panel_seconds(), Stored(default));
    let different = if default == 4 { 6 } else { 4 };
    assert_eq!(desk.edit_notices_with_receipt(&original, &seconds(different)), Rejected(Conflict));
    assert_eq!(heard.try_iter().collect::<Vec<_>>(), [NOTICES]);
}

#[test]
fn duration_reads_only_the_original_field_even_outside_panel_mode() {
    let (_home, kept, desk) = setup();
    let heard = listen(&kept);
    for (raw, expected) in [
        (json!({"mode":"line","panel_seconds":3,"paused":null}), Stored(3)),
        (json!({"mode":"banner","panel_seconds":10}), Stored(10)),
        (json!({"mode":"line"}), Defaulted(Notices::default().panel_seconds)),
        (json!({"panel_seconds":2}), Invalid),
        (json!({"panel_seconds":12}), Invalid),
        (json!({"panel_seconds":"4"}), Invalid),
        (Value::Null, Unreadable),
    ] {
        kept.set(NOTICES, &raw).unwrap();
        let original = desk.notice_snapshot().unwrap();
        assert_eq!(original.panel_seconds(), expected);
        if matches!(expected, Invalid | Unreadable) {
            assert_eq!(desk.edit_notices_with_receipt(&original, &seconds(10)), Rejected(InvalidData));
        }
        assert_eq!(stored(&kept), raw);
        assert_eq!(heard.try_iter().collect::<Vec<_>>(), [NOTICES]);
    }
}

#[test]
fn validation_and_missing_providers_precede_an_uncertain_storage_error() {
    let (home, kept, desk) = setup();
    let original = desk.notice_snapshot().unwrap();
    fs::create_dir(home.path().join("settings.json")).unwrap();
    let heard = listen(&kept);
    let mut edit = chat(NoticeSourceEdit { glow: Some(true), ..Default::default() });
    edit.panel_seconds = Some(11);
    assert_eq!(desk.edit_notices_with_receipt(&original, &edit), Rejected(InvalidData));
    edit.panel_seconds = Some(4);
    assert_eq!(desk.edit_notices_with_receipt(&original, &edit), Rejected(Unavailable));
    let change = NoticeEdit { paused: Some(!Notices::default().paused), ..Default::default() };
    let receipt = desk.edit_notices_with_receipt(&original, &change);
    assert_eq!(receipt, Unknown(WriteFailed));
    assert_eq!(receipt.result(), Err(WriteFailed));
    assert_eq!(kept.get::<Value>(NOTICES).unwrap(), None);
    assert!(heard.try_recv().is_err());
}

#[test]
fn an_old_result_does_not_identify_when_a_conflict_occurred() {
    assert_eq!(NoticeReceipt::from(Ok(Saved)), Written(Ok(())));
    assert_eq!(NoticeReceipt::from(Ok(Unchanged)), NoticeReceipt::Unchanged);
    for reason in [Conflict, InvalidData, Unavailable, WriteFailed] {
        assert_eq!(NoticeReceipt::from(Err(reason)), Unknown(reason));
    }
}
