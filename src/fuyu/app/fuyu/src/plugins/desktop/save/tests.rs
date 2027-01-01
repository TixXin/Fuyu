mod commit;
mod drag_origin;
mod host;
mod lifetime;
mod menu;
mod origin;
mod recovery;

use app_shell_core::{
    board::layout::Setting,
    desktop::{frame::Frame, ground::Home},
};
use app_shell_settings::DesktopSave::{Conflict, Saved as Written, Unchanged};
use fuyu_api::PluginRuntime::{Node, Rust};
use gpui::TestAppContext;
use serde_json::json;

use super::*;
use host::{Call::{Card, Layout}, Host};

const PLUGIN: &str = "@a/weather";

fn pair() -> Saved {
    let mut saved = Saved::default();
    for x in [16.0, 256.0] {
        saved.cards.add(PLUGIN, "clock", Home::default(), Frame::new(x, 16.0, 208.0, 144.0)).unwrap();
    }
    saved.cards.items[0].click_through = true;
    saved
}

fn city(saved: &mut Saved, index: usize, revision: u64, name: &str) {
    let card = &mut saved.cards.items[index];
    card.revision = revision;
    card.settings.insert("city".into(), Setting::Text(name.into()));
}

#[gpui::test]
fn queued_drags_and_plugin_changes_follow_the_stored_base_without_replaying_echoes(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        let host = Host::new(kind, cx);
        let before = pair();
        let mut switched = before.clone();
        switched.cards.set_click_through("1", false);
        host.external_edit(&before, &switched);
        cx.update(|cx| {
            for x in [320.0, 352.0, 400.0] {
                host.layout(cx, |saved| saved.cards.items[1].frame.left = x);
            }
            host.patch(2, 0, "Oslo", cx);
            host.patch(2, 0, "Paris", cx);
            host.bridge.set_desktop(switched.clone(), cx);
            assert_eq!(host.visible(cx).cards.items[1].frame.left, 400.0);
        });
        let mut expected = switched;
        expected.cards.items[1].frame.left = 400.0;
        city(&mut expected, 1, 1, "Oslo");
        host.check(cx, &[(Layout, Ok(Written)), (Card(2, 1), Ok(Written)), (Layout, Ok(Written))], 3, &expected);

        let mut winner = expected.clone();
        city(&mut winner, 1, 2, "Rome");
        host.external_edit(&expected, &winner);
        cx.update(|cx| host.patch(2, 1, "Paris", cx));
        host.check(cx, &[(Card(2, 2), Ok(Conflict))], 0, &winner);
        host.close();
    }
}

#[gpui::test]
fn one_patch_then_two_dependent_patches_write_only_their_own_revisions(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        let host = Host::new(kind, cx);
        let mut expected = pair();
        city(&mut expected, 0, 1, "Oslo");
        cx.update(|cx| {
            host.patch(1, 0, "Oslo", cx);
            assert_eq!(host.visible(cx), expected);
        });
        host.check(cx, &[(Card(1, 1), Ok(Written))], 1, &expected);
        city(&mut expected, 0, 3, "Tokyo");
        cx.update(|cx| {
            host.patch(1, 1, "Tokyo", cx);
            host.patch(1, 2, "Tokyo", cx);
            assert_eq!(host.visible(cx), expected);
        });
        host.check(cx, &[(Card(1, 2), Ok(Written)), (Card(1, 3), Ok(Written))], 2, &expected);
        host.close();
    }
}

#[gpui::test]
fn the_first_drag_and_both_copies_keep_their_own_changes(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        let host = Host::new(kind, cx);
        cx.update(|cx| {
            host.layout(cx, |saved| saved.cards.items[1].frame.left = 384.0);
            host.patch(1, 0, "Oslo", cx);
            host.patch(2, 0, "Paris", cx);
            host.patch(1, 1, "Rome", cx);
        });
        let mut expected = pair();
        expected.cards.items[1].frame.left = 384.0;
        city(&mut expected, 0, 2, "Rome");
        city(&mut expected, 1, 1, "Paris");
        host.check(cx, &[
            (Layout, Ok(Written)),
            (Card(1, 1), Ok(Written)),
            (Card(2, 1), Ok(Written)),
            (Card(1, 2), Ok(Written)),
        ], 4, &expected);
        host.close();
    }
}

#[gpui::test]
fn excess_updates_do_not_skip_revisions_or_starve_a_sibling(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        let host = Host::new(kind, cx);
        cx.update(|cx| {
            for revision in 0..10 {
                host.patch(1, revision, &format!("City {}", revision + 1), cx);
            }
            assert_eq!(host.visible(cx).cards.items[0].revision, 10);
            host.patch(2, 0, "Rome", cx);
        });
        let mut expected = pair();
        city(&mut expected, 0, 8, "City 8");
        city(&mut expected, 1, 1, "Rome");
        let mut calls: Vec<_> = (1..=8).map(|revision| (Card(1, revision), Ok(Written))).collect();
        calls.push((Card(2, 1), Ok(Written)));
        host.check(cx, &calls, 9, &expected);
        host.close();
    }
}

#[gpui::test]
fn a_drag_in_front_cannot_transfer_the_city_to_another_installation(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        let host = Host::new(kind, cx);
        let first = host.owner();
        let mut expected = pair();
        expected.cards.items[1].frame.left = 384.0;
        cx.update(|cx| {
            host.layout(cx, |saved| saved.cards.items[1].frame.left = 320.0);
            host.patch(1, 0, "Oslo", cx);
            host.patch(1, 1, "Rome", cx);
            assert_eq!(host.visible(cx).cards.items[0].revision, 2);
            host.install("same-version");
            let second = host.owner();
            assert_eq!(first.version, second.version);
            assert_eq!(first.same_package(&second), Some(false));
            host.layout(cx, |saved| saved.cards.items[1].frame.left = 384.0);
            host.bridge.set_desktop(expected.clone(), cx);
        });
        host.check(cx, &[(Layout, Ok(Written)), (Card(1, 1), Ok(Conflict)), (Layout, Ok(Written))], 2, &expected);

        cx.update(|cx| host.patch(1, 0, "Paris", cx));
        city(&mut expected, 0, 1, "Paris");
        host.check(cx, &[(Card(1, 1), Ok(Written))], 1, &expected);
        host.close();
    }
}

#[gpui::test]
fn a_paused_owner_and_a_busy_gate_reject_the_configuration_once(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        for pause in [true, false] {
            let host = Host::new(kind, cx);
            let first = host.owner();
            cx.update(|cx| {
                host.layout(cx, |saved| saved.cards.items[1].frame.left = 320.0);
                host.patch(1, 0, "Oslo", cx);
            });
            if pause {
                host.pause();
                let paused = host.owner();
                assert_eq!(first.same_package(&paused), Some(true));
                assert!(paused.paused && paused.saved_on());
            } else {
                host.busy(|| cx.run_until_parked());
            }
            let mut expected = pair();
            expected.cards.items[1].frame.left = 320.0;
            host.check(cx, &[(Layout, Ok(Written)), (Card(1, 1), Ok(Conflict))], 1, &expected);
            expected.cards.items[0].frame.top = 128.0;
            cx.update(|cx| host.layout(cx, |saved| saved.cards.items[0].frame.top = 128.0));
            host.check(cx, &[(Layout, Ok(Written))], 1, &expected);
            host.close();
        }
    }
}

#[gpui::test]
fn failed_dependencies_are_dropped_but_a_sibling_and_new_drags_still_save(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        let host = Host::new(kind, cx);
        host.fail_next();
        cx.update(|cx| {
            host.patch(1, 0, "Oslo", cx);
            host.patch(1, 1, "Rome", cx);
            host.patch(2, 0, "Paris", cx);
            host.layout(cx, |saved| saved.cards.items[0].frame.top = 96.0);
        });
        let mut expected = pair();
        expected.cards.items[0].frame.top = 96.0;
        city(&mut expected, 1, 1, "Paris");
        host.check(cx, &[
            (Card(1, 1), Err("disk full".into())),
            (Layout, Ok(Written)),
            (Card(2, 1), Ok(Written)),
        ], 2, &expected);
        cx.update(|cx| host.layout(cx, |saved| saved.cards.items[1].frame.left = 480.0));
        expected.cards.items[1].frame.left = 480.0;
        host.check(cx, &[(Layout, Ok(Written))], 1, &expected);
        host.close();
    }
}

#[gpui::test]
fn a_confirmed_unchanged_revision_permits_the_next_patch_and_keeps_concurrent_moves(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        let host = Host::new(kind, cx);
        let mut external = pair();
        city(&mut external, 0, 1, "Oslo");
        external.cards.items[0].frame.top = 192.0;
        cx.update(|cx| {
            host.patch(1, 0, "Oslo", cx);
            host.patch(1, 1, "Tokyo", cx);
            host.layout(cx, |saved| {
                saved.settings.locked = true;
                saved.cards.items[1].frame.left = 512.0;
            });
            host.external_edit(&pair(), &external);
        });
        let mut expected = external;
        expected.settings.locked = true;
        expected.cards.items[1].frame.left = 512.0;
        city(&mut expected, 0, 2, "Tokyo");
        host.check(cx, &[
            (Card(1, 1), Ok(Unchanged)),
            (Layout, Ok(Written)),
            (Card(1, 2), Ok(Written)),
        ], 2, &expected);
        host.close();
    }
}

#[gpui::test]
fn deleting_the_card_while_saving_cannot_recreate_it_or_claim_another_copy(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        let host = Host::new(kind, cx);
        let mut removed = pair();
        removed.cards.remove("1").unwrap();
        cx.update(|cx| {
            host.patch(1, 0, "Oslo", cx);
            host.patch(1, 1, "Rome", cx);
            host.external_edit(&pair(), &removed);
        });
        host.check(cx, &[(Card(1, 1), Ok(Conflict))], 0, &removed);
        host.close();
    }
}

#[gpui::test]
fn read_failure_keeps_the_last_confirmation_and_does_not_retry(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        let host = Host::new(kind, cx);
        host.fail_next();
        host.fail_read();
        cx.update(|cx| {
            host.patch(2, 0, "Oslo", cx);
            host.patch(2, 1, "Paris", cx);
        });
        host.check(cx, &[(Card(2, 1), Err("disk full".into()))], 0, &pair());
        assert_eq!(host.reads(), 1);
        assert_eq!(host.confirmed(), pair());
        cx.update(|cx| host.layout(cx, |saved| saved.settings.locked = true));
        let mut locked = pair();
        locked.settings.locked = true;
        host.check(cx, &[(Layout, Ok(Written))], 1, &locked);
        host.close();
    }
}

#[gpui::test]
fn an_unreadable_confirmation_does_not_advance_the_revision_or_block_a_sibling(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        let host = Host::new(kind, cx);
        host.fail_read();
        cx.update(|cx| {
            host.patch(1, 0, "Oslo", cx);
            host.patch(1, 1, "Paris", cx);
        });
        cx.run_until_parked();
        let mut saved = pair();
        city(&mut saved, 0, 1, "Oslo");
        host.stored(&[(Card(1, 1), Ok(Written))], 1, &saved);
        assert_eq!(cx.read(|cx| host.visible(cx)), pair());
        assert_eq!(host.reads(), 1);
        assert_eq!(host.confirmed(), pair());
        cx.update(|cx| host.bridge.set_desktop(saved.clone(), cx));

        host.fail_read();
        cx.update(|cx| {
            host.patch(1, 1, "Berlin", cx);
            host.patch(1, 2, "Tokyo", cx);
            host.patch(2, 0, "Rome", cx);
        });
        city(&mut saved, 0, 2, "Berlin");
        city(&mut saved, 1, 1, "Rome");
        host.check(cx, &[(Card(1, 2), Ok(Written)), (Card(2, 1), Ok(Written))], 2, &saved);
        host.close();
    }
}

#[gpui::test]
fn an_identical_external_value_cannot_rescue_a_failed_dependency(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        let host = Host::new(kind, cx);
        let mut external = pair();
        city(&mut external, 0, 1, "Oslo");
        cx.update(|cx| {
            host.patch(1, 0, "Oslo", cx);
            host.patch(1, 1, "Paris", cx);
            host.external_edit(&pair(), &external);
        });
        host.busy(|| cx.run_until_parked());
        host.check(cx, &[(Card(1, 1), Ok(Conflict))], 0, &external);
        host.close();
    }
}

#[gpui::test]
fn no_owner_at_the_first_observation_cannot_be_repaired_by_a_later_drag(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        let host = Host::new(kind, cx);
        cx.update(|cx| {
            host.layout(cx, |saved| saved.settings.locked = true);
            let kernel = host.bridge.kernel.take();
            let change = [("city".into(), json!("Oslo"))].into();
            host.bridge.update_widget(PLUGIN, "desktop/2", 0, change, cx);
            assert_eq!(host.visible(cx).cards.items[1].revision, 1);
            *host.bridge.kernel.borrow_mut() = kernel;
            host.layout(cx, |saved| saved.cards.items[0].frame.top = 224.0);
        });
        let mut expected = pair();
        expected.settings.locked = true;
        expected.cards.items[0].frame.top = 224.0;
        host.check(cx, &[(Layout, Ok(Written)), (Layout, Ok(Written))], 2, &expected);
        host.close();
    }
}

#[gpui::test]
fn newly_added_or_renumbered_cards_need_a_persisted_unique_id(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        let host = Host::new(kind, cx);
        let add = |saved: &mut Saved| {
            saved.cards.add(PLUGIN, "clock", Home::default(), Frame::new(512.0, 16.0, 208.0, 144.0)).unwrap();
        };
        cx.update(|cx| {
            host.layout(cx, add);
            host.patch(3, 0, "Oslo", cx);
        });
        let mut expected = pair();
        add(&mut expected);
        host.check(cx, &[(Layout, Ok(Written))], 1, &expected);
        for duplicate in [false, true] {
            let mut raw = pair();
            raw.cards.items[1].id = if duplicate { "1".into() } else { String::new() };
            host.external(&raw);
            let cleaned = raw.cleaned();
            cx.update(|cx| {
                host.bridge.set_desktop(cleaned.clone(), cx);
                host.patch(if duplicate { 1 } else { 3 }, 0, "Paris", cx);
            });
            host.check(cx, &[], 0, &cleaned);
        }
        host.close();
    }
}

#[gpui::test]
fn an_old_desktop_cannot_edit_or_restore_the_new_one(cx: &mut TestAppContext) {
    let host = Host::new(Rust, cx);
    let old = host.bridge.desktop().unwrap();
    let mut replacement = pair();
    replacement.settings.locked = true;
    cx.update(|cx| {
        host.patch(1, 0, "Oslo", cx);
        host.attach(replacement.clone(), cx);
        host.bridge.save_desktop(&old, cx);
        let old_job = Job { original: pair(), edit: Edit::Read };
        host.bridge.desktop_saved(&old, &old_job, Ok(Written), cx);
    });
    cx.run_until_parked();
    assert_eq!(cx.read(|cx| host.visible(cx)), replacement);
    cx.update(|cx| host.bridge.set_desktop(pair(), cx));
    host.check(cx, &[], 0, &pair());
    host.close();
}

#[test]
fn a_save_only_advances_the_base_when_confirmed_and_can_move_back_to_the_start() {
    let mut state = State::default();
    let before = pair();
    state.receive(&before);
    let mut first = before.clone();
    first.cards.items[1].frame.left = 512.0;
    assert_eq!(state.begin(&first), Some(before.clone()));
    assert!(!state.receive(&first));
    assert_eq!(state.begin(&before), None);
    let next = state.finish(&first, &before, first.clone(), Ok(DesktopSave::Saved));
    assert_eq!(next, before);
    assert_eq!(state.begin(&next), Some(first));
    let shown = state.finish(&next, &next, next.clone(), Ok(DesktopSave::Unchanged));
    assert_eq!(shown, before);
    assert_eq!(state.begin(&shown), None);
}

#[test]
fn a_conflict_drops_the_losing_drag_but_keeps_an_independent_pending_change() {
    let mut state = State::default();
    let before = pair();
    state.receive(&before);
    let mut submitted = before.clone();
    submitted.cards.items[1].frame.left = 320.0;
    assert_eq!(state.begin(&submitted), Some(before.clone()));
    let mut visible = submitted.clone();
    visible.cards.items[1].frame.left = 384.0;
    visible.cards.items[0].click_through = false;
    let mut latest = before;
    latest.cards.items[1].frame.left = 448.0;
    let show = state.finish(&submitted, &visible, latest.clone(), Ok(DesktopSave::Conflict));
    assert_eq!(show.cards.items[1].frame.left, 448.0);
    assert!(!show.cards.items[0].click_through);
    assert_eq!(state.begin(&show), Some(latest));
}

#[test]
fn a_pending_lock_does_not_resubmit_a_failed_move() {
    let mut state = State::default();
    let before = pair();
    state.receive(&before);
    let mut drag = before.clone();
    drag.cards.items[0].frame.left = 448.0;
    assert_eq!(state.begin(&drag), Some(before.clone()));
    let mut visible = drag.clone();
    visible.settings.locked = true;
    let shown = state.finish(&drag, &visible, before.clone(), Err("disk full".into()));
    let mut expected = before;
    expected.settings.locked = true;
    assert_eq!(shown, expected);
}

#[test]
fn a_write_error_restores_the_stored_revision_and_the_next_drag_can_still_save() {
    let mut state = State::default();
    let before = pair();
    state.receive(&before);
    let mut submitted = before.clone();
    submitted.cards.items[0].revision = 1;
    assert_eq!(state.begin(&submitted), Some(before.clone()));
    let shown = state.finish(&submitted, &submitted, before.clone(), Err("disk full".into()));
    assert_eq!(shown, before);
    let mut drag = shown;
    drag.cards.items[1].frame.left = 480.0;
    assert_eq!(state.begin(&drag), Some(before.clone()));
    let mut newer = drag.clone();
    newer.cards.items[1].frame.left = 560.0;
    let shown = state.finish(&drag, &newer, before.clone(), Err("disk full".into()));
    assert_eq!(shown, newer);
    assert_eq!(state.begin(&shown), Some(before));
}
