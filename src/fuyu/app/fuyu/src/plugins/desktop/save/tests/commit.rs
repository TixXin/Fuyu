use app_shell_ui::{Standing, desktop::DesktopDeed};
use fuyu_api::PluginRuntime;

use super::*;

const OTHER: &str = "@b/weather";

fn original() -> Saved {
    let mut saved = pair();
    saved.settings.on = true;
    saved.cards.made = 410;
    saved.cards.items[0].id = "41".into();
    saved.cards.items[0].click_through = false;
    saved.cards.items[1].id = "410".into();
    saved.cards.items[1].plugin = OTHER.into();
    saved
}

fn across(saved: &mut Saved) {
    let card = &mut saved.cards.items[0];
    card.home = Home { id: "side".into(), key: "1920,0:1920x1080".into() };
    card.frame = card.frame.at(416.0, 208.0);
}

fn resize(saved: &mut Saved) {
    saved.cards.items[1].frame.width = 320.0;
    saved.cards.items[1].frame.height = 240.0;
}

fn proposal() -> Saved {
    let mut proposed = original();
    across(&mut proposed);
    resize(&mut proposed);
    proposed
}

fn open(kind: PluginRuntime, cx: &mut TestAppContext) -> Host {
    let host = Host::new(kind, cx);
    host.install_as(OTHER, "sibling", "clock");
    host.external(&original());
    cx.update(|cx| host.bridge.set_desktop(original(), cx));
    host
}

fn land(host: &Host, cx: &mut App, id: &str, shown: Option<Standing>, change: fn(&mut Saved)) {
    let desktop = host.bridge.desktop().unwrap();
    let mut visible = host.visible(cx);
    let card = visible.cards.get(id).unwrap();
    let guard = drag::guard(
        &Rc::downgrade(&host.bridge), desktop.entity_id(), &card.plugin, &card.widget, shown,
    ).unwrap();
    let from = (card.home.clone(), card.frame);
    let mut proposed = visible.clone();
    change(&mut proposed);
    let after = proposed.cards.get(id).unwrap();
    guard(id, from, (after.home.clone(), after.frame), &mut || {
        visible.cards.put(id, after.home.clone(), after.frame)
    });
    assert_eq!(visible, proposed);
    desktop.update(cx, |desk, cx| desk.set(visible.settings, visible.cards, cx));
}

fn both(host: &Host, cx: &mut TestAppContext, shown: Option<Standing>) -> Job {
    let job = cx.update(|cx| {
        land(host, cx, "41", shown, across);
        land(host, cx, "410", Some(Standing::Ready), resize);
        host.hold_layout(cx)
    });
    assert_eq!(job.original, original());
    assert_eq!(job.layout(), &proposal());
    assert_eq!(cx.read(|cx| host.visible(cx)), proposal());
    host.stored(&[], 0, &original());
    job
}

fn receipt(host: &Host, job: &Job, result: Result<DesktopSave, String>, cx: &mut App) {
    let desktop = host.bridge.desktop().unwrap();
    host.bridge.desktop_saved(&desktop, job, result, cx);
}

fn changed(host: &Host, cx: &mut App) {
    host.bridge.desktop_told(DesktopDeed::Changed(host.visible(cx).cards), cx);
}

#[gpui::test]
fn a_same_version_reinstall_while_waiting_leaves_only_the_sibling_resize(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        let host = open(kind, cx);
        let first = host.owner();
        let sibling = host.owner_of(OTHER);
        let mut job = both(&host, cx, Some(Standing::Ready));
        let mut current = original();
        city(&mut current, 0, 1, "Oslo");
        city(&mut current, 1, 1, "Tokyo");
        host.external_edit(&original(), &current);
        let result = host.write_waiting(&mut job, &current, &proposal(), || {
            host.install("replacement");
            assert_eq!(first.version, host.owner().version);
            assert_eq!(first.same_package(&host.owner()), Some(false));
            assert_eq!(sibling.same_package(&host.owner_of(OTHER)), Some(true));
            host.stored(&[], 0, &current);
        });
        assert_eq!(result, Ok(Written));
        let mut sent = original();
        resize(&mut sent);
        assert_eq!(job.layout(), &sent);
        resize(&mut current);
        host.stored(&[(Layout, Ok(Written))], 1, &current);
        assert_eq!(host.confirmed(), original());
        cx.update(|cx| {
            receipt(&host, &job, result, cx);
            changed(&host, cx);
        });
        host.check(cx, &[], 0, &current);
        assert_eq!(host.confirmed(), current);
        host.close();
    }
}

#[gpui::test]
fn a_failed_trial_or_a_still_missing_widget_keeps_its_move_but_a_returned_package_cannot(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        for trial in [true, false] {
            for replaced in [false, true] {
                let host = open(kind, cx);
                let first = host.owner();
                if !trial {
                    host.uninstall();
                }
                let mut job = both(&host, cx, trial.then_some(Standing::Ready));
                let result = host.write_waiting(&mut job, &original(), &proposal(), || {
                    if trial {
                        host.failed_trial();
                        assert_eq!(first.same_package(&host.owner()), Some(true));
                    }
                    if replaced {
                        host.install("returned");
                    }
                });
                let mut expected = original();
                resize(&mut expected);
                if !replaced {
                    across(&mut expected);
                }
                assert_eq!(job.layout(), &expected);
                assert_eq!(result, Ok(Written));
                cx.update(|cx| receipt(&host, &job, result, cx));
                host.check(cx, &[(Layout, Ok(Written))], 1, &expected);
                host.close();
            }
        }
    }
}

#[gpui::test]
fn recreated_instance_desktop_or_kernel_retire_their_old_gestures(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        for replacement in ["card", "desktop", "kernel"] {
            let host = open(kind, cx);
            let mut job = both(&host, cx, Some(Standing::Ready));
            let old = host.bridge.desktop().unwrap();
            let result = host.write_waiting(&mut job, &original(), &proposal(), || {
                cx.update(|cx| {
                    match replacement {
                        "desktop" => host.attach(original(), cx),
                        "kernel" => host.rebind_kernel(),
                        _ => {
                            let mut without = original();
                            without.cards.remove("41").unwrap();
                            host.bridge.set_desktop(without, cx);
                            host.bridge.set_desktop(original(), cx);
                        }
                    }
                });
            });
            let mut expected = original();
            let sibling_saved = replacement == "card";
            if sibling_saved {
                resize(&mut expected);
            }
            let outcome = if sibling_saved { Written } else { Conflict };
            assert_eq!(result, Ok(outcome));
            assert_eq!(job.layout(), &expected);
            cx.update(|cx| host.bridge.desktop_saved(&old, &job, result, cx));
            host.check(cx, &[(Layout, Ok(outcome))], usize::from(sibling_saved), &expected);
            host.close();
        }
    }
}

fn fresh(saved: &mut Saved) {
    saved.cards.items[0].home = Home { id: "third".into(), key: "3840,0:1920x1080".into() };
    saved.cards.items[0].frame = saved.cards.items[0].frame.at(576.0, 256.0);
}

fn taller(saved: &mut Saved) {
    saved.cards.items[1].frame.height = 288.0;
}

#[gpui::test]
fn a_new_drop_and_a_pending_resize_survive_a_partial_or_unreadable_receipt(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        for unreadable in [false, true] {
            let host = open(kind, cx);
            let mut job = both(&host, cx, Some(Standing::Ready));
            let result = host.write_waiting(&mut job, &original(), &proposal(), || {
                host.install("new");
                cx.update(|cx| {
                    land(&host, cx, "41", Some(Standing::Ready), fresh);
                    land(&host, cx, "410", Some(Standing::Ready), taller);
                    changed(&host, cx);
                });
            });
            let mut saved = original();
            resize(&mut saved);
            assert_eq!(job.layout(), &saved);
            assert_eq!(result, Ok(Written));
            host.stored(&[(Layout, Ok(Written))], 1, &saved);
            if unreadable {
                host.fail_read();
            }
            let mut expected = saved;
            fresh(&mut expected);
            taller(&mut expected);
            cx.update(|cx| {
                receipt(&host, &job, result, cx);
                let reads = host.reads();
                receipt(&host, &job, Ok(Conflict), cx);
                assert_eq!(host.reads(), reads);
                assert_eq!(host.visible(cx), expected);
            });
            host.check(cx, &[(Layout, Ok(Written))], 1, &expected);
            assert_eq!(host.confirmed(), expected);
            cx.update(|cx| receipt(&host, &job, Ok(Written), cx));
            host.check(cx, &[], 0, &expected);
            host.close();
        }
    }
}

#[gpui::test]
fn a_new_round_trip_to_the_rejected_endpoint_is_still_a_fresh_drop(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        let host = open(kind, cx);
        let mut job = both(&host, cx, Some(Standing::Ready));
        let result = host.write_waiting(&mut job, &original(), &proposal(), || host.install("new"));
        let mut stored = original();
        resize(&mut stored);
        host.stored(&[(Layout, Ok(Written))], 1, &stored);
        cx.update(|cx| {
            land(&host, cx, "41", Some(Standing::Ready), fresh);
            changed(&host, cx);
            land(&host, cx, "41", Some(Standing::Ready), across);
            changed(&host, cx);
            assert_eq!(host.visible(cx), proposal());
            receipt(&host, &job, result, cx);
        });
        host.check(cx, &[(Layout, Ok(Written))], 1, &proposal());
        host.close();
    }
}

#[gpui::test]
fn an_unreadable_partial_write_waits_for_confirmation_without_resubmitting_either_card(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        let host = open(kind, cx);
        let mut job = both(&host, cx, Some(Standing::Ready));
        let result = host.write_waiting(&mut job, &original(), &proposal(), || host.install("new"));
        let mut stored = original();
        resize(&mut stored);
        host.fail_read();
        cx.update(|cx| receipt(&host, &job, result, cx));
        cx.run_until_parked();
        host.stored(&[(Layout, Ok(Written))], 1, &stored);
        assert_eq!(host.confirmed(), original());
        assert_eq!(cx.read(|cx| host.visible(cx)), original());
        cx.update(|cx| host.bridge.set_desktop(stored.clone(), cx));
        host.check(cx, &[], 0, &stored);
        assert_eq!(host.confirmed(), stored);
        host.close();
    }
}

#[gpui::test]
fn failed_layout_and_readback_never_replay_the_old_pair(cx: &mut TestAppContext) {
    for kind in [Rust, Node] {
        let host = open(kind, cx);
        host.fail_layout();
        host.fail_read();
        cx.update(|cx| {
            land(&host, cx, "41", Some(Standing::Ready), across);
            land(&host, cx, "410", Some(Standing::Ready), resize);
            changed(&host, cx);
            host.install("fresh");
            land(&host, cx, "41", Some(Standing::Ready), fresh);
            changed(&host, cx);
        });
        let mut expected = original();
        fresh(&mut expected);
        host.check(cx, &[(Layout, Err("disk full".into())), (Layout, Ok(Written))], 1, &expected);
        cx.update(|cx| changed(&host, cx));
        host.check(cx, &[], 0, &expected);
        host.close();
    }
}
