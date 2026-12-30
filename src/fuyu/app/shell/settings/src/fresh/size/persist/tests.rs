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
    Geometry { last: Some(last), spot: Some(Spot { at: (x, 30.0), screen: screen.into(), offset: None }) }
}

fn open(kept: &Preferences) -> Sizes {
    let mut sizes = Sizes::load(kept);
    sizes.opened = frame(A, 20.0, "one");
    if !sizes.stay {
        sizes.opened.spot = None;
    }
    sizes
}

fn choices(sizes: &mut Sizes, now: Dimensions) -> Vec<app_kit::context_menu::MenuItem> {
    sizes.slots.open(&sizes.saved, now, &sizes.record);
    let mut menu = sizes.menu(now, None, false, app_kit::Lang::Zh);
    menu.groups.remove(menu.groups.len() - 2).items
}

#[test]
fn the_ninth_size_needs_a_specific_slot_from_the_same_menu_and_undo_restores_its_exact_value() {
    let list = json!([A, B, C, [900.1,700], [900.4,700], [901,700], [1150,725], [1152,725]]);
    let (_folder, kept, writes) = setup(Some(json!({"saved":list, "stay":false})));
    let mut sizes = open(&kept);
    let now = (600.0, 420.0);
    let old = choices(&mut sizes, now);
    let actions = choices(&mut sizes, now);
    let replace = &actions[0];
    let targets = &replace.inside[0].items;
    assert_eq!(targets.len(), 8);
    assert_ne!(targets[3].label, targets[4].label);
    assert!(sizes.change(&replace.id, now, false).is_err());
    assert!(sizes.change(&old[0].inside[0].items[3].id, now, false).is_err());
    let target = &targets[3].id;
    assert!(sizes.change(target, (601.0, 420.0), false).is_err());
    assert!(sizes.change(target, now, true).is_err());
    assert_eq!(writes.try_iter().count(), 0);

    let change = sizes.change(target, now, false).unwrap();
    let before = sizes.saved.clone();
    let edit = sizes.edit_saved(&before, change.proposed).unwrap().unwrap();
    assert!(edit.write(&kept).unwrap());
    sizes.slots.undo = change.undo;
    let mut expected = list.clone();
    expected[3] = json!(now);
    assert_eq!(raw(&kept).unwrap()["saved"], expected);
    let actions = choices(&mut sizes, now);
    let undo = sizes.change(&actions.last().unwrap().id, now, false).unwrap();
    assert!(undo.undo.is_none());
    let before = sizes.saved.clone();
    sizes.edit_saved(&before, undo.proposed).unwrap().unwrap().write(&kept).unwrap();
    close(&mut sizes, &kept);
    assert_eq!(raw(&kept).unwrap(), json!({"saved":list, "stay":false}));
    assert_eq!(writes.try_iter().count(), 2);
}

#[test]
fn deleting_a_neighbour_does_not_delete_both_and_undo_cannot_erase_a_later_addition() {
    let list = json!([[900,700], [901,700], A, A]);
    let (_folder, kept, writes) = setup(Some(json!({"saved":list})));
    let mut sizes = open(&kept);
    let actions = choices(&mut sizes, C);
    let targets = &actions[1].inside[0].items;
    let menu = sizes.menu(C, None, false, Lang::Zh);
    let direct = &menu.groups[1].items;
    assert!(direct[2].disabled && direct[3].disabled);
    assert!(sizes.change(&direct[2].id, C, false).is_err());
    assert!(sizes.change(&sizes.slots.target("drop", 2, A), C, false).is_err());
    assert!(sizes.change("drop 920 640", C, false).is_err());
    assert_ne!(targets[2].label, targets[3].label);
    assert_eq!(sizes.change(&targets[2].id, C, false).unwrap().proposed, json!([[900,700], [901,700], A]));
    let change = sizes.change(&targets[0].id, C, false).unwrap();
    let before = sizes.saved.clone();
    let edit = sizes.edit_saved(&before, change.proposed).unwrap().unwrap();
    assert!(edit.write(&kept).unwrap());
    sizes.slots.undo = change.undo;
    assert_eq!(raw(&kept).unwrap()["saved"], json!([[901,700], A, A]));
    let actions = choices(&mut sizes, C);
    let undo = sizes.change(&actions.last().unwrap().id, C, false).unwrap();
    let other = json!({"saved":[[901,700], A, A, B]});
    kept.set(SIZES, &other).unwrap();
    let before = sizes.saved.clone();
    let edit = sizes.edit_saved(&before, undo.proposed).unwrap().unwrap();
    let confirmed = edit.confirmed.clone();
    assert!(edit.write(&kept).is_err());
    sizes.refresh(Key::Saved, &confirmed, &kept);
    assert!(sizes.slots.undo.is_none());
    close(&mut sizes, &kept);
    assert_eq!(raw(&kept), Some(other));
    assert_eq!(writes.try_iter().count(), 2);
}

#[test]
fn only_one_size_matches_and_the_save_note_uses_the_same_choice() {
    let list = json!([[900,700], [902,700], [900,702], [841,580], [840,580], [991,749], [990,749.75], [990,750.125]]);
    let (_folder, kept, writes) = setup(Some(json!({"saved":list})));
    let mut sizes = open(&kept);
    for (now, expected, note) in [
        ((901., 700.), "900 × 700", "900 × 700"),
        ((900., 701.), "900 × 700", "900 × 700"),
        ((901., 701.), "900 × 700", "900 × 700"),
        ((839., 580.), "小", "840 × 580"),
        ((840., 580.), "小", "840 × 580"),
        ((841., 580.), "841 × 580", "841 × 580"),
        ((990., 750.), "990 × 750.125", "990 × 750.125"),
    ] {
        let actions = choices(&mut sizes, now);
        let menu = sizes.menu(now, None, false, Lang::Zh);
        let checked: Vec<_> = menu.groups[..2].iter().flat_map(|group| &group.items)
            .filter(|item| item.checked == Some(true)).map(|item| item.label.as_ref()).collect();
        assert_eq!(checked, [expected]);
        assert!(actions[0].disabled);
        assert_eq!(actions[0].note, note);
        assert!(sizes.change(&sizes.slots.id("save"), now, false).is_err());
    }
    for (now, full) in [((901., 700.), true), ((910., 700.), false)] {
        let menu = sizes.menu(now, None, full, Lang::En);
        assert!(menu.groups[..2].iter().flat_map(|group| &group.items).all(|item| item.checked != Some(true)));
        if full {
            assert_eq!(menu.groups[2].items[0].note, "901 × 700");
        }
    }
    assert_eq!(writes.try_iter().count(), 0);
}

#[test]
fn cycling_skips_neighbours_disabled_copies_and_oversized_choices_even_at_the_end() {
    let list = json!([[900,700], [902,700], [910,710], [910,710], [990,750], [900,702], [900,704]]);
    let (_folder, kept, _) = setup(Some(json!({"saved":list})));
    let mut sizes = open(&kept);
    assert_eq!(sizes.after((901., 700.), None), Some((990., 750.)));
    assert_eq!(sizes.after((901., 700.), Some((980., 730.))), Some((900., 702.)));
    assert_eq!(sizes.after((900., 703.), None), Some((840., 580.)));
    assert_eq!(sizes.after((900., 703.), Some((800., 580.))), None);
    assert!(!sizes.can_pick((910., 710.)));
    let now = (901., 700.);
    let save = choices(&mut sizes, now);
    assert!(save[0].disabled);
    assert!(sizes.change(&save[0].id, now, false).is_err());
}

#[test]
fn eight_identical_sizes_can_be_edited_one_at_a_time_and_put_back() {
    let list = json!(vec![[990, 750]; 8]);
    let (_folder, kept, writes) = setup(Some(json!({"saved":list, "extra":true})));
    let mut sizes = open(&kept);
    let stale = choices(&mut sizes, C);
    for replace in [false, true] {
        let actions = choices(&mut sizes, C);
        let action = if replace { 0 } else { 1 };
        let targets = &actions[action].inside[0].items;
        assert_eq!(targets.len(), 8);
        assert!(targets.iter().all(|item| !item.disabled && item.danger));
        assert!(targets[2].label.starts_with("第 3 档 · 990 × 750"));
        assert!(sizes.change(&stale[action].inside[0].items[2].id, C, false).is_err());
        assert!(sizes.change(&sizes.slots.target("replace", 2, (990., 750.)), C, false).is_err());
        let change = sizes.change(&targets[2].id, C, false).unwrap();
        let mut expected = list.clone();
        if replace {
            expected[2] = json!(C);
        } else {
            expected.as_array_mut().unwrap().remove(2);
        }
        let before = sizes.saved.clone();
        sizes.edit_saved(&before, change.proposed).unwrap().unwrap().write(&kept).unwrap();
        sizes.slots.undo = change.undo;
        assert_eq!(raw(&kept).unwrap()["saved"], expected);
        assert!(sizes.change(&targets[2].id, C, false).is_err());
        let actions = choices(&mut sizes, C);
        if !replace {
            assert!(!actions[0].disabled);
            let mut added = expected;
            added.as_array_mut().unwrap().push(json!(C));
            assert_eq!(sizes.change(&actions[0].id, C, false).unwrap().proposed, added);
        }
        let undo = sizes.change(&actions.last().unwrap().id, C, false).unwrap();
        let before = sizes.saved.clone();
        sizes.edit_saved(&before, undo.proposed).unwrap().unwrap().write(&kept).unwrap();
        sizes.slots.undo = None;
        assert_eq!(raw(&kept), Some(json!({"saved":list, "extra":true})));
    }
    assert_eq!(writes.try_iter().count(), 4);
}

#[test]
fn a_slot_uses_the_raw_list_even_when_rounding_hides_a_reorder() {
    let list = json!([[840,580], [990.000001,750], [990.000002,750], [990,750]]);
    let (_folder, kept, writes) = setup(Some(json!({"saved":list})));
    let mut sizes = open(&kept);
    let actions = choices(&mut sizes, C);
    let targets = &actions[1].inside[0].items;
    let copy = sizes.change(&targets[0].id, C, false).unwrap();
    assert_eq!(copy.proposed, json!([[990.000001,750], [990.000002,750], [990,750]]));
    let third = sizes.change(&targets[2].id, C, false).unwrap();
    assert_eq!(third.proposed, json!([[840,580], [990.000001,750], [990,750]]));
    let mut other = list;
    other.as_array_mut().unwrap().swap(1, 2);
    kept.set(SIZES, &json!({"saved":other})).unwrap();
    let mut reloaded = open(&kept);
    assert_eq!(sizes.saved, reloaded.saved);
    std::mem::swap(&mut reloaded.slots, &mut sizes.slots);
    assert!(reloaded.change(&targets[2].id, C, false).is_err());
    let before = sizes.saved.clone();
    let edit = sizes.edit_saved(&before, third.proposed).unwrap().unwrap();
    assert!(edit.write(&kept).is_err());
    assert_eq!(raw(&kept).unwrap()["saved"], other);
    assert_eq!(writes.try_iter().count(), 1);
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
    newer.edit_saved(&[A, B], json!([A])).unwrap().unwrap().write(&kept).unwrap();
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
        assert!(sizes.edit_saved(&[], json!([])).unwrap().is_none());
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
    sizes.edit_saved(&[A], json!([])).unwrap().unwrap().write(&kept).unwrap();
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
    let added = sizes.edit_saved(&[A], json!([A, B])).unwrap().unwrap();
    assert!(sizes.edit_saved(&[A, (B.0 + 1.0, B.1)], json!([C])).is_err());
    let removed = sizes.edit_saved(&[A, B], json!([B])).unwrap().unwrap();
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
    let first = sizes.edit_saved(&[A], json!([B])).unwrap().unwrap();
    let second = sizes.edit_saved(&[B], json!([C])).unwrap().unwrap();
    let first_reply = first.confirmed.clone();
    let second_reply = second.confirmed.clone();
    let mut other = open(&kept);
    other.edit_saved(&[A], json!([])).unwrap().unwrap().write(&kept).unwrap();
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
    let add = sizes.edit_saved(&[], json!([A])).unwrap().unwrap();
    let next = sizes.edit_saved(&[A], json!([A, B])).unwrap().unwrap();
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
        assert!(sizes.edit_saved(&[], json!([A])).is_err());
        assert!(sizes.turn().is_err());
        sizes.observed(frame(B, 0.0, "two"));
        close(&mut sizes, &kept);
        assert_eq!(raw(&kept), Some(bad));
        assert_eq!(writes.try_iter().count(), 0);
    }
    let bad = json!({"saved":[A,null], "stay":"false", "spot":{"at":"bad"}, "last":A});
    let (_folder, kept, writes) = setup(Some(bad.clone()));
    let mut sizes = open(&kept);
    assert!(sizes.edit_saved(&[], json!([B])).is_err());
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
    let add = sizes.edit_saved(&[], json!([A])).unwrap().unwrap();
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

#[test]
fn closing_mid_glide_persists_the_target_bounds_and_respects_stay() {
    use gpui::{Bounds, point, px, size};

    let to = Bounds::new(point(px(140.0), px(50.0)), size(px(C.0), px(C.1)));
    let two = Bounds::new(point(px(100.0), px(-10.0)), size(px(1920.0), px(1080.0)));
    let (_folder, kept, writes) = setup(Some(json!({"stay":true, "last":A, "spot":{"at":[20,30],"screen":"one"}})));
    let mut sizes = open(&kept);
    sizes.finish_heading(to, Some(Spot::within(two, to, "two".into())));
    close(&mut sizes, &kept);
    assert_eq!(writes.try_iter().count(), 1);
    assert_eq!(raw(&kept), Some(json!({"stay":true, "last":C, "spot":{"at":[140.0,50.0],"screen":"two","offset":[40.0,60.0]}})));

    let (_folder, kept, writes) = setup(Some(json!({"stay":false, "last":A, "spot":{"at":[20,30],"screen":"one"}})));
    let mut sizes = open(&kept);
    sizes.finish_heading(to, Some(Spot::within(two, to, "two".into())));
    close(&mut sizes, &kept);
    assert_eq!(writes.try_iter().count(), 1);
    assert_eq!(raw(&kept), Some(json!({"stay":false, "last":C, "spot":{"at":[20,30],"screen":"one"}})));
}
