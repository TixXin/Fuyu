use fuyu_api::PluginRuntime;

use super::*;

fn fourth() -> Saved {
    let mut saved = pair();
    saved.settings.on = true;
    city(&mut saved, 0, 4, "Oslo");
    saved
}

fn first(saved: &mut Saved) {
    saved.cards.items[1].frame.left = 320.0;
}

fn second(saved: &mut Saved) {
    let card = saved.cards.items.iter_mut().find(|card| card.id == "2").unwrap();
    card.home.id = "side".into();
    card.frame = card.frame.at(448.0, 96.0);
}

fn fifth() -> Saved {
    let mut saved = fourth();
    first(&mut saved);
    city(&mut saved, 0, 5, "Paris");
    saved
}

fn queue(kind: PluginRuntime, failures: usize, cx: &mut TestAppContext) -> Host {
    let host = Host::new(kind, cx);
    host.external_edit(&pair(), &fourth());
    host.fail_reads(1, failures);
    cx.update(|cx| {
        host.bridge.set_desktop(fourth(), cx);
        host.layout(cx, first);
        host.patch(1, 4, "Paris", cx);
        host.patch(1, 5, "Rome", cx);
        host.layout(cx, second);
        let mut optimistic = fourth();
        second(&mut optimistic);
        city(&mut optimistic, 0, 6, "Rome");
        assert_eq!(host.visible(cx), optimistic);
        assert_eq!(host.confirmed(), fourth());
    });
    host
}

fn waiting(kind: PluginRuntime, failures: usize, cx: &mut TestAppContext) -> Host {
    let host = queue(kind, failures, cx);
    cx.run_until_parked();
    host.stored(&[(Layout, Ok(Written)), (Card(1, 5), Ok(Written))], 2, &fifth());
    let mut confirmed = fourth();
    first(&mut confirmed);
    assert_eq!(host.confirmed(), confirmed);
    second(&mut confirmed);
    assert_eq!(cx.read(|cx| host.visible(cx)), confirmed);
    assert_eq!(host.reads(), 3);
    host
}

#[gpui::test]
fn a_single_failed_read_after_the_fifth_revision_saves_the_second_drop_only_once(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        let host = queue(kind, 1, cx);
        let mut expected = fifth();
        second(&mut expected);
        host.check(cx, &[
            (Layout, Ok(Written)), (Card(1, 5), Ok(Written)), (Layout, Ok(Written)),
        ], 3, &expected);
        assert_eq!(host.confirmed(), expected);
        assert_eq!(host.reads(), 4);
        host.close();
    }
}

#[gpui::test]
fn more_unreadable_values_wait_for_real_notifications_and_do_not_confirm_defaults(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        let host = waiting(kind, 3, cx);
        let confirmed = host.confirmed();
        let shown = cx.read(|cx| host.visible(cx));
        cx.update(|cx| host.layout(cx, second));
        cx.run_until_parked();
        assert_eq!(host.reads(), 3);
        cx.update(|cx| host.bridge.set_desktop(Saved::default(), cx));
        cx.run_until_parked();
        host.stored(&[], 0, &fifth());
        assert_eq!(host.confirmed(), confirmed);
        assert_eq!(cx.read(|cx| host.visible(cx)), shown);
        assert_eq!(host.reads(), 4);
        cx.update(|cx| host.bridge.set_desktop(confirmed, cx));
        let mut expected = fifth();
        second(&mut expected);
        host.check(cx, &[(Layout, Ok(Written))], 1, &expected);
        assert_eq!(host.reads(), 6);
        assert_eq!(host.confirmed(), expected);
        host.close();
    }
}

#[gpui::test]
fn later_drops_replace_the_target_but_keep_the_first_geometry_as_the_comparison(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        let host = waiting(kind, 2, cx);
        let mut external = fifth();
        city(&mut external, 1, 1, "Tokyo");
        external.cards.items[1].click_through = true;
        host.external_edit(&fifth(), &external);
        cx.update(|cx| {
            host.layout(cx, |saved| saved.cards.items[1].frame.left = 512.0);
            host.layout(cx, |saved| saved.cards.items[1].frame.left = 608.0);
            assert_eq!(host.visible(cx).cards.items[1].frame.left, 608.0);
            assert_eq!(host.confirmed().cards.items[1].frame.left, 320.0);
        });
        second(&mut external);
        external.cards.items[1].frame.left = 608.0;
        host.check(cx, &[(Layout, Ok(Written))], 1, &external);
        assert_eq!(host.confirmed(), external);
        host.close();
    }
}

#[gpui::test]
fn an_external_geometry_lock_removal_or_new_identity_cancels_the_drop(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        let alternatives: [fn(&mut Saved); 6] = [
            |saved| saved.cards.items[1].frame.top = 192.0,
            |saved| saved.cards.items[1].home.id = "third".into(),
            |saved| saved.settings.locked = true,
            |saved| { saved.cards.remove("2").unwrap(); },
            |saved| saved.cards.items[1].widget = "other".into(),
            second,
        ];
        for change in alternatives {
            let host = waiting(kind, 2, cx);
            let mut external = fifth();
            change(&mut external);
            host.external(&external);
            cx.update(|cx| host.bridge.set_desktop(external.clone(), cx));
            host.check(cx, &[], 0, &external);
            assert_eq!(host.confirmed(), external);
            host.close();
        }
    }
}

#[gpui::test]
fn the_other_cards_dedicated_write_keeps_its_own_revision_after_recovery(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        let host = queue(kind, 1, cx);
        cx.update(|cx| host.patch(2, 0, "Tokyo", cx));
        let mut expected = fifth();
        second(&mut expected);
        city(&mut expected, 1, 1, "Tokyo");
        host.check(cx, &[
            (Layout, Ok(Written)), (Card(1, 5), Ok(Written)),
            (Layout, Ok(Written)), (Card(2, 1), Ok(Written)),
        ], 4, &expected);
        assert_eq!(host.confirmed(), expected);
        host.close();
    }
}

#[gpui::test]
fn neither_a_new_desktop_nor_a_reinstallation_can_take_an_old_drop(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        for replace_desktop in [true, false] {
            let host = waiting(kind, 2, cx);
            if replace_desktop {
                cx.update(|cx| {
                    host.bridge.set_desktop(fifth(), cx);
                    host.attach(fifth(), cx);
                });
            } else {
                let old = host.owner();
                host.install("replacement");
                assert_eq!(old.same_package(&host.owner()), Some(false));
                cx.update(|cx| host.bridge.set_desktop(fifth(), cx));
            }
            host.check(cx, &[], 0, &fifth());
            assert_eq!(host.confirmed(), fifth());
            host.close();
        }
    }
}

#[gpui::test]
fn a_drop_during_a_card_write_survives_an_error_conflict_or_missing_target(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        for failure in 0..3 {
            let host = Host::new(kind, cx);
            host.fail_read();
            let mut expected = pair();
            let receipt = match failure {
                0 => {
                    host.fail_next();
                    Err("disk full".into())
                }
                1 => {
                    city(&mut expected, 0, 1, "Berlin");
                    Ok(Conflict)
                }
                _ => {
                    expected.cards.remove("1").unwrap();
                    Ok(Conflict)
                }
            };
            cx.update(|cx| {
                host.patch(1, 0, "Oslo", cx);
                host.patch(1, 1, "Paris", cx);
                host.layout(cx, second);
                if expected != pair() {
                    host.external_edit(&pair(), &expected);
                }
            });
            second(&mut expected);
            host.check(cx, &[(Card(1, 1), receipt), (Layout, Ok(Written))], 1, &expected);
            assert_eq!(host.confirmed(), expected);
            host.close();
        }
    }
}

#[gpui::test]
fn a_fresh_read_only_recovers_geometry_and_never_replays_an_old_switch_or_removal(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        let host = Host::new(kind, cx);
        host.fail_read();
        cx.update(|cx| {
            host.patch(1, 0, "Oslo", cx);
            host.patch(1, 1, "Paris", cx);
            host.layout(cx, second);
            host.layout(cx, |saved| { saved.cards.set_click_through("2", true); });
            host.layout(cx, |saved| { saved.cards.remove("1").unwrap(); });
        });
        let mut expected = pair();
        city(&mut expected, 0, 1, "Oslo");
        second(&mut expected);
        host.check(cx, &[(Card(1, 1), Ok(Written)), (Layout, Ok(Written))], 2, &expected);
        host.close();
    }
}

#[gpui::test]
fn an_already_submitted_recovery_is_never_played_twice(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        for write_fails in [true, false] {
            let host = waiting(kind, 2, cx);
            if write_fails {
                host.fail_layout();
            }
            host.fail_reads(1, 1);
            cx.update(|cx| host.bridge.set_desktop(fifth(), cx));
            cx.run_until_parked();
            let mut stored = fifth();
            let receipt = if write_fails {
                Err("disk full".into())
            } else {
                second(&mut stored);
                Ok(Written)
            };
            host.stored(&[(Layout, receipt)], usize::from(!write_fails), &stored);
            assert_eq!(cx.read(|cx| host.visible(cx)), fifth());
            assert_eq!(host.confirmed(), fifth());
            assert_eq!(host.reads(), 5);
            cx.update(|cx| host.bridge.set_desktop(stored.clone(), cx));
            host.check(cx, &[], 0, &stored);
            host.close();
        }
    }
}

#[gpui::test]
fn an_unreadable_first_drag_uses_the_sent_frame_only_when_the_write_succeeded(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        for failed in [true, false] {
            let host = Host::new(kind, cx);
            host.fail_read();
            if failed {
                host.fail_layout();
            }
            cx.update(|cx| {
                host.layout(cx, first);
                host.layout(cx, |saved| saved.cards.items[1].frame.left = 256.0);
            });
            if failed {
                host.check(cx, &[(Layout, Err("disk full".into()))], 0, &pair());
                assert_eq!(host.reads(), 1);
            } else {
                host.check(cx, &[(Layout, Ok(Written)), (Layout, Ok(Written))], 2, &pair());
                assert_eq!(host.reads(), 3);
            }
            assert_eq!(host.confirmed(), pair());
            host.close();
        }
    }
}

#[gpui::test]
fn a_failed_first_drag_can_only_be_followed_by_a_distinct_new_drop(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        let host = Host::new(kind, cx);
        host.fail_layout();
        host.fail_read();
        cx.update(|cx| {
            host.layout(cx, first);
            host.layout(cx, second);
        });
        let mut expected = pair();
        second(&mut expected);
        host.check(cx, &[(Layout, Err("disk full".into())), (Layout, Ok(Written))], 1, &expected);
        assert_eq!(host.confirmed(), expected);
        host.close();
    }
}

#[gpui::test]
fn missing_evidence_at_release_cannot_be_filled_in_by_the_readback(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        let host = Host::new(kind, cx);
        host.fail_read();
        cx.update(|cx| {
            host.patch(1, 0, "Paris", cx);
            let kernel = host.bridge.kernel.take();
            host.layout(cx, second);
            *host.bridge.kernel.borrow_mut() = kernel;
        });
        cx.run_until_parked();
        let mut stored = pair();
        city(&mut stored, 0, 1, "Paris");
        host.stored(&[(Card(1, 1), Ok(Written))], 1, &stored);
        assert_eq!(host.confirmed(), pair());
        assert_eq!(cx.read(|cx| host.visible(cx)), pair());
        cx.update(|cx| host.bridge.set_desktop(stored.clone(), cx));
        host.check(cx, &[], 0, &stored);
        host.close();
    }
}

#[gpui::test]
fn a_raw_duplicate_cannot_be_cleaned_into_the_owner_of_a_pending_move(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        let host = waiting(kind, 2, cx);
        let mut raw = fifth();
        raw.cards.items.push(raw.cards.items[1].clone());
        host.external(&raw);
        let cleaned = raw.cleaned();
        cx.update(|cx| host.bridge.set_desktop(cleaned.clone(), cx));
        host.check(cx, &[], 0, &cleaned);
        assert_eq!(host.confirmed(), cleaned);
        host.close();
    }
}

#[gpui::test]
fn a_busy_installation_at_commit_does_not_defer_the_move_to_a_later_write(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        let host = waiting(kind, 2, cx);
        cx.update(|cx| host.bridge.set_desktop(fifth(), cx));
        host.busy(|| cx.run_until_parked());
        host.check(cx, &[], 0, &fifth());
        cx.update(|cx| host.patch(2, 0, "Tokyo", cx));
        let mut expected = fifth();
        city(&mut expected, 1, 1, "Tokyo");
        host.check(cx, &[(Card(2, 1), Ok(Written))], 1, &expected);
        host.close();
    }
}

#[gpui::test]
fn an_idle_failed_read_rejects_a_partial_notification_and_refreshes_before_a_new_drag(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        let host = Host::new(kind, cx);
        host.fail_reads(0, 2);
        cx.update(|cx| {
            host.patch(1, 0, "Paris", cx);
            host.patch(1, 1, "Rome", cx);
        });
        cx.run_until_parked();
        let mut external = pair();
        city(&mut external, 0, 1, "Paris");
        host.stored(&[(Card(1, 1), Ok(Written))], 1, &external);
        cx.update(|cx| host.bridge.set_desktop(Saved::default(), cx));
        assert_eq!(host.confirmed(), pair());
        assert_eq!(cx.read(|cx| host.visible(cx)), pair());
        assert_eq!(host.reads(), 2);
        let mut locked = external.clone();
        locked.settings.locked = true;
        host.external_edit(&external, &locked);
        cx.update(|cx| host.layout(cx, second));
        host.check(cx, &[], 0, &locked);
        assert_eq!(host.confirmed(), locked);
        host.close();
    }
}

#[gpui::test]
fn one_conflicting_drop_does_not_discard_a_different_cards_pending_resize(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        let host = Host::new(kind, cx);
        let mut original = pair();
        original.cards.add(PLUGIN, "clock", Home::default(), Frame::new(688.0, 16.0, 208.0, 144.0)).unwrap();
        host.external_edit(&pair(), &original);
        let mut external = original.clone();
        external.cards.items[1].frame.left = 384.0;
        host.fail_read();
        cx.update(|cx| {
            host.bridge.set_desktop(original.clone(), cx);
            host.patch(1, 0, "Paris", cx);
            host.layout(cx, second);
            host.layout(cx, |saved| saved.cards.items[2].frame.width = 320.0);
            host.external_edit(&original, &external);
        });
        city(&mut external, 0, 1, "Paris");
        external.cards.items[2].frame.width = 320.0;
        host.check(cx, &[(Card(1, 1), Ok(Written)), (Layout, Ok(Written))], 2, &external);
        assert_eq!(host.confirmed(), external);
        host.close();
    }
}
