use app_kit::badge::Keys;
use app_shell_core::{
    arbiter::{
        attention::{Cause, Refused},
        banner::{Banner, Button, Closed, USUAL_MS},
        desk::Reply,
        lane::Lane,
    },
    open::session::OpenedBy,
};
use gpui::TestAppContext;

use super::{AWAY, BAR, Bench, bench, notice};
use crate::{Deed, Face, Notice};

mod head_open;
mod intent;
mod revision;
mod room;

fn closed(plugin: &str, id: &str, why: Closed) -> Deed {
    Deed::BannerClosed {
        plugin: plugin.to_owned(),
        id: id.to_owned(),
        why,
    }
}

fn shown(plugin: &str, id: &str) -> Deed {
    Deed::BannerShown {
        plugin: plugin.to_owned(),
        id: id.to_owned(),
    }
}

#[gpui::test]
fn a_banner_shows_leaves_by_itself_and_the_next_one_follows(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let first = bench.ask(|island, window, cx| island.notify_user(notice("a", "1"), window, cx));
    let second = bench.ask(|island, window, cx| island.notify_user(notice("b", "2"), window, cx));
    assert_eq!((first, second), (Reply::Shown, Reply::Queued { ahead: 1 }));
    assert_eq!(bench.face(), Face::Card);
    bench.wait(500);
    assert!(bench.shows("go 1") && !bench.shows("go 2"));
    bench.wait(USUAL_MS as u64 + 50);
    assert!(bench.shows("go 2"));
    bench.wait(USUAL_MS as u64 + 50);
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Bar);
    let expired = Closed::Expired;
    assert_eq!(
        bench.deeds(),
        [
            shown("a", "1"),
            closed("a", "1", expired),
            shown("b", "2"),
            closed("b", "2", expired)
        ]
    );
}

#[gpui::test]
fn answering_and_dismissing_are_told_apart(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.ask(|island, window, cx| {
        island.notify_user(notice("a", "1"), window, cx);
        island.notify_user(notice("a", "2"), window, cx);
    });
    bench.wait(500);
    bench.deeds();
    bench.press("go 1");
    let pressed = Deed::BannerPressed {
        plugin: "a".to_owned(),
        id: "1".to_owned(),
        action: "go".to_owned(),
    };
    assert_eq!(
        bench.deeds(),
        [pressed, closed("a", "1", Closed::Acted), shown("a", "2")]
    );
    bench.wait(1_000);
    bench.press("知道了");
    assert_eq!(bench.deeds(), [closed("a", "2", Closed::Dismissed)]);
}

#[gpui::test]
fn hovering_a_plugin_banner_with_buttons_opens_the_panel_and_keeps_its_actions(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.ask(|island, window, cx| island.notify_user(notice("a", "1"), window, cx));
    bench.wait(500);
    bench.move_to(BAR);
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Panel);
    assert!(bench.shows("go 1"));
}

#[gpui::test]
fn the_pointer_keeps_a_banner_and_does_not_open_the_island(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let mut plain = notice("a", "1");
    plain.banner.buttons.clear();
    bench.ask(|island, window, cx| island.notify_user(plain, window, cx));
    bench.wait(500);
    bench.move_to(BAR);
    bench.wait(USUAL_MS as u64 * 2);
    assert_eq!(bench.face(), Face::Card);
    bench.move_to(AWAY);
    bench.wait(USUAL_MS as u64);
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Bar);
}

#[gpui::test]
fn a_banner_is_drawn_inside_an_open_island(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.ask(|island, window, cx| {
        island.unfold(OpenedBy::Click, window, cx);
        let asked = Notice {
            banner: Banner {
                lane: Lane::NeedsYou,
                cause: Cause::NeedsAnswer,
                has_view: true,
                ..notice("a", "1").banner
            },
            ..Notice::default()
        };
        island.notify_user(asked, window, cx);
    });
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Panel);
    assert!(bench.shows("go 1") && bench.shows("view a 1") && bench.shows("inside a"));
}

#[gpui::test]
fn too_many_banners_are_refused_and_leave_nothing_behind(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let replies = bench.ask(|island, window, cx| {
        ["1", "2", "3", "4"].map(|id| island.notify_user(notice("a", id), window, cx))
    });
    assert!(matches!(replies[3], Reply::Refused(Refused::Quota { .. })));
    bench.ask(|island, window, cx| island.plugin_stopped("a", window, cx));
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Bar);
}

#[gpui::test]
fn a_button_that_makes_you_wait_waits_again_on_the_next_banner(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let guarded = |id: &str| {
        let mut notice = notice("a", id);
        notice.banner.buttons[0].delay_ms = 500;
        notice
    };
    let presses = |bench: &mut super::Bench| {
        let pressed = |deed: &Deed| matches!(deed, Deed::BannerPressed { .. });
        bench.deeds().iter().filter(|deed| pressed(deed)).count()
    };
    bench.ask(|island, window, cx| island.notify_user(guarded("1"), window, cx));
    bench.ask(|island, window, cx| island.notify_user(guarded("2"), window, cx));
    for name in ["go 1", "go 2"] {
        bench.wait(100);
        bench.wait(300);
        bench.press(name);
        assert_eq!(presses(&mut bench), 0);
        bench.wait(250);
        bench.press(name);
        assert_eq!(presses(&mut bench), 1);
    }
}

fn asking(id: &str) -> Notice {
    let mut asking = notice("a", id);
    asking.banner.lane = Lane::NeedsYou;
    asking.banner.has_view = true;
    asking
}

#[gpui::test]
fn a_long_card_scrolls_and_counts_as_read_at_its_end(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.ask(|island, window, cx| island.notify_user(asking("long"), window, cx));
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Card);
    assert!(bench.shows("go long") && bench.shows("往下还有"));
    assert_eq!(bench.host.read.take(), []);
    bench.wheel(BAR + gpui::point(gpui::px(0.0), gpui::px(80.0)), -200.0);
    bench.wait(100);
    assert_eq!(bench.host.read.take(), []);
    let mut pages = 0;
    while bench.ask(|island, _, cx| island.page_card(cx)) {
        bench.wait(100);
        pages += 1;
        assert!(pages < 9);
    }
    assert!(pages > 1);
    assert_eq!(bench.host.read.take(), [("long".to_owned(), true)]);
    assert!(!bench.shows("往下还有"));
}

#[gpui::test]
fn a_short_card_is_read_as_soon_as_it_is_drawn_and_each_card_is_read_anew(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.ask(|island, window, cx| {
        island.notify_user(asking("short"), window, cx);
        island.notify_user(asking("long"), window, cx);
    });
    bench.wait(1_000);
    assert_eq!(bench.host.read.take(), [("short".to_owned(), true)]);
    assert!(!bench.ask(|island, _, cx| island.page_card(cx)));
    bench.press("go short");
    bench.wait(1_000);
    assert!(bench.shows("go long"));
    assert_eq!(bench.host.read.take(), []);
    assert!(bench.ask(|island, _, cx| island.page_card(cx)));
}

pub(super) const YES: &str = "Ctrl+Alt+Y";
const NO: &str = "Ctrl+Alt+N";
const ANSWER_DELAY_MS: u32 = 500;

pub(super) fn approval(id: &str) -> Notice {
    let mut approval = asking(id);
    let button = |label: &str, shortcut: &str, after_reading| Button {
        action: label.to_owned(),
        label: label.to_owned(),
        delay_ms: ANSWER_DELAY_MS,
        shortcut: shortcut.to_owned(),
        after_reading,
        ..Button::default()
    };
    approval.banner.buttons = vec![button("allow", YES, true), button("deny", NO, false)];
    approval
}

pub(super) fn answers(bench: &Bench<'_>) -> Vec<String> {
    let answer = |deed| match deed {
        Deed::BannerPressed { action, .. } => Some(action),
        _ => None,
    };
    bench.deeds().into_iter().filter_map(answer).collect()
}

pub(super) fn key(bench: &mut Bench<'_>, key: &str) -> bool {
    let known = bench.ask(|island, window, cx| island.press_card_key(key, window, cx));
    bench.redraw();
    known
}

fn wait_for_deny(bench: &mut Bench<'_>, budget_ms: u64) {
    let mut elapsed = 0;
    loop {
        if bench.nodes().iter().any(|node| {
            node.role() == gpui::Role::Button && node.label() == Some("deny") && !node.is_disabled()
        }) {
            assert!(elapsed >= u64::from(ANSWER_DELAY_MS));
            return;
        }
        assert!(elapsed < budget_ms, "deny did not unlock within {budget_ms} ms");
        let step = (budget_ms - elapsed).min(50);
        bench.wait(step);
        elapsed += step;
    }
}

#[gpui::test]
fn a_long_request_cannot_be_allowed_before_it_was_read(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.ask(|island, window, cx| island.notify_user(approval("long"), window, cx));
    bench.wait(1_000);
    bench.press("allow");
    bench.wait(1_000);
    assert_eq!(answers(&bench), [""; 0]);
    let mut pages = 0;
    while bench.host.read.take().is_empty() {
        assert!(key(&mut bench, YES));
        pages += 1;
        assert!(pages < 9);
    }
    assert!(pages > 1);
    assert!(key(&mut bench, YES));
    assert_eq!(answers(&bench), [""; 0]);
    bench.wait(600);
    assert!(key(&mut bench, YES));
    assert_eq!(answers(&bench), ["allow"]);
    assert!(!key(&mut bench, YES));
}

#[gpui::test]
fn a_long_request_can_be_denied_without_reading_it(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.ask(|island, window, cx| island.notify_user(approval("long"), window, cx));
    assert!(key(&mut bench, NO));
    assert_eq!(answers(&bench), [""; 0]);
    wait_for_deny(&mut bench, 600);
    assert!(bench.shows("往下还有"));
    assert!(key(&mut bench, NO));
    assert_eq!(answers(&bench), ["deny"]);
    assert!(bench.host.read.take().is_empty());
}

#[gpui::test]
fn the_keys_of_a_card_are_held_only_while_it_shows(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.ask(|island, window, cx| {
        island.notify_user(approval("one"), window, cx);
        island.notify_user(approval("two"), window, cx);
    });
    wait_for_deny(&mut bench, 1_000);
    assert_eq!(
        bench.host.keys.take(),
        [vec![YES.to_owned(), NO.to_owned()]]
    );
    assert!(key(&mut bench, NO));
    assert_eq!(answers(&bench), ["deny"]);
    wait_for_deny(&mut bench, 1_000);
    assert!(bench.shows("title two"));
    assert!(bench.host.keys.take().is_empty());
    assert!(key(&mut bench, NO));
    assert_eq!(answers(&bench), ["deny"]);
    bench.wait(1_000);
    assert_eq!(bench.host.keys.take(), [Vec::<String>::new()]);
}

#[gpui::test]
fn another_request_on_the_same_card_waits_again(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let asked = |request: &str| {
        let mut asked = approval("one");
        for button in &mut asked.banner.buttons {
            button.action = format!("{} {request}", button.label);
        }
        asked
    };
    let ask = |bench: &mut Bench<'_>, request| {
        bench.ask(|island, window, cx| island.notify_user(asked(request), window, cx));
        bench.redraw();
    };
    ask(&mut bench, "first");
    bench.wait(1_000);
    ask(&mut bench, "second");
    bench.press("allow");
    assert!(key(&mut bench, YES) && key(&mut bench, NO));
    assert_eq!(answers(&bench), [""; 0]);
    bench.wait(300);
    ask(&mut bench, "second");
    bench.wait(300);
    assert!(key(&mut bench, YES));
    assert_eq!(answers(&bench), ["allow second"]);
}

#[gpui::test]
fn the_keys_on_a_card_are_the_ones_it_registers_and_the_ones_that_press_it(
    cx: &mut TestAppContext,
) {
    let mac = cfg!(target_os = "macos");
    for (keys, signs, stroke, others) in [
        (YES, "⌃⌥Y", "ctrl-alt-y", ["cmd-alt-y", "ctrl-alt-n"]),
        (NO, "⌃⌥N", "ctrl-alt-n", ["cmd-alt-n", "ctrl-alt-y"]),
        (
            "Ctrl+Shift+K",
            "⌃⇧K",
            "ctrl-shift-k",
            ["cmd-shift-k", "ctrl-alt-k"],
        ),
        (
            "Ctrl+Shift+5",
            "⌃⇧5",
            if mac { "ctrl-%" } else { "ctrl-shift-5" },
            ["ctrl-5", "ctrl-shift-4"],
        ),
        (
            "Shift+Win+J",
            "⇧⌘J",
            "shift-cmd-j",
            ["ctrl-shift-j", "ctrl-alt-j"],
        ),
    ] {
        for face in [Face::Card, Face::Panel] {
            let mut bench = bench(cx);
            let mut asked = approval("one");
            asked.banner.buttons.truncate(1);
            asked.banner.buttons[0].shortcut = keys.to_owned();
            bench.ask(|island, window, cx| {
                if face == Face::Panel {
                    island.unfold(OpenedBy::Click, window, cx);
                }
                island.notify_user(asked, window, cx);
            });
            bench.wait(1_000);
            bench.wait(1_000);
            assert_eq!(bench.face(), face);
            let registered = bench.host.keys.take().concat();
            assert_eq!(registered, [keys]);
            let nodes = bench.nodes();
            let allow = nodes.iter().find(|node| node.label() == Some("allow"));
            let drawn = allow.and_then(|node| node.keyboard_shortcut());
            assert_eq!(drawn, Some(if mac { signs } else { keys }));
            assert_eq!(
                drawn,
                Some(Keys::system_wide(&registered[0]).shown().as_ref())
            );
            for other in others {
                bench.keys(other);
                assert_eq!(answers(&bench), [""; 0], "{other} for {keys}");
            }
            bench.keys(stroke);
            assert_eq!(answers(&bench), ["allow"], "{stroke} for {keys}");
        }
    }
}

#[gpui::test]
fn one_press_that_comes_from_the_window_and_the_system_answers_once(cx: &mut TestAppContext) {
    for window_first in [true, false] {
        let mut bench = bench(cx);
        bench.ask(|island, window, cx| {
            island.unfold(OpenedBy::Click, window, cx);
            for id in ["one", "two"] {
                let mut asked = approval(id);
                asked.banner.buttons.truncate(1);
                asked.banner.buttons[0].action = format!("allow {id}");
                island.notify_user(asked, window, cx);
            }
        });
        bench.wait(1_000);
        bench.wait(1_000);
        assert_eq!(bench.face(), Face::Panel);
        if window_first {
            bench.keys("ctrl-alt-y");
            key(&mut bench, YES);
        } else {
            assert!(key(&mut bench, YES));
            bench.keys("ctrl-alt-y");
        }
        assert_eq!(
            answers(&bench),
            ["allow one"],
            "the window first: {window_first}"
        );
        bench.wait(1_000);
        bench.wait(1_000);
        assert!(key(&mut bench, YES));
        assert_eq!(answers(&bench), ["allow two"]);
    }
}

#[gpui::test]
fn pressing_a_banner_runs_its_action_or_opens_its_page_and_closes_it(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    for id in ["1", "2", "3", "4"] {
        let mut card = notice("b", id);
        card.banner.body = "read me".to_owned();
        card.on = "open-item".to_owned();
        let reply = bench.ask(|island, window, cx| island.notify_user(card, window, cx));
        assert_eq!(reply, Reply::Shown);
        bench.wait(500);
        bench.deeds();
        bench.press(&format!("title {id} read me"));
        let pressed = Deed::BannerPressed {
            plugin: "b".to_owned(),
            id: id.to_owned(),
            action: "open-item".to_owned(),
        };
        assert_eq!(bench.deeds(), [pressed, closed("b", id, Closed::Acted)]);
    }
    bench.wait(1_000);
    assert_eq!(bench.face(), Face::Bar);

    bench.ask(|island, window, cx| island.notify_user(notice("b", "5"), window, cx));
    bench.wait(500);
    bench.deeds();
    bench.press("title 5");
    assert_eq!(bench.face(), Face::Panel);
    assert_eq!(bench.active().as_deref(), Some("b"));
    assert!(bench.deeds().contains(&closed("b", "5", Closed::Acted)));

    bench.ask(|island, window, cx| {
        island.go("a", window, cx);
        let mut in_panel = notice("b", "6");
        in_panel.on = "from-panel".to_owned();
        island.notify_user(in_panel, window, cx);
    });
    bench.wait(500);
    bench.deeds();
    bench.press("title 6");
    let from_panel = Deed::BannerPressed {
        plugin: "b".to_owned(),
        id: "6".to_owned(),
        action: "from-panel".to_owned(),
    };
    assert_eq!(bench.deeds(), [from_panel, closed("b", "6", Closed::Acted)]);
    assert_eq!(bench.active().as_deref(), Some("a"));

    bench.ask(|island, window, cx| island.notify_user(notice("c", "7"), window, cx));
    bench.wait(500);
    bench.press("title 7");
    assert_eq!(bench.active().as_deref(), Some("c"));
}

#[gpui::test]
fn buttons_controls_and_dragging_do_not_open_the_banner(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let mut long = asking("long");
    long.on = "card".to_owned();
    bench.ask(|island, window, cx| island.notify_user(long, window, cx));
    bench.wait(1_000);
    bench.deeds();
    bench.press("往下还有");
    assert_eq!(bench.deeds(), []);
    bench.press("go long");
    assert_eq!(answers(&bench), ["go"]);

    let mut controls = asking("controls");
    controls.on = "card".to_owned();
    bench.ask(|island, window, cx| island.notify_user(controls, window, cx));
    bench.wait(1_000);
    bench.deeds();
    bench.press("volume");
    assert_eq!(bench.deeds(), []);
    bench.press("row one");
    assert_eq!(bench.deeds(), []);

    let (left, top, _, _) = bench.sides("title controls").expect("card bounds");
    let from = gpui::point(gpui::px(left as f32 + 24.0), gpui::px(top as f32 + 12.0));
    let to = gpui::point(gpui::px(left as f32 + 64.0), gpui::px(top as f32 + 12.0));
    let plain = gpui::Modifiers::default();
    bench
        .cx
        .simulate_mouse_down(from, gpui::MouseButton::Left, plain);
    bench
        .cx
        .simulate_mouse_move(to, Some(gpui::MouseButton::Left), plain);
    bench
        .cx
        .simulate_mouse_up(to, gpui::MouseButton::Left, plain);
    bench.redraw();
    assert_eq!(bench.deeds(), []);
    assert!(bench.shows("title controls"));

    bench.press("知道了");
    assert_eq!(bench.deeds(), [closed("a", "controls", Closed::Dismissed)]);
}

#[gpui::test]
fn a_banner_that_waits_for_an_answer_opens_without_closing(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let mut sealed = approval("1");
    sealed.banner.sealed = true;
    sealed.on = "inspect".to_owned();
    bench.ask(|island, window, cx| island.notify_user(sealed, window, cx));
    bench.wait(1_000);
    bench.deeds();
    let (left, top, _, _) = bench.sides("title 1").expect("card bounds");
    bench.click(gpui::point(
        gpui::px(left as f32 + 24.0),
        gpui::px(top as f32 + 12.0),
    ));
    let inspected = Deed::BannerPressed {
        plugin: "a".to_owned(),
        id: "1".to_owned(),
        action: "inspect".to_owned(),
    };
    assert_eq!(bench.deeds(), [inspected]);
    assert!(bench.shows("allow"));
    bench.ask(|island, window, cx| island.withdraw("a", "1", window, cx));

    let mut question = notice("b", "2");
    question.banner.lane = Lane::NeedsYou;
    question.banner.cause = Cause::NeedsAnswer;
    question.banner.buttons = vec![
        Button {
            action: "yes".to_owned(),
            label: "yes".to_owned(),
            ..Button::default()
        },
        Button {
            action: "no".to_owned(),
            label: "no".to_owned(),
            ..Button::default()
        },
    ];
    bench.ask(|island, window, cx| island.notify_user(question, window, cx));
    bench.wait(500);
    bench.deeds();
    bench.press("title 2");
    assert_eq!(bench.face(), Face::Panel);
    assert_eq!(bench.active().as_deref(), Some("b"));
    let still = !bench
        .deeds()
        .iter()
        .any(|deed| matches!(deed, Deed::BannerClosed { .. }));
    bench.wait(500);
    assert!(still && bench.shows("yes"));
}

#[gpui::test]
fn a_banner_with_nowhere_to_go_is_not_a_button(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    bench.ask(|island, window, cx| island.notify_user(notice("nobody", "1"), window, cx));
    bench.wait(500);
    bench.deeds();
    let nodes = bench.nodes();
    let card = nodes
        .iter()
        .find(|node| node.label() == Some("title 1"))
        .expect("the banner is drawn");
    assert_eq!(card.role(), gpui::Role::Status);
    bench.press("title 1");
    assert_eq!(bench.deeds(), []);
    assert_eq!(bench.face(), Face::Card);
}

fn focus_card(bench: &mut Bench<'_>, label: &str) {
    for _ in 0..16 {
        let focused = bench.cx.update(|window, _| {
            let tree = window.last_a11y_tree_update()?;
            let (_, node) = tree.nodes.iter().find(|(id, _)| *id == tree.focus)?;
            node.label().map(str::to_owned)
        });
        if focused.as_deref() == Some(label) {
            return;
        }
        bench.keys("tab");
    }
    panic!("could not focus {label:?}");
}

#[gpui::test]
fn the_keyboard_opens_a_focused_banner(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    for (id, key_name, action) in [("1", "enter", "by-enter"), ("2", "space", "by-space")] {
        let mut card = notice("b", id);
        card.on = action.to_owned();
        bench.ask(|island, window, cx| island.notify_user(card, window, cx));
        bench.wait(500);
        bench.deeds();
        focus_card(&mut bench, &format!("title {id}"));
        bench.press_key(key_name);
        let pressed = Deed::BannerPressed {
            plugin: "b".to_owned(),
            id: id.to_owned(),
            action: action.to_owned(),
        };
        assert_eq!(bench.deeds(), [pressed, closed("b", id, Closed::Acted)]);
    }
}

#[gpui::test]
fn mouse_and_system_keys_share_the_button_lock_and_confirmation(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let mut asked = approval("confirm");
    asked.banner.buttons[0].disabled = true;
    asked.banner.buttons[1].busy = true;
    bench.ask(|island, window, cx| island.notify_user(asked.clone(), window, cx));
    bench.wait(1000);
    bench.press("deny");
    key(&mut bench, YES);
    key(&mut bench, NO);
    assert!(answers(&bench).is_empty());
    asked.banner.buttons[1].busy = false;
    asked.banner.buttons[1].confirm = "sure?".into();
    bench.ask(|island, window, cx| island.notify_user(asked, window, cx));
    bench.wait(1000);
    assert!(key(&mut bench, NO));
    assert!(answers(&bench).is_empty());
    assert!(bench.shows("sure?"));
    bench.wait(300);
    bench.press("sure?");
    assert_eq!(answers(&bench), ["deny"]);
}
