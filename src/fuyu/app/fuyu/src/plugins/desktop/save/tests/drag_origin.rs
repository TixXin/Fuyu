mod recovery;

use app_shell_ui::{Standing, desktop::DesktopDeed};
use fuyu_api::PluginRuntime;

use super::*;

fn initial() -> Saved {
    let mut saved = pair();
    saved.settings.on = true;
    saved.cards.items[0].click_through = false;
    saved
}

fn ready(kind: PluginRuntime, cx: &mut TestAppContext) -> Host {
    let host = Host::new(kind, cx);
    host.external_edit(&pair(), &initial());
    cx.update(|cx| host.bridge.set_desktop(initial(), cx));
    host
}

fn across(saved: &mut Saved) {
    let card = &mut saved.cards.items[0];
    card.home = Home { id: "side".into(), key: "1920,0:1920x1080".into() };
    card.frame = card.frame.at(416.0, 208.0);
}

fn taller(saved: &mut Saved) {
    saved.cards.items[1].frame.height = 240.0;
}

fn land_as(host: &Host, cx: &mut App, id: &str, shown: Option<Standing>, change: fn(&mut Saved)) {
    let desktop = host.bridge.desktop().unwrap();
    let mut actual = host.visible(cx);
    let before = actual.cards.get(id).unwrap();
    let guard = drag::guard(
        &Rc::downgrade(&host.bridge), desktop.entity_id(), &before.plugin, &before.widget, shown,
    ).unwrap();
    let from = (before.home.clone(), before.frame);
    let mut expected = actual.clone();
    change(&mut expected);
    let after = expected.cards.get(id).unwrap();
    guard(id, from, (after.home.clone(), after.frame), &mut || {
        actual.cards.put(id, after.home.clone(), after.frame)
    });
    assert_eq!(actual, expected);
    desktop.update(cx, |desk, cx| desk.set(actual.settings, actual.cards, cx));
    assert_eq!(host.visible(cx), expected);
}

fn land(host: &Host, cx: &mut App, id: &str, change: fn(&mut Saved)) {
    land_as(host, cx, id, Some(Standing::Ready), change);
}

fn changed(host: &Host, cx: &mut App) {
    host.bridge.desktop_told(DesktopDeed::Changed(host.visible(cx).cards), cx);
}

#[gpui::test]
fn reinstall_before_the_deferred_message_or_after_dispatch_cannot_claim_a_drop(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        for queued in [false, true] {
            let host = ready(kind, cx);
            let first = host.owner();
            cx.update(|cx| {
                land(&host, cx, "1", across);
                host.stored(&[], 0, &initial());
                if queued {
                    changed(&host, cx);
                }
                host.install("replacement");
                assert_eq!(first.version, host.owner().version);
                assert_eq!(first.same_package(&host.owner()), Some(false));
                changed(&host, cx);
            });
            host.check(cx, &[], 0, &initial());
            cx.update(|cx| host.patch(1, 0, "Tokyo", cx));
            let mut expected = initial();
            city(&mut expected, 0, 1, "Tokyo");
            host.check(cx, &[(Card(1, 1), Ok(Written))], 1, &expected);
            host.close();
        }
    }
}

#[gpui::test]
fn an_old_drop_does_not_block_a_fresh_resize_switch_or_configuration(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        let host = ready(kind, cx);
        let mut external = initial();
        city(&mut external, 0, 1, "Lima");
        cx.update(|cx| {
            land(&host, cx, "1", across);
            host.install("new");
            land(&host, cx, "2", taller);
            host.external_edit(&initial(), &external);
            host.bridge.set_desktop(external.clone(), cx);
            let mut both = initial();
            across(&mut both);
            taller(&mut both);
            assert_eq!(host.visible(cx), both);
            host.layout(cx, |s| { assert!(s.cards.set_click_through("1", true)); });
            host.patch(2, 0, "Rome", cx);
            changed(&host, cx);
        });
        let mut expected = external;
        taller(&mut expected);
        expected.cards.items[0].click_through = true;
        city(&mut expected, 1, 1, "Rome");
        host.check(cx, &[(Layout, Ok(Written)), (Card(2, 1), Ok(Written))], 2, &expected);
        assert_eq!(host.confirmed(), expected);
        host.close();
    }
}

#[gpui::test]
fn a_drop_behind_a_card_write_keeps_the_installation_from_release(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        let host = ready(kind, cx);
        cx.update(|cx| {
            let send = host.hold(cx, |s| city(s, 0, 1, "Tokyo"));
            land(&host, cx, "1", across);
            changed(&host, cx);
            host.install("new");
            land(&host, cx, "2", taller);
            changed(&host, cx);
            host.patch(2, 0, "Rome", cx);
            send(cx);
        });
        let mut expected = initial();
        taller(&mut expected);
        city(&mut expected, 1, 1, "Rome");
        host.check(cx, &[
            (Card(1, 1), Ok(Conflict)), (Layout, Ok(Written)), (Card(2, 1), Ok(Written)),
        ], 2, &expected);
        host.close();
    }
}

#[gpui::test]
fn a_new_drop_on_the_same_card_outlives_the_first_receipt(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        for replaced in [false, true] {
            let host = ready(kind, cx);
            cx.update(|cx| {
                land(&host, cx, "1", across);
                changed(&host, cx);
                if replaced {
                    host.install("new");
                }
                land(&host, cx, "1", |s| s.cards.items[0].frame.left = 576.0);
                changed(&host, cx);
            });
            let mut expected = initial();
            across(&mut expected);
            expected.cards.items[0].frame.left = 576.0;
            let count = if replaced { 1 } else { 2 };
            let calls: Vec<_> = (0..count).map(|_| (Layout, Ok(Written))).collect();
            host.check(cx, &calls, count, &expected);
            host.close();
        }
    }
}

#[gpui::test]
fn the_current_installation_keeps_a_new_configuration_on_the_moved_card(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        let host = ready(kind, cx);
        let mut expected = initial();
        city(&mut expected, 0, 1, "Oslo");
        cx.update(|cx| {
            land(&host, cx, "1", across);
            changed(&host, cx);
            host.external_edit(&initial(), &expected);
        });
        across(&mut expected);
        host.check(cx, &[(Layout, Ok(Written))], 1, &expected);
        host.close();
    }
}

#[gpui::test]
fn a_busy_removed_or_unverifiable_owner_does_not_block_an_independent_switch(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        for unavailable in 0..3 {
            let host = ready(kind, cx);
            cx.update(|cx| {
                land(&host, cx, "2", taller);
                host.layout(cx, |s| { assert!(s.cards.set_click_through("1", true)); });
            });
            match unavailable {
                0 => host.busy(|| cx.run_until_parked()),
                1 => host.uninstall(),
                _ => host.fail_raw(),
            }
            let mut expected = initial();
            expected.cards.items[0].click_through = true;
            host.check(cx, &[(Layout, Ok(Written))], 1, &expected);
            cx.update(|cx| changed(&host, cx));
            host.check(cx, &[], 0, &expected);
            host.close();
        }
    }
}
