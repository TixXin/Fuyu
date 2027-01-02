use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};

use app_kit::{Spec, Theme, install};
use app_shell_core::popup::{Anchor, Front};
use app_shell_native::Moment;
use gpui::{
    AnyElement, AnyWindowHandle, App, AppContext, Entity, FocusHandle, InteractiveElement,
    IntoElement, KeyDownEvent, Keystroke, Styled, TestAppContext, VisualTestContext, Window, div,
    size,
};

use crate::{Popup, PopupDeed, PopupHost, PopupSpec, Stays, popup::Looked};

const KEEP: Duration = Duration::from_secs(180);

const NOTEPAD: isize = 7;

struct Heard {
    list: FocusHandle,
    deeds: RefCell<Vec<PopupDeed>>,
    menu: RefCell<bool>,
    takes_escape: Cell<bool>,
    escapes: Cell<usize>,
}

impl PopupHost for Rc<Heard> {
    fn content(&self, _: &mut Window, _: &mut App) -> AnyElement {
        let heard = Rc::clone(self);
        div()
            .size_full()
            .track_focus(&self.list)
            .on_key_down(move |event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" && heard.menu.replace(false) {
                    cx.stop_propagation();
                }
            })
            .into_any_element()
    }

    fn told(&self, deed: PopupDeed, window: &mut Window, cx: &mut App) {
        if deed == PopupDeed::Seen(true) {
            window.focus(&self.list, cx);
        }
        self.deeds.borrow_mut().push(deed);
    }

    fn escape(&self, _: &mut App) -> bool {
        self.escapes.set(self.escapes.get() + 1);
        self.takes_escape.get()
    }
}

struct Bench<'a> {
    popup: Entity<Popup>,
    heard: Rc<Heard>,
    seen: Rc<Cell<Looked>>,
    cx: &'a mut TestAppContext,
}

fn bench(pinned: Option<(i32, i32)>, cx: &mut TestAppContext) -> Bench<'_> {
    staying(Stays::WhileUsed, pinned, cx)
}

fn staying(stays: Stays, pinned: Option<(i32, i32)>, cx: &mut TestAppContext) -> Bench<'_> {
    let heard = Rc::new(Heard {
        list: cx.update(|cx| cx.focus_handle()),
        deeds: RefCell::default(),
        menu: RefCell::default(),
        takes_escape: Cell::default(),
        escapes: Cell::default(),
    });
    let host = Rc::new(Rc::clone(&heard));
    let seen = Rc::new(Cell::new(Looked {
        window: Some(NOTEPAD),
        ..Looked::default()
    }));
    let popup = cx.update(|cx| {
        install(Theme::new(&Spec::default()), cx);
        let spec = PopupSpec {
            name: "clipboard".into(),
            size: size(380.0, 559.0),
            anchor: Anchor::Pointer,
            pinned,
            keep: Some(KEEP),
            stays,
        };
        let eyes = Rc::clone(&seen);
        cx.new(|cx| Popup::seeing(Rc::new(move || eyes.get()), spec, host, cx))
    });
    Bench {
        popup,
        heard,
        seen,
        cx,
    }
}

impl Bench<'_> {
    fn ask(&mut self, work: impl FnOnce(&mut Popup, &mut gpui::Context<Popup>)) {
        self.cx.update(|cx| self.popup.update(cx, work));
        self.cx.run_until_parked();
    }

    fn open(&mut self) -> bool {
        self.cx.read(|cx| self.popup.read(cx).is_open())
    }

    fn deeds(&self) -> Vec<PopupDeed> {
        self.heard.deeds.take()
    }

    fn window(&mut self) -> Option<AnyWindowHandle> {
        self.cx.windows().first().copied()
    }

    fn hold(&mut self, keys: &'static str) {
        let window = self.window().expect("no window");
        let held = KeyDownEvent {
            keystroke: Keystroke::parse(keys).expect("keys"),
            is_held: true,
            prefer_character_input: false,
        };
        VisualTestContext::from_window(window, self.cx).simulate_event(held);
    }

    fn key(&mut self, key: &str) {
        let window = self.window().expect("no window");
        let mut there = VisualTestContext::from_window(window, self.cx);
        there.update(|window, _| window.refresh());
        there.run_until_parked();
        there.simulate_keystrokes(key);
    }
}

#[gpui::test]
fn the_shortcut_opens_it_and_the_same_shortcut_closes_it(cx: &mut TestAppContext) {
    let mut bench = bench(None, cx);
    bench.ask(Popup::press);
    assert!(bench.open());
    assert_eq!(bench.deeds(), [PopupDeed::Seen(true)]);
    bench.ask(Popup::press);
    assert!(!bench.open());
    assert_eq!(bench.deeds(), [PopupDeed::Seen(false)]);
}

#[gpui::test]
fn a_second_press_before_the_window_is_there_keeps_it_shut(cx: &mut TestAppContext) {
    let mut bench = bench(None, cx);
    bench.ask(|popup, cx| {
        popup.press(cx);
        popup.press(cx);
    });
    assert!(!bench.open());
    assert_eq!(bench.deeds(), []);
}

#[gpui::test]
fn escape_closes_it_once_nothing_inside_wants_the_key(cx: &mut TestAppContext) {
    let mut bench = bench(None, cx);
    bench.ask(Popup::press);
    bench.heard.menu.replace(true);
    bench.key("escape");
    assert!(bench.open());
    bench.key("escape");
    assert!(!bench.open());
}

#[gpui::test]
fn what_is_inside_is_asked_before_escape_closes_it(cx: &mut TestAppContext) {
    let mut bench = bench(None, cx);
    bench.ask(Popup::press);
    bench.heard.takes_escape.set(true);
    bench.key("escape");
    bench.hold("escape");
    assert!(bench.open());
    assert_eq!(bench.heard.escapes.get(), 1);
    bench.heard.takes_escape.set(false);
    bench.key("escape");
    assert!(!bench.open());
    assert_eq!(bench.heard.escapes.get(), 2);
}

#[gpui::test]
fn on_a_mac_the_keys_that_close_a_window_close_it_when_pressed_not_when_held(
    cx: &mut TestAppContext,
) {
    let mut bench = bench(None, cx);
    bench.ask(Popup::press);
    bench.hold("cmd-w");
    assert!(bench.open());
    bench.key("cmd-w");
    assert_eq!(bench.open(), cfg!(not(target_os = "macos")));
}

#[gpui::test]
fn going_elsewhere_closes_it_but_not_when_pinned_or_held_open(cx: &mut TestAppContext) {
    let mut bench = bench(None, cx);
    bench.ask(Popup::press);
    bench.ask(|popup, cx| popup.hold_open(true, cx));
    bench.ask(|popup, cx| popup.hear(Moment::Deactivated, cx));
    assert!(bench.open());
    bench.ask(|popup, cx| popup.pin(true, cx));
    bench.ask(|popup, cx| popup.hold_open(false, cx));
    bench.ask(|popup, cx| popup.hear(Moment::Deactivated, cx));
    assert!(bench.open());
    bench.ask(|popup, cx| popup.pin(false, cx));
    bench.ask(Popup::open);
    assert!(bench.open());
    bench.ask(|popup, cx| popup.hear(Moment::Deactivated, cx));
    assert!(!bench.open());
}

#[gpui::test]
fn it_opens_where_it_was_pinned_and_says_so_when_unpinned(cx: &mut TestAppContext) {
    let mut bench = bench(Some((40, 60)), cx);
    bench.ask(Popup::press);
    assert!(
        bench
            .popup
            .read_with(bench.cx, |popup, _| popup.is_pinned())
    );
    bench.deeds();
    bench.ask(|popup, cx| popup.pin(false, cx));
    assert_eq!(
        bench.deeds(),
        [PopupDeed::Pinned(None), PopupDeed::Seen(false)]
    );
}

#[gpui::test]
fn the_hidden_window_goes_after_a_while_unless_it_is_opened_again(cx: &mut TestAppContext) {
    let mut bench = bench(None, cx);
    bench.ask(Popup::press);
    bench.ask(Popup::press);
    bench.cx.executor().advance_clock(KEEP / 2);
    bench.cx.run_until_parked();
    bench.ask(Popup::press);
    bench.cx.executor().advance_clock(KEEP);
    bench.cx.run_until_parked();
    assert!(bench.window().is_some());
    bench.ask(Popup::press);
    bench.cx.executor().advance_clock(KEEP);
    bench.cx.run_until_parked();
    assert!(bench.window().is_none());
    bench.ask(Popup::press);
    assert!(bench.open() && bench.window().is_some());
}

#[gpui::test]
fn leaving_to_paste_hides_it_unless_it_is_pinned(cx: &mut TestAppContext) {
    let mut bench = bench(None, cx);
    bench.ask(Popup::press);
    bench.ask(|popup, cx| popup.leave(cx).detach());
    assert!(!bench.open());
    let mut pinned = self::bench(Some((40, 60)), cx);
    pinned.ask(Popup::press);
    pinned.ask(|popup, cx| popup.leave(cx).detach());
    assert!(pinned.open());
}

#[cfg(windows)]
#[gpui::test]
fn pressing_the_pin_keeps_it_open_when_leaving_to_paste(cx: &mut TestAppContext) {
    let mut bench = bench(None, cx);
    bench.ask(Popup::press);
    bench.ask(|popup, cx| popup.pin(true, cx));
    bench.ask(|popup, cx| popup.leave(cx).detach());
    assert!(bench.open());
}

#[gpui::test]
fn beside_the_start_menu_it_stays_until_the_menu_is_gone(cx: &mut TestAppContext) {
    let mut bench = bench(None, cx);
    let look_again = |bench: &mut Bench<'_>| {
        bench.cx.executor().advance_clock(Duration::from_secs(1));
        bench.cx.run_until_parked();
    };
    bench.seen.set(Looked {
        front: Front::Flyout,
        window: Some(3),
        flyout: None,
    });
    bench.ask(Popup::press);
    look_again(&mut bench);
    assert!(bench.open());
    bench.seen.set(Looked {
        window: Some(NOTEPAD),
        ..Looked::default()
    });
    look_again(&mut bench);
    assert!(!bench.open());
}

#[gpui::test]
fn a_small_window_stays_until_it_is_closed(cx: &mut TestAppContext) {
    let mut bench = staying(Stays::UntilClosed, None, cx);
    bench.ask(Popup::open);
    bench.ask(|popup, cx| popup.hear(Moment::Deactivated, cx));
    bench.ask(|popup, cx| popup.leave(cx).detach());
    assert!(bench.open());
    bench.ask(Popup::press);
    assert!(bench.open(), "the shortcut brings it to the front first");
    bench.key("escape");
    assert!(!bench.open());
}

#[gpui::test]
fn a_small_window_forgets_where_it_was_put_once_it_is_gone(cx: &mut TestAppContext) {
    for (stays, kept) in [
        (Stays::UntilClosed, false),
        (Stays::UntilClosedWhereItWasPut, true),
    ] {
        let mut bench = staying(stays, Some((40, 60)), cx);
        bench.ask(Popup::open);
        bench.ask(Popup::close);
        assert!(
            bench
                .popup
                .read_with(bench.cx, |popup, _| popup.is_pinned())
        );
        bench.cx.executor().advance_clock(KEEP);
        bench.cx.run_until_parked();
        assert_eq!(
            bench
                .popup
                .read_with(bench.cx, |popup, _| popup.is_pinned()),
            kept
        );
    }
}

#[gpui::test]
fn move_resize_detaches_side_preview_and_updates_pinned_origin_immediately(cx: &mut TestAppContext) {
    let mut side = staying(Stays::UntilClosed, None, cx);
    side.ask(|popup, cx| {
        popup.beside(app_shell_core::place::Rect::new(100, 100, 300, 400), cx);
        assert!(popup.is_beside());
        popup.open(cx);
    });
    side.ask(|popup, cx| {
        popup.move_resize(app_shell_core::place::Rect::new(500, 400, 420, 520), cx);
        assert!(!popup.is_beside());
        assert_eq!(popup.size(), size(420.0, 520.0));
    });

    let mut pinned = staying(Stays::UntilClosedWhereItWasPut, Some((40, 60)), cx);
    pinned.ask(Popup::open);
    pinned.deeds();
    pinned.cx.update(|cx| {
        pinned.popup.update(cx, |popup, cx| {
            popup.move_resize(app_shell_core::place::Rect::new(220, 180, 400, 320), cx);
            assert!(popup.pinned_at().is_some_and(|at| at != (40, 60)));
            popup.close(cx);
        });
    });
    pinned.cx.run_until_parked();
    let deeds = pinned.deeds();
    assert!(deeds.iter().any(|deed| matches!(deed, PopupDeed::Pinned(Some(at)) if *at != (40, 60))));
    let first_move = pinned.cx.read(|cx| pinned.popup.read(cx).pinned_at()).unwrap();

    pinned.ask(Popup::open);
    pinned.deeds();
    pinned.cx.update(|cx| {
        pinned.popup.update(cx, |popup, cx| {
            popup.close(cx);
            popup.move_resize(app_shell_core::place::Rect::new(310, 260, 400, 320), cx);
        });
    });
    pinned.cx.run_until_parked();
    let deeds = pinned.deeds();
    assert!(deeds.iter().any(|deed| {
        matches!(deed, PopupDeed::Pinned(Some(at)) if *at != (40, 60) && *at != first_move)
    }));
}

#[gpui::test]
fn pressing_again_while_making_beside_a_flyout_still_closes_when_the_flyout_leaves(
    cx: &mut TestAppContext,
) {
    let mut bench = bench(None, cx);
    bench.seen.set(Looked {
        front: Front::Flyout,
        window: Some(3),
        flyout: None,
    });
    bench.ask(|popup, cx| {
        popup.press(cx);
        popup.press(cx);
    });
    assert!(bench.open());
    bench.seen.set(Looked {
        window: Some(NOTEPAD),
        ..Looked::default()
    });
    bench.cx.executor().advance_clock(Duration::from_secs(1));
    bench.cx.run_until_parked();
    assert!(!bench.open());
}

#[gpui::test]
fn show_managed_respects_cancellation_without_owner_and_uses_resizable_edge_owner(
    cx: &mut TestAppContext,
) {
    use app_shell_core::{
        place::Edge,
        popup::{EdgeBar, EdgeOwner, WindowStyle},
    };

    let owner = Rc::new(Cell::new(EdgeOwner::Active));
    let check = Rc::clone(&owner);
    let heard = Rc::new(Heard {
        list: cx.update(|cx| cx.focus_handle()),
        deeds: RefCell::default(),
        menu: RefCell::default(),
        takes_escape: Cell::default(),
        escapes: Cell::default(),
    });
    let popup = cx.update(|cx| {
        install(Theme::new(&Spec::default()), cx);
        let spec = PopupSpec {
            name: "bar".into(),
            size: size(40.0, 200.0),
            anchor: Anchor::Center,
            pinned: None,
            keep: None,
            stays: Stays::UntilClosed,
        };
        let bar = EdgeBar { side: Edge::Right, thickness: 40, length: Some(200) };
        cx.new(|cx| {
            Popup::seeing(Rc::new(Looked::default), spec, Rc::new(heard), cx)
                .managed(WindowStyle::default(), false)
                .on_edge(bar, false)
                .resizable_edge(move |_| check.get())
        })
    });
    cx.update(|cx| {
        let edge_owner = popup.read(cx).edge_owner().expect("resizable edge owner");
        assert!(!Popup::show_skipped(false, Some(&*edge_owner)));
        assert!(Popup::show_skipped(true, None));
        owner.set(EdgeOwner::Replaced);
        assert!(Popup::show_skipped(false, Some(&*edge_owner)));
    });
}

#[test]
fn normal_plugin_windows_adopt_normal_kind_while_popups_keep_popup_kind() {
    assert_eq!(crate::popup::panel_kind(true), app_shell_native::Kind::Normal);
    assert_eq!(crate::popup::panel_kind(false), app_shell_native::Kind::Popup);
}
