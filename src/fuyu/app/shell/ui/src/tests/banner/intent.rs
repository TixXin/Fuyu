use std::{cell::RefCell, rc::Rc};

use app_kit::{Lang, Spec, Theme, install};
use app_shell_core::{
    arbiter::desk::{Desk, Wishes},
    open::collapse::Trigger,
    settings::IslandSettings,
};
use gpui::{
    AnyElement, App, Modifiers, MouseButton, Pixels, Point, Size, TestAppContext, Window, point, px,
    size,
};

use super::{
    Banner, Bench, Button, Cause, Closed, Deed, Face, Lane, Notice, YES, approval, closed,
    focus_card, key, notice, shown, wait_for_deny,
};
use crate::{
    Host, Island, PageEntry,
    tests::{AWAY, ROOM, Told, bench_with, page},
};

#[derive(Debug, PartialEq)]
enum Event {
    Inspect(Banner, String),
    Told(Deed),
}

#[derive(Default)]
struct Recorder {
    inner: Rc<Told>,
    events: RefCell<Vec<Event>>,
    cancel: RefCell<Option<String>>,
}

impl Host for Recorder {
    fn utc_offset_minutes(&self) -> i32 {
        self.inner.utc_offset_minutes()
    }

    fn page(&self, page: &PageEntry, size: Size<Pixels>, window: &mut Window, cx: &mut App) -> AnyElement {
        self.inner.page(page, size, window, cx)
    }

    fn banner(&self, plugin: &str, id: &str, window: &mut Window, cx: &mut App) -> AnyElement {
        self.inner.banner(plugin, id, window, cx)
    }

    fn banner_read(&self, plugin: &str, id: &str, read: bool, cx: &mut App) {
        self.inner.banner_read(plugin, id, read, cx);
    }

    fn dismiss_action(&self, _: &Banner) -> Option<String> {
        self.cancel.borrow().clone()
    }

    fn inspect_banner(&self, banner: &Banner, action: &str, _: &mut App) -> bool {
        self.events.borrow_mut().push(Event::Inspect(banner.clone(), action.into()));
        true
    }

    fn told(&self, deed: Deed, cx: &mut App) {
        self.events.borrow_mut().push(Event::Told(deed.clone()));
        self.inner.told(deed, cx);
    }
}

fn recording(cx: &mut TestAppContext) -> (Bench<'_>, Rc<Recorder>) {
    cx.update(|cx| install(Theme::new(&Spec::default()), cx));
    let host = Rc::new(Recorder::default());
    let given = host.clone();
    let (island, cx) = cx.add_window_view(move |_, cx| {
        let desk = Desk::new(Wishes::default(), []);
        let settings = IslandSettings { trigger: Trigger::Click, ..IslandSettings::default() };
        let mut island = Island::new(given, settings, desk, ROOM);
        island.set_pages(vec![page("a"), page("b")], cx);
        island
    });
    cx.simulate_resize(size(px(1000.0), px(700.0)));
    cx.simulate_accessibility_activation();
    let mut bench = Bench { island, host: host.inner.clone(), cx };
    bench.move_to(AWAY);
    (bench, host)
}

fn press(plugin: &str, id: &str, action: &str) -> Event {
    Event::Told(Deed::BannerPressed {
        plugin: plugin.into(),
        id: id.into(),
        action: action.into(),
    })
}

fn put(bench: &mut Bench<'_>, card: Notice) {
    bench.ask(|island, window, cx| island.notify_user(card, window, cx));
    bench.redraw();
    bench.wait(1_000);
}

fn describes(bench: &mut Bench<'_>, text: &str) -> bool {
    bench.nodes().iter().any(|node| node.description() == Some(text))
}

fn title(bench: &mut Bench<'_>) -> Point<Pixels> {
    let (x, y, _, _) = bench.sides("title one").unwrap();
    point(px(x as f32 + 24.0), px(y as f32 + 12.0))
}

fn request(revision: u64) -> Notice {
    let mut card = approval("one");
    card.banner.sealed = true;
    card.banner.revision = revision;
    card.on = "allow".into();
    card
}

#[gpui::test]
fn inspecting_does_not_spend_the_answer_even_when_the_actions_have_the_same_name(cx: &mut TestAppContext) {
    for answer in ["deny", "allow"] {
        let (mut bench, host) = recording(cx);
        let first = request(7);
        put(&mut bench, first.clone());
        put(&mut bench, notice("b", "two"));
        if answer == "allow" {
            focus_card(&mut bench, "title one");
            bench.press_key("enter");
        } else {
            let at = title(&mut bench);
            bench.click(at);
        }
        assert!(bench.shows("allow") && bench.shows("deny"));
        if answer == "allow" {
            assert!(key(&mut bench, YES));
            assert!(!key(&mut bench, YES));
        } else {
            bench.press("deny");
        }
        assert_eq!(host.events.take(), [
            Event::Told(shown("a", "one")),
            Event::Inspect(first.banner, first.on),
            press("a", "one", answer),
            Event::Told(closed("a", "one", Closed::Acted)),
            Event::Told(shown("b", "two")),
        ]);
    }
}

#[gpui::test]
fn an_ordinary_action_still_opens_once_without_inspecting_the_queued_question(cx: &mut TestAppContext) {
    let (mut bench, host) = recording(cx);
    let mut card = notice("a", "one");
    card.banner.revision = 6;
    card.banner.buttons.clear();
    card.on = "open".into();
    put(&mut bench, card);
    host.events.take();
    bench.press("title one");
    assert_eq!(host.events.take(), [
        press("a", "one", "open"),
        Event::Told(closed("a", "one", Closed::Acted)),
    ]);
    put(&mut bench, request(7));
    let mut queued = request(8);
    queued.banner.id = "two".into();
    put(&mut bench, queued);
    host.events.take();
    bench.ask(|island, window, cx| island.open_banner("a", "two", window, cx));
    assert!(host.events.take().is_empty());
    assert!(bench.shows("deny"));
}

#[gpui::test]
fn unhandled_inspection_can_only_open_the_owners_page_or_stay_put(cx: &mut TestAppContext) {
    for plugin in ["b", "missing"] {
        let settings = IslandSettings { trigger: Trigger::Click, ..IslandSettings::default() };
        let mut bench = bench_with(cx, settings);
        let mut card = request(3);
        card.banner.plugin = plugin.into();
        put(&mut bench, card);
        bench.deeds();
        let at = title(&mut bench);
        bench.click(at);
        bench.wait(1_000);
        assert!(bench.shows("deny"));
        if plugin == "b" {
            assert_eq!(bench.active().as_deref(), Some("b"));
        } else {
            assert_eq!(bench.face(), Face::Card);
        }
        assert!(!bench.deeds().iter().any(|deed| {
            matches!(deed, Deed::BannerPressed { .. } | Deed::BannerClosed { .. })
        }));
        bench.press("deny");
        assert_eq!(super::answers(&bench), ["deny"]);
    }
}

#[gpui::test]
fn releasing_on_a_replacement_does_not_inspect_it(cx: &mut TestAppContext) {
    for (old, new) in [(8, 9), (8, 8), (0, 0)] {
        let (mut bench, host) = recording(cx);
        put(&mut bench, request(old));
        let at = title(&mut bench);
        bench.cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
        let mut next = request(new);
        if old == new {
            next.on = "details".into();
        }
        put(&mut bench, next.clone());
        host.events.take();
        release(&mut bench, at);
        assert!(host.events.take().is_empty());
        bench.click(at);
        bench.press("知道了");
        assert_eq!(host.events.take(), [
            Event::Inspect(next.banner, next.on),
            Event::Told(closed("a", "one", Closed::Dismissed)),
        ]);
    }
}

#[gpui::test]
fn separate_controls_and_confirmation_do_not_inspect_or_answer_the_card(cx: &mut TestAppContext) {
    let (mut bench, host) = recording(cx);
    let mut card = request(12);
    card.banner.id = "controls".into();
    card.banner.buttons[1].confirm = "sure?".into();
    bench.ask(|island, window, cx| island.notify_user(card.clone(), window, cx));
    wait_for_deny(&mut bench, 1_000);
    assert_eq!(host.events.take(), [Event::Told(shown("a", "controls"))]);
    bench.press("volume");
    bench.press("row one");
    assert!(host.events.take().is_empty());
    bench.press("deny");
    assert!(bench.shows("sure?"));
    assert!(describes(&mut bench, "sure?：再按一次确认"));
    assert!(host.events.take().is_empty());
    bench.ask(|island, window, cx| island.open_banner("a", "controls", window, cx));
    assert_eq!(host.events.take(), [Event::Inspect(card.banner, card.on)]);
    assert!(bench.shows("sure?"));
}

#[gpui::test]
fn inspecting_a_long_card_neither_marks_it_read_nor_skips_its_delay(cx: &mut TestAppContext) {
    let (mut bench, host) = recording(cx);
    let mut card = request(13);
    card.banner.id = "long".into();
    put(&mut bench, card.clone());
    host.events.take();
    let at = title(&mut bench);
    bench.click(at);
    assert!(bench.shows("往下还有"));
    assert!(describes(&mut bench, "allow：先读到末尾"));
    assert!(!describes(&mut bench, "allow：已到底，请稍候"));
    assert!(bench.host.read.take().is_empty());
    bench.press("allow");
    assert_eq!(host.events.take(), [Event::Inspect(card.banner.clone(), card.on.clone())]);
    for _ in 0..20 {
        if !bench.ask(|island, _, cx| island.page_card(cx)) {
            break;
        }
        bench.redraw();
    }
    assert_eq!(bench.host.read.take(), [("long".into(), true)]);
    assert!(!bench.shows("往下还有"));
    assert!(!describes(&mut bench, "allow：先读到末尾"));
    assert!(describes(&mut bench, "allow：已到底，请稍候"));
    bench.click(at);
    assert!(key(&mut bench, YES));
    assert_eq!(host.events.take(), [Event::Inspect(card.banner, card.on)]);
    bench.wait(499);
    assert!(describes(&mut bench, "allow：已到底，请稍候"));
    bench.wait(101);
    assert!(!describes(&mut bench, "allow：已到底，请稍候"));
    assert!(key(&mut bench, YES));
    assert_eq!(host.events.take(), [
        press("a", "long", "allow"),
        Event::Told(closed("a", "long", Closed::Acted)),
    ]);
}

#[gpui::test]
fn busy_and_disabled_answers_do_not_promise_to_unlock_after_reading(cx: &mut TestAppContext) {
    let (mut bench, host) = recording(cx);
    let mut card = request(14);
    card.banner.id = "long".into();
    card.banner.buttons[0].disabled = true;
    card.banner.buttons[1].busy = true;
    put(&mut bench, card);
    host.events.take();
    assert!(bench.shows("往下还有"));
    assert!(describes(&mut bench, "allow：已停用"));
    assert!(!describes(&mut bench, "allow：先读到末尾"));
    assert!(bench.nodes().iter().any(|node| {
        node.label() == Some("deny") && node.description() == Some("正在处理")
    }));
    bench.press("allow");
    bench.press("deny");
    assert!(host.events.take().is_empty());
    assert!(bench.host.read.take().is_empty());
}

#[gpui::test]
fn toast_inspection_needs_a_live_travelling_card_and_does_not_unlock_buttons(cx: &mut TestAppContext) {
    let (mut bench, host) = recording(cx);
    put(&mut bench, request(1));
    host.events.take();
    bench.ask(|island, window, cx| island.toast_pressed("a", "one", None, window, cx));
    assert!(host.events.take().is_empty());
    bench.ask(|island, window, cx| island.show(false, window, cx));
    assert!(bench.deeds().contains(&closed("a", "one", Closed::HandedBack)));
    let mut card = notice("a", "two");
    card.banner.revision = 2;
    card.banner.lane = Lane::NeedsYou;
    card.banner.cause = Cause::NeedsAnswer;
    card.banner.buttons.push(Button { action: "careful".into(), confirm: "sure?".into(), ..Button::default() });
    card.on = "details".into();
    put(&mut bench, card.clone());
    host.events.take();
    bench.ask(|island, window, cx| {
        island.toast_pressed("a", "two", Some("careful"), window, cx);
        island.toast_pressed("a", "two", None, window, cx);
    });
    assert_eq!(host.events.take(), [Event::Inspect(card.banner, card.on)]);
    bench.ask(|island, window, cx| {
        island.toast_pressed("a", "two", Some("go"), window, cx);
        island.toast_pressed("a", "two", Some("go"), window, cx);
    });
    assert_eq!(super::answers(&bench), ["go"]);
    host.events.take();
    bench.ask(|island, window, cx| island.toast_pressed("a", "two", None, window, cx));
    assert!(host.events.take().is_empty());
}

fn offer(plugin: &str, token: &str) -> Notice {
    let mut card = notice(plugin, "package");
    card.banner.lane = Lane::NeedsYou;
    card.banner.cause = Cause::NeedsAnswer;
    card.banner.title = "Notes 1.0".into();
    card.banner.buttons = vec![
        Button { action: token.into(), label: "skip".into(), ..Button::default() },
        Button {
            action: format!("accept {token}"),
            label: "install".into(),
            shortcut: YES.into(),
            ..Button::default()
        },
    ];
    card
}

const CLOSE_OFFER: &str = "关闭并选择「skip」";

fn hold_close(bench: &mut Bench<'_>) -> Point<Pixels> {
    let (left, top, right, bottom) = bench.sides(CLOSE_OFFER).unwrap();
    let at = point(px(((left + right) / 2.0) as f32), px(((top + bottom) / 2.0) as f32));
    bench.cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
    at
}

fn release(bench: &mut Bench<'_>, at: Point<Pixels>) {
    bench.cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
    bench.redraw();
}

#[gpui::test]
fn the_close_button_uses_the_hosts_exact_choice_in_either_order(cx: &mut TestAppContext) {
    let (mut bench, host) = recording(cx);
    let mut card = offer("a", "decline:42");
    card.banner.buttons[0].label = "Not now".into();
    card.banner.buttons[1].action = "decline:420".into();
    card.banner.buttons.reverse();
    bench.ask(|_, _, cx| Theme::new(&Spec { lang: Lang::En, ..Spec::default() }).install(cx));
    put(&mut bench, card.clone());
    assert!(bench.shows("Dismiss"));
    host.events.take();
    bench.press("Dismiss");
    assert_eq!(host.events.take(), [Event::Told(closed("a", "package", Closed::Dismissed))]);
    host.cancel.replace(Some("decline:42".into()));
    put(&mut bench, card);
    host.events.take();
    assert!(!bench.shows("Dismiss"));
    assert!(bench.shows("Not now") && bench.shows("install"));
    focus_card(&mut bench, "Close (Not now)");
    bench.press_key("enter");
    assert_eq!(host.events.take(), [
        press("a", "package", "decline:42"),
        Event::Told(closed("a", "package", Closed::Acted)),
    ]);
}

#[gpui::test]
fn a_missing_or_ambiguous_label_never_turns_an_internal_action_into_a_name(cx: &mut TestAppContext) {
    for (label, duplicate) in [("", false), ("private:1", false), ("skip", true)] {
        let (mut bench, host) = recording(cx);
        let mut card = offer("a", "private:1");
        card.banner.buttons[0].label = label.into();
        if duplicate {
            card.banner.buttons[1].action = "private:1".into();
        }
        host.cancel.replace(Some("private:1".into()));
        put(&mut bench, card);
        assert!(bench.shows("关闭"));
        assert!(!bench.shows(CLOSE_OFFER));
        assert!(!bench.shows("关闭并选择「private:1」"));
    }
}

#[gpui::test]
fn only_the_drawn_offer_can_be_cancelled_by_its_close_button(cx: &mut TestAppContext) {
    for owner in ["a", "b"] {
        let (mut bench, host) = recording(cx);
        host.cancel.replace(Some("first".into()));
        put(&mut bench, offer("a", "first"));
        let at = hold_close(&mut bench);
        host.cancel.replace(Some("second".into()));
        if owner == "b" {
            bench.ask(|island, window, cx| island.withdraw("a", "package", window, cx));
        }
        put(&mut bench, offer(owner, "second"));
        put(&mut bench, notice("c", "next"));
        host.events.take();
        release(&mut bench, at);
        assert!(host.events.take().is_empty());
        assert!(bench.shows("install"));
        assert!(!bench.shows("知道了"));
        if owner == "a" {
            bench.press(CLOSE_OFFER);
        } else {
            focus_card(&mut bench, CLOSE_OFFER);
            bench.press_key("space");
        }
        assert_eq!(host.events.take(), [
            press(owner, "package", "second"),
            Event::Told(closed(owner, "package", Closed::Acted)),
            Event::Told(shown("c", "next")),
        ]);
    }
}

#[gpui::test]
fn closing_uses_the_action_offered_at_draw_time(cx: &mut TestAppContext) {
    let (mut bench, host) = recording(cx);
    host.cancel.replace(Some("drawn".into()));
    put(&mut bench, offer("a", "drawn"));
    host.events.take();
    let position = hold_close(&mut bench);
    bench.cx.update(|window, cx| {
        host.cancel.replace(None);
        window.dispatch_event(gpui::PlatformInput::MouseUp(gpui::MouseUpEvent {
            position, button: MouseButton::Left, modifiers: Modifiers::default(), click_count: 1,
        }), cx);
    });
    bench.redraw();
    assert_eq!(host.events.take(), [
        press("a", "package", "drawn"),
        Event::Told(closed("a", "package", Closed::Acted)),
    ]);
}

#[gpui::test]
fn an_unlisted_cancel_action_never_falls_back_to_dismissal(cx: &mut TestAppContext) {
    let (mut bench, host) = recording(cx);
    host.cancel.replace(Some("obsolete".into()));
    put(&mut bench, offer("a", "current"));
    host.events.take();
    assert!(!bench.shows(CLOSE_OFFER));
    bench.press("关闭");
    assert!(host.events.take().is_empty());
    assert!(bench.shows("install"));
    bench.press("skip");
    assert_eq!(host.events.take(), [
        press("a", "package", "current"),
        Event::Told(closed("a", "package", Closed::Acted)),
    ]);
}

fn click_after_close(bench: &mut Bench<'_>, host: &Recorder, at: Point<Pixels>) {
    assert_eq!(bench.face(), Face::Bar);
    bench.click(at);
    if bench.face() == Face::Panel {
        assert_eq!(bench.active().as_deref(), Some("a"));
        assert_eq!(host.events.take(), [
            Event::Told(Deed::LastPage { key: "a".into() }),
            Event::Told(Deed::PageSeen { key: "a".into(), seen: true }),
        ]);
    } else {
        assert_eq!(bench.face(), Face::Bar);
        assert!(host.events.take().is_empty());
    }
}

#[gpui::test]
fn installing_while_holding_close_leaves_no_second_answer(cx: &mut TestAppContext) {
    let (mut bench, host) = recording(cx);
    host.cancel.replace(Some("file".into()));
    put(&mut bench, offer("a", "file"));
    host.events.take();
    let at = hold_close(&mut bench);
    assert!(key(&mut bench, YES));
    release(&mut bench, at);
    assert_eq!(host.events.take(), [
        press("a", "package", "accept file"),
        Event::Told(closed("a", "package", Closed::Acted)),
    ]);
    click_after_close(&mut bench, &host, at);
}

#[gpui::test]
fn hiding_and_restoring_an_offer_invalidates_the_press_without_cancelling(cx: &mut TestAppContext) {
    let (mut bench, host) = recording(cx);
    host.cancel.replace(Some("file".into()));
    put(&mut bench, offer("a", "file"));
    let at = hold_close(&mut bench);
    for show in [false, true] {
        bench.ask(|island, window, cx| island.show(show, window, cx));
        bench.wait(1_000);
    }
    release(&mut bench, at);
    assert!(bench.shows("install"));
    assert!(!bench.deeds().iter().any(|deed| {
        matches!(deed, Deed::BannerPressed { .. } | Deed::BannerClosed { .. })
    }));
    host.events.take();
    bench.click(at);
    assert_eq!(host.events.take(), [
        press("a", "package", "file"),
        Event::Told(closed("a", "package", Closed::Acted)),
    ]);
    click_after_close(&mut bench, &host, at);
}

#[gpui::test]
fn a_double_click_on_close_does_not_answer_the_next_offer(cx: &mut TestAppContext) {
    let (mut bench, host) = recording(cx);
    host.cancel.replace(Some("first".into()));
    put(&mut bench, offer("a", "first"));
    put(&mut bench, offer("b", "second"));
    host.events.take();
    let position = hold_close(&mut bench);
    release(&mut bench, position);
    host.cancel.replace(Some("second".into()));
    bench.redraw();
    let button = MouseButton::Left;
    let modifiers = Modifiers::default();
    bench.cx.simulate_event(gpui::MouseDownEvent {
        position, button, modifiers, click_count: 2, first_mouse: false,
    });
    bench.cx.simulate_event(gpui::MouseUpEvent {
        position, button, modifiers, click_count: 2,
    });
    bench.redraw();
    assert_eq!(host.events.take(), [
        press("a", "package", "first"),
        Event::Told(closed("a", "package", Closed::Acted)),
        Event::Told(shown("b", "package")),
    ]);
    assert!(bench.shows("install"));
    bench.wait(600);
    bench.press(CLOSE_OFFER);
    assert_eq!(host.events.take(), [
        press("b", "package", "second"),
        Event::Told(closed("b", "package", Closed::Acted)),
    ]);
}
