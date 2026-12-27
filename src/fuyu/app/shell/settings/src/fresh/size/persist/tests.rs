use std::sync::mpsc;

use super::*;
use crate::{fresh::size::Geometry, tests::source::Told};

const A: Dimensions = (920.0, 640.0);
const B: Dimensions = (960.0, 670.0);
const C: Dimensions = (1000.0, 720.0);

fn setup(raw: Option<Value>) -> (tempfile::TempDir, Preferences, mpsc::Receiver<()>) {
    let folder = tempfile::tempdir().unwrap();
    let kept = Preferences::open(folder.path().join("settings.json")).0;
    if let Some(raw) = raw {
        kept.set(SIZES, &raw).unwrap();
    }
    let (sent, writes) = mpsc::channel();
    kept.on_change(move |part| {
        if part == SIZES {
            sent.send(()).unwrap();
        }
    });
    (folder, kept, writes)
}

fn raw(kept: &Preferences) -> Option<Value> {
    kept.get(SIZES).unwrap()
}

fn frame(last: Dimensions, x: f32, screen: &str) -> Geometry {
    Geometry { last: Some(last), spot: Some(Spot { at: (x, 30.0), screen: screen.into() }) }
}

fn open(kept: &Preferences) -> Sizes {
    let mut sizes = Sizes::load(kept);
    sizes.opened = frame(A, 20.0, "one");
    if !sizes.stay {
        sizes.opened.spot = None;
    }
    sizes
}

fn close(sizes: &mut Sizes, kept: &Preferences) {
    if let Some(write) = sizes.rest(SIZES, kept) {
        let source = Told::default();
        assert_eq!(write(&source), Ok(None));
        assert!(source.take().is_empty());
    }
}

#[test]
fn late_close_cannot_restore_a_deleted_entry_or_move_after_remembering_was_disabled() {
    let start = json!({"saved":[A,B], "stay":true, "last":A, "spot":{"at":[20,30],"screen":"one"}});
    let (_folder, kept, writes) = setup(Some(start));
    let mut older = open(&kept);
    older.observed(frame(A, -800.0, "two"));
    let late = older.rest(SIZES, &kept).unwrap();
    let mut newer = open(&kept);
    newer.edit_saved(&[A, B], vec![A]).unwrap().unwrap().write(&kept).unwrap();
    newer.turn().unwrap().write(&kept).unwrap();
    assert_eq!(late(&Told::default()), Ok(None));
    close(&mut older, &kept);
    close(&mut newer, &kept);
    assert_eq!(writes.try_iter().count(), 2);
    assert_eq!(raw(&kept), Some(json!({"saved":[A], "stay":false, "last":A, "spot":{"at":[20,30],"screen":"one"}})));
}

#[test]
fn opening_and_leaving_even_a_clipped_window_alone_writes_nothing() {
    for initial in [None, Some(json!({"last":C, "spot":{"at":[10,15],"screen":"absent"}}))] {
        let (_folder, kept, writes) = setup(initial.clone());
        let mut sizes = open(&kept);
        sizes.opened.spot = None;
        sizes.observed(frame(A, 20.0, "one"));
        assert!(sizes.edit_saved(&[], vec![]).unwrap().is_none());
        close(&mut sizes, &kept);
        close(&mut sizes, &kept);
        let mut again = open(&kept);
        again.observed(frame(B, -780.0, "two"));
        again.observed(frame(A, 20.0, "one"));
        close(&mut again, &kept);
        assert_eq!(raw(&kept), initial);
        assert_eq!(writes.try_iter().count(), 0);
    }
}

#[test]
fn deletion_leaves_unreadable_geometry_intact_even_if_the_window_was_resized() {
    let initial = json!({"saved":[A], "last":"bad", "spot":{"screen":[]}, "future":true});
    let (_folder, kept, writes) = setup(Some(initial));
    let mut sizes = open(&kept);
    sizes.edit_saved(&[A], vec![]).unwrap().unwrap().write(&kept).unwrap();
    sizes.observed(frame(B, 120.0, "one"));
    close(&mut sizes, &kept);
    assert_eq!(writes.try_iter().count(), 1);
    assert_eq!(raw(&kept), Some(json!({"saved":[], "last":"bad", "spot":{"screen":[]}, "future":true})));
}

#[test]
fn rapid_switches_follow_only_their_own_successful_predecessors() {
    let (_folder, kept, writes) = setup(Some(json!({"stay":true})));
    let mut sizes = open(&kept);
    let off = sizes.turn().unwrap();
    let on = sizes.turn().unwrap();
    sizes.observed(frame(A, -520.0, "two"));
    let finish = sizes.rest(SIZES, &kept).unwrap();
    assert_eq!(off.write(&kept), Ok(true));
    assert_eq!(on.write(&kept), Ok(true));
    assert_eq!(finish(&Told::default()), Ok(None));
    assert_eq!(writes.try_iter().count(), 3);
    assert_eq!(raw(&kept), Some(json!({"stay":true,"spot":{"at":[-520.0,30.0],"screen":"two"}})));

    let mut older = open(&kept);
    let off = older.turn().unwrap();
    let on = older.turn().unwrap();
    open(&kept).turn().unwrap().write(&kept).unwrap();
    assert_eq!(off.write(&kept), Ok(false));
    assert!(on.write(&kept).is_err());
    close(&mut older, &kept);
    assert_eq!(writes.try_iter().count(), 1);
    assert_eq!(raw(&kept).unwrap()["stay"], json!(false));
}

#[test]
fn consecutive_list_edits_check_exact_originals_and_never_repeat_on_close() {
    let (_folder, kept, writes) = setup(Some(json!({"saved":[A]})));
    let mut sizes = open(&kept);
    let added = sizes.edit_saved(&[A], vec![A, B]).unwrap().unwrap();
    assert!(sizes.edit_saved(&[A, (B.0 + 1.0, B.1)], vec![C]).is_err());
    let removed = sizes.edit_saved(&[A, B], vec![B]).unwrap().unwrap();
    assert_eq!(added.write(&kept), Ok(true));
    assert_eq!(removed.write(&kept), Ok(true));
    close(&mut sizes, &kept);
    assert_eq!(writes.try_iter().count(), 2);
    assert_eq!(raw(&kept), Some(json!({"saved":[B]})));
}

#[test]
fn an_external_list_cannot_be_used_to_rebase_old_edits() {
    let (_folder, kept, writes) = setup(Some(json!({"saved":[A]})));
    let mut sizes = open(&kept);
    let first = sizes.edit_saved(&[A], vec![B]).unwrap().unwrap();
    let second = sizes.edit_saved(&[B], vec![C]).unwrap().unwrap();
    let first_reply = first.confirmed.clone();
    let second_reply = second.confirmed.clone();
    let mut other = open(&kept);
    other.edit_saved(&[A], vec![]).unwrap().unwrap().write(&kept).unwrap();
    assert!(first.write(&kept).is_err());
    sizes.refresh(Key::Saved, &first_reply, &kept);
    assert_eq!(sizes.saved, [C]);
    assert!(second.write(&kept).is_err());
    sizes.refresh(Key::Saved, &second_reply, &kept);
    assert!(sizes.saved.is_empty());
    sizes.observed(frame(B, 20.0, "one"));
    close(&mut sizes, &kept);
    assert_eq!(raw(&kept), Some(json!({"saved":[],"last":B})));
    assert_eq!(writes.try_iter().count(), 2);
}

#[test]
fn a_disabled_position_does_not_cancel_an_independent_size_change() {
    let (_folder, kept, writes) = setup(Some(json!({"last":A, "spot":null})));
    let mut sizes = open(&kept);
    sizes.observed(frame(C, -600.0, "two"));
    let finish = sizes.rest(SIZES, &kept).unwrap();
    open(&kept).turn().unwrap().write(&kept).unwrap();
    assert_eq!(finish(&Told::default()), Ok(None));
    assert_eq!(writes.try_iter().count(), 2);
    assert_eq!(raw(&kept), Some(json!({"stay":false, "last":C, "spot":null})));
}

#[test]
fn a_failed_save_is_not_a_basis_for_pending_edits_or_a_reason_to_retry_at_close() {
    let (folder, kept, writes) = setup(None);
    let mut sizes = open(&kept);
    let add = sizes.edit_saved(&[], vec![A]).unwrap().unwrap();
    let next = sizes.edit_saved(&[A], vec![A, B]).unwrap().unwrap();
    let off = sizes.turn().unwrap();
    let on = sizes.turn().unwrap();
    let path = folder.path().join("settings.json");
    std::fs::create_dir(&path).unwrap();
    assert!(add.write(&kept).is_err());
    assert!(off.write(&kept).is_err());
    assert_eq!(writes.try_iter().count(), 0);
    std::fs::remove_dir(path).unwrap();
    assert!(next.write(&kept).is_err());
    assert!(on.write(&kept).is_err());
    sizes.observed(frame(C, -720.0, "two"));
    close(&mut sizes, &kept);
    assert_eq!(raw(&kept), Some(json!({"last":C})));
    assert_eq!(writes.try_iter().count(), 1);
}

#[test]
fn a_bad_section_or_field_is_never_replaced_by_the_display_default() {
    for bad in [json!(null), json!(false), json!("broken"), json!([])] {
        let (_folder, kept, writes) = setup(Some(bad.clone()));
        let mut sizes = open(&kept);
        assert!(sizes.edit_saved(&[], vec![A]).is_err());
        assert!(sizes.turn().is_err());
        sizes.observed(frame(B, 0.0, "two"));
        close(&mut sizes, &kept);
        assert_eq!(raw(&kept), Some(bad));
        assert_eq!(writes.try_iter().count(), 0);
    }
    let bad = json!({"saved":[A,null], "stay":"false", "spot":{"at":"bad"}, "last":A});
    let (_folder, kept, writes) = setup(Some(bad.clone()));
    let mut sizes = open(&kept);
    assert!(sizes.edit_saved(&[], vec![B]).is_err());
    assert!(sizes.turn().is_err());
    sizes.observed(frame(C, 50.0, "one"));
    close(&mut sizes, &kept);
    let mut expected = bad;
    expected["last"] = json!(C);
    assert_eq!(raw(&kept), Some(expected));
    assert_eq!(writes.try_iter().count(), 1);
}

#[test]
fn a_late_malformed_section_blocks_all_queued_changes() {
    let (_folder, kept, writes) = setup(None);
    let mut sizes = open(&kept);
    let add = sizes.edit_saved(&[], vec![A]).unwrap().unwrap();
    sizes.observed(frame(B, -100.0, "two"));
    let finish = sizes.rest(SIZES, &kept).unwrap();
    kept.set(SIZES, &json!("broken")).unwrap();
    assert!(add.write(&kept).is_err());
    assert!(finish(&Told::default()).is_err());
    assert_eq!(raw(&kept), Some(json!("broken")));
    assert_eq!(writes.try_iter().count(), 1);
}

#[test]
fn the_last_windowed_frame_keeps_negative_coordinates_and_unknown_fields() {
    let initial = json!({"last":A, "spot":{"at":[20,30],"screen":"one","extra":1}, "future":{"a":true}});
    let (_folder, kept, writes) = setup(Some(initial));
    let mut sizes = open(&kept);
    sizes.observed(frame(B, 110.0, "one"));
    sizes.observed(frame(C, -980.0, "two"));
    sizes.observed(Geometry::default());
    assert_eq!(writes.try_iter().count(), 0);
    kept.edit(|parts| {
        parts.get_mut(SIZES).unwrap()["spot"]["extra"] = json!(2);
        Ok(())
    }).unwrap();
    close(&mut sizes, &kept);
    close(&mut sizes, &kept);
    assert_eq!(writes.try_iter().count(), 2);
    assert_eq!(raw(&kept), Some(json!({
        "last":C, "spot":{"at":[-980.0,30.0],"screen":"two","extra":2}, "future":{"a":true}
    })));
}

#[test]
fn closing_checks_size_and_position_independently() {
    for move_only in [true, false] {
        let (_folder, kept, writes) = setup(Some(json!({"last":A,"spot":{"at":[20,30],"screen":"one"}})));
        let mut older = open(&kept);
        older.observed(frame(B, 80.0, "one"));
        let late = older.rest(SIZES, &kept).unwrap();
        let mut newer = open(&kept);
        newer.observed(if move_only { frame(A, 60.0, "one") } else { frame(C, 20.0, "one") });
        close(&mut newer, &kept);
        assert_eq!(late(&Told::default()), Ok(None));
        assert_eq!(writes.try_iter().count(), 2);
        let (last, x) = if move_only { (B, 60.0) } else { (C, 80.0) };
        assert_eq!(raw(&kept), Some(json!({"last":last,"spot":{"at":[x,30.0],"screen":"one"}})));
    }
}

#[test]
fn moving_across_screens_while_off_does_not_replace_the_previous_position() {
    let start = json!({"stay":true, "saved":[C], "last":A, "spot":{"at":[20,30],"screen":"one"}});
    let (_folder, kept, writes) = setup(Some(start));
    let mut sizes = open(&kept);
    sizes.observed(frame(A, 60.0, "one"));
    sizes.turn().unwrap().write(&kept).unwrap();
    sizes.observed(frame(A, -880.0, "two"));
    close(&mut sizes, &kept);
    assert_eq!(writes.try_iter().count(), 1);
    assert_eq!(raw(&kept), Some(json!({"stay":false, "saved":[C], "last":A, "spot":{"at":[20,30],"screen":"one"}})));
    let mut reopened = open(&kept);
    let on = reopened.turn().unwrap();
    reopened.observed(frame(A, -500.0, "three"));
    on.write(&kept).unwrap();
    close(&mut reopened, &kept);
    assert_eq!(writes.try_iter().count(), 2);
    assert_eq!(raw(&kept), Some(json!({"stay":true, "saved":[C], "last":A, "spot":{"at":[-500.0,30.0],"screen":"three"}})));
}
