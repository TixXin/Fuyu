use std::{cell::RefCell, rc::Rc, time::Instant};

use app_kit::{Theme, button::Button as KitButton, context_menu::{Menu, MenuGroup, MenuItem, MenuSpec}, popover::Popover, stage};
use app_shell_core::{
    arbiter::{attention::Cause, banner::Button, lane::Lane},
    open::session::OpenedBy,
    settings::IslandSettings,
};
use gpui::{AnyElement, App, AppContext as _, Bounds, IntoElement, ParentElement, Pixels, SharedString, Size, TestAppContext, Window, div};

use crate::{
    CardKeyTarget, Deed, HeaderEntry, Host, Island, Notice, PageEntry,
    tests::{Bench, Told, bench, notice},
};

const YES: &str = "Ctrl+Alt+Y";
const NO: &str = "Ctrl+Alt+N";

struct Recorder {
    base: Rc<Told>,
    offered: RefCell<Vec<(Vec<CardKeyTarget>, bool)>>,
}

impl Host for Recorder {
    fn page(&self, page: &PageEntry, size: Size<Pixels>, window: &mut Window, cx: &mut App) -> AnyElement {
        self.base.page(page, size, window, cx)
    }

    fn banner(&self, plugin: &str, id: &str, window: &mut Window, cx: &mut App) -> AnyElement {
        self.base.banner(plugin, id, window, cx)
    }

    fn header(&self, entry: &HeaderEntry, window: &mut Window, cx: &mut App) -> AnyElement {
        self.base.header(entry, window, cx)
    }

    fn headers_seen(&self, keys: &[SharedString], cx: &mut App) {
        self.base.headers_seen(keys, cx);
    }

    fn utc_offset_minutes(&self) -> i32 {
        self.base.utc_offset_minutes()
    }

    fn told(&self, deed: Deed, cx: &mut App) {
        self.base.told(deed, cx);
    }

    fn banner_read(&self, plugin: &str, id: &str, read: bool, cx: &mut App) {
        self.base.banner_read(plugin, id, read, cx);
    }

    fn card_keys(&self, _: &[String], _: &mut App) {
        panic!("a host must not register both targets and keys");
    }

    fn card_targets(&self, targets: &[CardKeyTarget], changed: bool, _: &mut App) {
        self.offered.borrow_mut().push((targets.to_vec(), changed));
    }
}

impl Recorder {
    fn targets(&self) -> Vec<CardKeyTarget> {
        self.offered.borrow().last().unwrap().0.clone()
    }
}

fn recording(cx: &mut TestAppContext) -> (Bench<'_>, Rc<Recorder>) {
    let mut bench = bench(cx);
    let host = Rc::new(Recorder { base: bench.host.clone(), offered: RefCell::default() });
    bench.ask(|island, _, _| island.host = host.clone());
    (bench, host)
}

fn request(plugin: &str, id: &str) -> Notice {
    let mut card = notice(plugin, id);
    card.banner.revision = 1;
    card.banner.lane = Lane::NeedsYou;
    card.banner.cause = Cause::NeedsAnswer;
    card.banner.has_view = true;
    let button = |action: &str, key: &str, after_reading| Button {
        action: action.into(),
        label: action.into(),
        delay_ms: 500,
        shortcut: key.into(),
        after_reading,
        ..Button::default()
    };
    card.banner.buttons = vec![button("allow", YES, true), button("deny", NO, false)];
    card
}

fn show(bench: &mut Bench<'_>, card: Notice) {
    bench.ask(|island, window, cx| island.notify_user(card, window, cx));
    bench.wait(1_000);
    bench.wait(600);
}

fn now(bench: &mut Bench<'_>) -> Instant {
    bench.ask(|_, _, cx| cx.background_executor().now())
}

fn deliver(bench: &mut Bench<'_>, target: &CardKeyTarget, at: Instant) -> bool {
    let handled = bench.ask(|island, window, cx| island.press_card_hit(target, at, window, cx));
    bench.redraw();
    handled
}

fn press(bench: &mut Bench<'_>, target: &CardKeyTarget) -> bool {
    let at = now(bench);
    deliver(bench, target, at)
}

fn answers(bench: &Bench<'_>) -> Vec<(String, String)> {
    bench.deeds().into_iter().filter_map(|deed| match deed {
        Deed::BannerPressed { plugin, action, .. } => Some((plugin, action)),
        _ => None,
    }).collect()
}

#[gpui::test]
fn replacing_the_request_rebinds_equal_keys_before_the_first_frame(cx: &mut TestAppContext) {
    let (mut bench, host) = recording(cx);
    show(&mut bench, request("rust", "long"));
    let old = host.targets();
    let before = now(&mut bench);
    bench.ask(|island, window, cx| {
        island.notify_user(request("node", "long"), window, cx);
        island.withdraw("rust", "long", window, cx);
        for target in &old {
            assert!(!island.press_card_hit(target, before, window, cx));
        }
    });
    let next = host.targets();
    assert!(old != next);
    assert_eq!(next.iter().map(CardKeyTarget::key).collect::<Vec<_>>(), [YES, NO]);
    bench.wait(1_000);
    let top = bench.sides("view node long").unwrap().1;
    assert!(!deliver(&mut bench, &old[0], before));
    assert!(!press(&mut bench, &old[1]));
    assert_eq!(bench.sides("view node long").unwrap().1, top);
    assert!(bench.host.read.borrow().is_empty());
    let first = now(&mut bench);
    assert!(deliver(&mut bench, &next[0], first));
    let moved = bench.sides("view node long").unwrap().1;
    assert!(moved < top);
    bench.wait(10);
    assert!(!deliver(&mut bench, &next[0], first));
    assert_eq!(bench.sides("view node long").unwrap().1, moved);
    for _ in 0..20 {
        if !bench.host.read.borrow().is_empty() {
            break;
        }
        bench.wait(10);
        assert!(press(&mut bench, &next[0]));
    }
    assert_eq!(bench.host.read.take(), [("long".into(), true)]);
    let too_soon = now(&mut bench);
    bench.wait(600);
    assert!(!deliver(&mut bench, &next[0], too_soon));
    for target in &old {
        assert!(!press(&mut bench, target));
    }
    assert!(answers(&bench).is_empty());
    assert!(press(&mut bench, &next[0]));
    assert_eq!(answers(&bench), [("node".into(), "allow".into())]);
    assert!(host.targets().is_empty());
    let changes: Vec<_> = host.offered.borrow().iter().map(|(set, changed)| (set.len(), *changed)).collect();
    assert_eq!(changes, [(2, true), (2, false), (0, true)]);
}

#[gpui::test]
fn measuring_and_waiting_in_the_queue_never_unblock_an_early_key(cx: &mut TestAppContext) {
    let (mut bench, host) = recording(cx);
    let mut card = request("node", "short");
    card.banner.buttons[0].delay_ms = 0;
    let unmeasured = bench.ask(|island, window, cx| {
        island.notify_user(card, window, cx);
        cx.background_executor().now()
    });
    let targets = host.targets();
    bench.wait(100);
    let early = now(&mut bench);
    bench.wait(1_000);
    assert!(!deliver(&mut bench, &targets[0], unmeasured));
    assert!(!deliver(&mut bench, &targets[1], early));
    assert!(answers(&bench).is_empty());
    assert!(press(&mut bench, &targets[1]));
    assert_eq!(answers(&bench), [("node".into(), "deny".into())]);
}

#[gpui::test]
fn a_redraw_keeps_the_binding_but_an_edit_or_return_does_not(cx: &mut TestAppContext) {
    let (mut bench, host) = recording(cx);
    let mut card = request("rust", "short");
    show(&mut bench, card.clone());
    let first = host.targets();
    bench.ask(|island, window, cx| {
        island.unfold(OpenedBy::Click, window, cx);
        let mut settings = IslandSettings::default();
        settings.panel.width = 480.0;
        island.set_settings(settings, cx);
        island.notify_user(card.clone(), window, cx);
    });
    bench.wait(1_000);
    assert_eq!(host.offered.borrow().len(), 1);
    assert!(host.targets() == first);
    card.banner.body = "another request".into();
    show(&mut bench, card.clone());
    let edited = host.targets();
    assert!(edited != first);
    card.banner.revision += 1;
    show(&mut bench, card.clone());
    let revised = host.targets();
    assert!(revised != edited);
    bench.ask(|island, window, cx| island.withdraw("rust", "short", window, cx));
    assert!(host.targets().is_empty());
    show(&mut bench, card);
    let reissued = host.targets();
    bench.ask(|island, window, cx| island.close_up(window, cx));
    assert!(host.targets().is_empty());
    assert!(!press(&mut bench, &reissued[0]));
    bench.ask(|island, window, cx| island.show(true, window, cx));
    bench.wait(1_000);
    let back = host.targets();
    for old in [first, edited, revised, reissued] {
        assert!(old != back);
        assert!(!press(&mut bench, &old[1]));
    }
    assert!(answers(&bench).is_empty());
    assert!(press(&mut bench, &back[1]));
    assert_eq!(answers(&bench), [("rust".into(), "deny".into())]);
}

#[gpui::test]
fn a_restored_button_does_not_trust_the_previous_registration(cx: &mut TestAppContext) {
    let (mut bench, host) = recording(cx);
    let mut card = request("node", "short");
    show(&mut bench, card.clone());
    let old = host.targets();
    card.banner.buttons[0].disabled = true;
    card.banner.buttons[1].busy = true;
    show(&mut bench, card.clone());
    assert!(host.targets().is_empty());
    for target in &old {
        assert!(!press(&mut bench, target));
    }
    card.banner.buttons[1].busy = false;
    show(&mut bench, card);
    let next = host.targets();
    assert_eq!(next.len(), 1);
    assert_eq!(next[0].key(), NO);
    assert!(!press(&mut bench, &old[1]));
    assert!(press(&mut bench, &next[0]));
    assert_eq!(answers(&bench), [("node".into(), "deny".into())]);
}

#[gpui::test]
fn an_unchanged_key_follows_the_new_button_position_only_for_a_new_hit(cx: &mut TestAppContext) {
    let (mut bench, host) = recording(cx);
    let mut card = request("node", "short");
    card.banner.revision = 0;
    card.banner.buttons[0].shortcut = NO.into();
    card.banner.buttons[1].disabled = true;
    show(&mut bench, card.clone());
    let first = host.targets();
    card.banner.buttons[0].disabled = true;
    card.banner.buttons[1].disabled = false;
    show(&mut bench, card);
    let second = host.targets();
    assert_eq!(host.offered.borrow().len(), 2);
    assert!(!host.offered.borrow()[1].1);
    assert!(!press(&mut bench, &first[0]));
    assert!(press(&mut bench, &second[0]));
    assert_eq!(answers(&bench), [("node".into(), "deny".into())]);
}

#[gpui::test]
fn confirmation_needs_a_new_press_inside_the_current_round(cx: &mut TestAppContext) {
    let (mut bench, host) = recording(cx);
    let mut card = request("rust", "short");
    card.banner.buttons[0].confirm = "sure?".into();
    show(&mut bench, card);
    let target = &host.targets()[0];
    let first = now(&mut bench);
    bench.wait(100);
    let already_queued = now(&mut bench);
    bench.wait(300);
    assert!(deliver(&mut bench, target, first));
    bench.wait(100);
    let too_fast = now(&mut bench);
    bench.wait(300);
    assert!(!deliver(&mut bench, target, first));
    assert!(!deliver(&mut bench, target, already_queued));
    assert!(!deliver(&mut bench, target, too_fast));
    assert!(bench.shows("sure?"));
    let second = now(&mut bench);
    let patience = bench.ask(|_, _, cx| Theme::of(cx).motion.confirm.as_millis() as u64);
    bench.wait(patience);
    assert!(!deliver(&mut bench, target, second));
    assert!(!bench.shows("sure?"));
    bench.wait(10);
    assert!(press(&mut bench, target));
    bench.wait(300);
    assert!(!deliver(&mut bench, target, second));
    assert!(answers(&bench).is_empty());
    assert!(press(&mut bench, target));
    assert_eq!(answers(&bench), [("rust".into(), "allow".into())]);
}

#[gpui::test]
fn cancelling_a_prompt_drops_the_second_press_already_in_the_queue(cx: &mut TestAppContext) {
    let (mut bench, host) = recording(cx);
    let mut card = request("rust", "short");
    card.banner.buttons[0].confirm = "sure?".into();
    show(&mut bench, card);
    let target = &host.targets()[0];
    bench.press("allow");
    assert!(bench.shows("sure?"));
    bench.wait(300);
    let pending = now(&mut bench);
    bench.keys("escape");
    bench.wait(300);
    assert!(!deliver(&mut bench, target, pending));
    assert!(!bench.shows("sure?"));
    assert!(press(&mut bench, target));
    assert!(bench.shows("sure?"));
    bench.wait(300);
    bench.press("sure?");
    assert_eq!(answers(&bench), [("rust".into(), "allow".into())]);
}

#[gpui::test]
fn a_new_island_and_a_picture_cannot_use_an_old_target(cx: &mut TestAppContext) {
    fn can_send<T: Clone + Send + Sync + 'static>() {}
    can_send::<CardKeyTarget>();
    let old = {
        let (mut bench, host) = recording(cx);
        show(&mut bench, request("node", "short"));
        host.targets()
    };
    let (mut bench, host) = recording(cx);
    show(&mut bench, request("node", "short"));
    let current = host.targets();
    assert!(!press(&mut bench, &old[0]));
    let real = bench.island.clone();
    bench.cx.update(|window, cx| {
        let picture = Island::picture_of(&real, cx);
        picture.update(cx, |island, cx| {
            island.host = host.clone();
            island.notify_user(request("node", "short"), window, cx);
            let at = cx.background_executor().now();
            assert!(!island.press_card_hit(&current[0], at, window, cx));
        });
    });
    assert_eq!(host.offered.borrow().len(), 1);
    assert!(answers(&bench).is_empty());
    assert!(press(&mut bench, &current[0]));
    assert_eq!(answers(&bench), [("node".into(), "allow".into())]);
}

#[gpui::test]
fn header_more_actions_blocks_early_current_and_late_approval_keys_then_accepts_one_fresh_press(
    cx: &mut TestAppContext,
) {
    let (mut bench, host) = recording(cx);
    let entries = ["one", "two", "three", "four", "five"].map(|key| HeaderEntry {
        key: key.into(),
        plugin: key.into(),
        pages: Vec::new(),
    });
    bench.ask(|island, window, cx| {
        island.unfold(OpenedBy::Click, window, cx);
        island.set_headers(entries.to_vec(), cx);
    });
    show(&mut bench, request("rust", "short"));
    let targets = host.targets();
    assert!(bench.shows("更多操作") && !bench.shows("header five"));

    let before_open = now(&mut bench);
    bench.wait(20);
    bench.press("更多操作");
    assert!(bench.shows("header five"));

    assert!(!deliver(&mut bench, &targets[1], before_open));
    assert!(!press(&mut bench, &targets[0]));
    assert!(!press(&mut bench, &targets[1]));

    let step = bench.ask(|_, _, cx| Theme::of(cx).motion.press_gap);
    let before_close = now(&mut bench);
    bench.wait(20);
    bench.keys("escape");
    assert!(!bench.shows("header five"));

    bench.cx.executor().advance_clock(step);
    bench.cx.run_until_parked();
    assert!(!deliver(&mut bench, &targets[1], before_close));
    assert!(answers(&bench).is_empty());

    bench.cx.executor().advance_clock(step);
    bench.cx.run_until_parked();
    let fresh = now(&mut bench);
    assert!(bench.ask(|island, window, cx| island.press_card_hit(&targets[1], fresh, window, cx)));
    assert_eq!(answers(&bench), [("rust".into(), "deny".into())]);
}

#[gpui::test]
fn popups_in_another_window_do_not_block_the_island_and_switching_windows_closes_more_actions(
    cx: &mut TestAppContext,
) {
    struct OtherWindow {
        menu: gpui::Entity<Menu>,
    }
    impl gpui::Render for OtherWindow {
        fn render(&mut self, _: &mut Window, cx: &mut gpui::Context<Self>) -> impl IntoElement {
            let popup = Popover::button("other-more", KitButton::new("open", "别窗更多"), |_, _| {
                div().into_any_element()
            })
            .open(true);
            stage(Theme::of(cx), div().child(self.menu.clone()).child(popup))
        }
    }

    cx.update(|cx| app_kit::install(Theme::new(&app_kit::Spec::default()), cx));
    let other = cx.add_window(|window, cx| {
        let menu = cx.new(Menu::new);
        let spec = MenuSpec::new("设置菜单", vec![MenuGroup::new(vec![MenuItem::new("a", "项")])]);
        menu.update(cx, |menu, cx| menu.open(spec, Bounds::default(), window, cx));
        OtherWindow { menu }
    });
    let (mut bench, host) = recording(cx);
    let step = bench.ask(|_, _, cx| Theme::of(cx).motion.press_gap);
    let entries = ["one", "two", "three", "four", "five"].map(|key| HeaderEntry {
        key: key.into(),
        plugin: key.into(),
        pages: Vec::new(),
    });
    bench.ask(|island, window, cx| {
        island.unfold(OpenedBy::Click, window, cx);
        island.set_headers(entries.to_vec(), cx);
    });
    show(&mut bench, request("rust", "short"));
    let first = host.targets();

    bench.cx.update(|_, cx| other.update(cx, |_, window, _| window.refresh()).unwrap());
    bench.cx.run_until_parked();
    assert!(press(&mut bench, &first[1]));
    assert_eq!(answers(&bench), [("rust".into(), "deny".into())]);
    bench.cx.update(|_, cx| other.update(cx, |_, window, _| window.remove_window()).unwrap());

    show(&mut bench, request("node", "short"));
    let next = host.targets();
    bench.cx.update(|window, _| window.activate_window());
    bench.cx.run_until_parked();
    bench.press("更多操作");
    assert!(bench.shows("header five"));
    assert!(!press(&mut bench, &next[1]));

    let before_switch = now(&mut bench);
    bench.cx.executor().advance_clock(step);
    bench.cx.deactivate_window();
    assert!(!bench.shows("header five"));

    bench.cx.executor().advance_clock(step);
    bench.cx.run_until_parked();
    assert!(!deliver(&mut bench, &next[1], before_switch));
    assert!(answers(&bench).is_empty());

    let fresh = now(&mut bench);
    assert!(bench.ask(|island, window, cx| island.press_card_hit(&next[1], fresh, window, cx)));
    assert_eq!(answers(&bench), [("node".into(), "deny".into())]);
}

#[gpui::test]
fn header_more_actions_closing_on_deactivation_before_first_draw_and_idle_close_accepts_first_press(
    cx: &mut TestAppContext,
) {
    let (mut bench, host) = recording(cx);
    let step = bench.ask(|_, _, cx| Theme::of(cx).motion.press_gap);
    let entries = ["one", "two", "three", "four", "five"].map(|key| HeaderEntry {
        key: key.into(),
        plugin: key.into(),
        pages: Vec::new(),
    });
    bench.ask(|island, window, cx| {
        island.unfold(OpenedBy::Click, window, cx);
        island.set_headers(entries.to_vec(), cx);
    });
    show(&mut bench, request("rust", "short"));
    let first = host.targets();

    bench.cx.update(|window, _| window.activate_window());
    bench.cx.run_until_parked();
    let (left, top, right, bottom) = bench.sides("更多操作").unwrap();
    let button = gpui::point(gpui::px(((left + right) / 2.0) as f32), gpui::px(((top + bottom) / 2.0) as f32));
    bench.cx.simulate_click(button, gpui::Modifiers::default());
    bench.cx.run_until_parked();
    let before_switch = now(&mut bench);
    bench.cx.executor().advance_clock(step);
    bench.cx.deactivate_window();
    assert!(!bench.shows("header five"));
    assert!(!deliver(&mut bench, &first[1], before_switch));
    assert!(answers(&bench).is_empty());

    bench.cx.executor().advance_clock(step);
    bench.cx.run_until_parked();
    let after_switch = now(&mut bench);
    assert!(bench.ask(|island, window, cx| island.press_card_hit(&first[1], after_switch, window, cx)));
    assert_eq!(answers(&bench), [("rust".into(), "deny".into())]);

    show(&mut bench, request("node", "short"));
    let next = host.targets();
    bench.press("更多操作");
    assert!(bench.shows("header five"));
    bench.keys("escape");
    bench.cx.executor().advance_clock(step);
    bench.cx.run_until_parked();
    let fresh = now(&mut bench);
    assert!(bench.ask(|island, window, cx| island.press_card_hit(&next[1], fresh, window, cx)));
    assert_eq!(answers(&bench), [("node".into(), "deny".into())]);
}
