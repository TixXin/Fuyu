use std::{
    cell::{Cell, RefCell},
    ffi::c_void,
    ptr::NonNull,
    rc::Rc,
};

use app_shell_native::{Kind, Panel, Reason, in_dock};
use objc2::{
    ClassType, MainThreadOnly, Message, define_class, msg_send,
    rc::Retained,
    runtime::{AnyObject, NSObject, NSObjectProtocol},
};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSBackingStoreType, NSPanel, NSResponder, NSWindow, NSWindowDidBecomeKeyNotification,
    NSWindowDidResignKeyNotification, NSWindowStyleMask,
};
use objc2_foundation::{NSDictionary, NSNotificationCenter, NSNotificationName, NSPoint, NSRect, NSSize, NSString};
use raw_window_handle::{AppKitWindowHandle, HandleError, HasWindowHandle, RawWindowHandle, WindowHandle};

use super::{main_thread, settle};

unsafe extern "C" {
    static _dispatch_main_q: u8;
    fn dispatch_async_f(queue: *const c_void, context: *mut c_void, work: extern "C" fn(*mut c_void));
}

type Work = Box<dyn FnOnce()>;

extern "C" fn run(work: *mut c_void) {
    let work = unsafe { Box::from_raw(work.cast::<Work>()) };
    work();
}

fn later_like_gpui(work: impl FnOnce() + 'static) {
    let work: Box<Work> = Box::new(Box::new(work));
    unsafe { dispatch_async_f((&raw const _dispatch_main_q).cast(), Box::into_raw(work).cast(), run) };
}

struct Desk {
    active: Cell<bool>,
    hidden: Cell<bool>,
    in_dock: Cell<bool>,
    other_desktop: Cell<bool>,
    asked: Cell<usize>,
    key: RefCell<Option<Retained<NSWindow>>>,
    shown: RefCell<Vec<Retained<NSWindow>>>,
    miniaturized: RefCell<Vec<Retained<NSWindow>>>,
}

thread_local! {
    static DESK: Desk = const {
        Desk {
            active: Cell::new(false),
            hidden: Cell::new(false),
            in_dock: Cell::new(false),
            other_desktop: Cell::new(false),
            asked: Cell::new(0),
            key: RefCell::new(None),
            shown: RefCell::new(Vec::new()),
            miniaturized: RefCell::new(Vec::new()),
        }
    };
}

fn same(one: &NSWindow, other: &NSWindow) -> bool {
    std::ptr::eq(one, other)
}

fn key() -> Option<Retained<NSWindow>> {
    DESK.with(|desk| desk.key.borrow().clone())
}

fn types_in(window: &NSWindow) -> bool {
    key().is_some_and(|key| same(&key, window))
}

fn active() -> bool {
    DESK.with(|desk| desk.active.get())
}

fn post(name: &NSNotificationName, window: &NSWindow) {
    unsafe { NSNotificationCenter::defaultCenter().postNotificationName_object(name, Some(window)) };
}

fn pass_the_keyboard(to: Option<&NSWindow>) {
    if to.is_some_and(types_in) {
        return;
    }
    if let Some(before) = DESK.with(|desk| desk.key.take()) {
        post(unsafe { NSWindowDidResignKeyNotification }, &before);
    }
    if let Some(to) = to {
        DESK.with(|desk| desk.key.replace(Some(to.retain())));
        post(unsafe { NSWindowDidBecomeKeyNotification }, to);
    }
}

fn is_shown(window: &NSWindow) -> bool {
    DESK.with(|desk| desk.shown.borrow().iter().any(|shown| same(shown, window)))
}

fn is_miniaturized(window: &NSWindow) -> bool {
    DESK.with(|desk| desk.miniaturized.borrow().iter().any(|one| same(one, window)))
}

fn show(window: &NSWindow) {
    DESK.with(|desk| {
        let mut shown = desk.shown.borrow_mut();
        shown.retain(|shown| !same(shown, window));
        shown.push(window.retain());
    });
}

fn hide(window: &NSWindow) {
    let next = DESK.with(|desk| {
        desk.miniaturized.borrow_mut().retain(|one| !same(one, window));
        let mut shown = desk.shown.borrow_mut();
        shown.retain(|shown| !same(shown, window));
        shown.last().cloned()
    });
    if types_in(window) {
        pass_the_keyboard(next.as_deref());
    }
}

fn is_ordinary(window: &NSWindow) -> bool {
    window.downcast_ref::<NSPanel>().is_none()
}

fn ask_for_the_keyboard(window: &NSWindow) {
    DESK.with(|desk| desk.asked.set(desk.asked.get() + 1));
    if active() || !is_ordinary(window) {
        pass_the_keyboard(Some(window));
    }
}

fn click(window: &NSWindow) {
    if is_ordinary(window) {
        DESK.with(|desk| desk.active.set(true));
    }
    show(window);
    pass_the_keyboard(Some(window));
}

define_class!(
    #[unsafe(super(NSApplication, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "FuyuBenchApplication"]
    struct BenchApplication;

    unsafe impl NSObjectProtocol for BenchApplication {}

    impl BenchApplication {
        #[unsafe(method_id(keyWindow))]
        fn key_window(&self) -> Option<Retained<NSWindow>> {
            key()
        }

        #[unsafe(method(isActive))]
        fn is_active(&self) -> bool {
            active()
        }

        #[unsafe(method(isHidden))]
        fn is_hidden(&self) -> bool {
            DESK.with(|desk| desk.hidden.get())
        }

        #[unsafe(method(unhide:))]
        fn unhide_app(&self, _: Option<&AnyObject>) {
            DESK.with(|desk| desk.hidden.set(false));
        }

        #[unsafe(method(deactivate))]
        fn step_back(&self) {
            DESK.with(|desk| desk.active.set(false));
            pass_the_keyboard(None);
        }

        #[unsafe(method(activateIgnoringOtherApps:))]
        fn come_forward(&self, _: bool) {
            DESK.with(|desk| desk.active.set(true));
        }

        #[unsafe(method(orderFrontStandardAboutPanelWithOptions:))]
        fn say_who_it_is(&self, told: &NSDictionary<NSString, AnyObject>) {
            super::menu::heard_about(told);
        }

        #[unsafe(method(activationPolicy))]
        fn policy(&self) -> NSApplicationActivationPolicy {
            if DESK.with(|desk| desk.in_dock.get()) { NSApplicationActivationPolicy::Regular } else { NSApplicationActivationPolicy::Accessory }
        }

        #[unsafe(method(setActivationPolicy:))]
        fn set_policy(&self, policy: NSApplicationActivationPolicy) -> bool {
            DESK.with(|desk| desk.in_dock.set(policy == NSApplicationActivationPolicy::Regular));
            policy != NSApplicationActivationPolicy::Prohibited || unsafe { msg_send![super(self), setActivationPolicy: policy] }
        }
    }
);

macro_rules! bench_window {
    ($name:ident, $registered:literal, $($above:ident),+) => {
        define_class!(
            #[unsafe(super($($above),+))]
            #[thread_kind = MainThreadOnly]
            #[name = $registered]
            struct $name;

            unsafe impl NSObjectProtocol for $name {}

            impl $name {
                #[unsafe(method(isVisible))]
                fn is_visible(&self) -> bool {
                    is_shown(self) && !is_miniaturized(self) && !DESK.with(|desk| desk.hidden.get())
                }

                #[unsafe(method(isMiniaturized))]
                fn is_window_miniaturized(&self) -> bool {
                    is_miniaturized(self)
                }

                #[unsafe(method(deminiaturize:))]
                fn unminimize(&self, _: Option<&AnyObject>) {
                    DESK.with(|desk| desk.miniaturized.borrow_mut().retain(|one| !same(one, self)));
                    show(self);
                }

                #[unsafe(method(isKeyWindow))]
                fn is_key(&self) -> bool {
                    types_in(self)
                }

                #[unsafe(method(isOnActiveSpace))]
                fn is_here(&self) -> bool {
                    !is_ordinary(self) || !DESK.with(|desk| desk.other_desktop.get())
                }

                #[unsafe(method(canBecomeKeyWindow))]
                fn can_become_key(&self) -> bool {
                    true
                }

                #[unsafe(method(canBecomeMainWindow))]
                fn can_become_main(&self) -> bool {
                    true
                }

                #[unsafe(method(display))]
                fn draw(&self) {}

                #[unsafe(method(displayIfNeeded))]
                fn draw_if_needed(&self) {}

                #[unsafe(method(makeKeyWindow))]
                fn make_key(&self) {
                    ask_for_the_keyboard(self);
                }

                #[unsafe(method(makeKeyAndOrderFront:))]
                fn make_key_in_front(&self, _: Option<&AnyObject>) {
                    show(self);
                    ask_for_the_keyboard(self);
                }

                #[unsafe(method(orderFrontRegardless))]
                fn order_front(&self) {
                    show(self);
                }

                #[unsafe(method(orderOut:))]
                fn order_out(&self, _: Option<&AnyObject>) {
                    hide(self);
                }

                #[unsafe(method(resignKeyWindow))]
                fn let_go_of_the_keyboard(&self) {
                    if types_in(self) {
                        pass_the_keyboard(None);
                    }
                }

                #[unsafe(method(close))]
                fn shut(&self) {
                    let _: () = unsafe { msg_send![super(self), close] };
                    hide(self);
                }
            }
        );
    };
}

bench_window!(BenchWindow, "FuyuBenchWindow", NSWindow, NSResponder, NSObject);
bench_window!(BenchPanel, "FuyuBenchPanel", NSPanel, NSWindow, NSResponder, NSObject);

struct Handle(NonNull<c_void>);

impl HasWindowHandle for Handle {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        Ok(unsafe { WindowHandle::borrow_raw(RawWindowHandle::AppKit(AppKitWindowHandle::new(self.0))) })
    }
}

pub(super) fn application() -> Retained<NSApplication> {
    unsafe { msg_send![BenchApplication::class(), sharedApplication] }
}

fn anywhere() -> NSRect {
    NSRect::new(NSPoint::new(200.0, 200.0), NSSize::new(300.0, 200.0))
}

fn settings() -> Retained<NSWindow> {
    in_dock(true);
    let style = NSWindowStyleMask::Titled | NSWindowStyleMask::Closable;
    let made: Retained<BenchWindow> = unsafe {
        msg_send![BenchWindow::alloc(main_thread()), initWithContentRect: anywhere(), styleMask: style, backing: NSBackingStoreType::Buffered, defer: true]
    };
    unsafe { made.setReleasedWhenClosed(false) };
    click(&made);
    made.into_super()
}

pub(super) fn types_in_nothing() {
    DESK.with(|desk| desk.key.take());
}

pub(super) fn settings_in_front() -> Retained<NSWindow> {
    DESK.with(|desk| {
        desk.key.take();
        desk.shown.take();
        desk.other_desktop.set(false);
    });
    settings()
}

pub(super) struct Shown {
    pub(super) window: Retained<NSWindow>,
    panel: Panel,
}

pub(super) fn shown(kind: Kind) -> Shown {
    let style = NSWindowStyleMask::NonactivatingPanel;
    let made: Retained<BenchPanel> = unsafe {
        msg_send![BenchPanel::alloc(main_thread()), initWithContentRect: anywhere(), styleMask: style, backing: NSBackingStoreType::Buffered, defer: true]
    };
    unsafe { made.setReleasedWhenClosed(false) };
    let view = made.contentView().expect("a window has a view");
    let panel = Panel::adopt(&Handle(NonNull::from(&*view).cast()), kind, Rc::new(|_| {})).expect("it is a Mac window");
    panel.show(true);
    settle();
    Shown { window: made.into_super().into_super(), panel }
}

fn with_the_red_button(window: &Retained<NSWindow>) {
    let again = window.clone();
    later_like_gpui(move || {
        in_dock(false);
        later_like_gpui(move || again.close());
    });
    window.close();
}

fn with_escape(window: &Retained<NSWindow>) {
    in_dock(false);
    let window = window.clone();
    later_like_gpui(move || window.close());
}

type Way = (&'static str, fn(&Retained<NSWindow>));
const WAYS: [Way; 2] = [("the red button", with_the_red_button), ("Escape", with_escape)];

fn leaves_fuyu(close: fn(&Retained<NSWindow>)) {
    for pinned in [false, true] {
        let settings = settings_in_front();
        let _pin = pinned.then(|| shown(Kind::Pin));
        close(&settings);
        settle();
        assert!(!active() && key().is_none(), "with a pin: {pinned}");
    }
}

pub(super) fn closing_settings_with_the_red_button_leaves_fuyu() {
    leaves_fuyu(with_the_red_button);
}

pub(super) fn closing_settings_with_escape_leaves_fuyu() {
    leaves_fuyu(with_escape);
}

pub(super) fn closing_settings_leaves_the_user_in_the_pin_they_type_in() {
    for (way, close) in WAYS {
        let settings = settings_in_front();
        let pin = shown(Kind::Pin);
        click(&pin.window);
        close(&settings);
        settle();
        assert!(active() && types_in(&pin.window), "{way}");
    }
}

pub(super) fn a_panel_that_asks_while_settings_close_keeps_the_keyboard() {
    for (way, close) in WAYS {
        let settings = settings_in_front();
        let pin = shown(Kind::Pin);
        close(&settings);
        let panel = pin.panel.clone();
        if is_shown(&settings) {
            later_like_gpui(move || _ = panel.take_keyboard(Reason::Asked));
        } else {
            assert!(panel.take_keyboard(Reason::Asked));
        }
        settle();
        assert!(active() && types_in(&pin.window), "{way}");
    }
}

pub(super) fn settings_opened_again_at_once_stay_and_can_be_closed_again() {
    for (way, close) in WAYS {
        let before = settings_in_front();
        let _pin = shown(Kind::Pin);
        close(&before);
        if is_shown(&before) {
            let after = settings();
            settle();
            assert!(active() && types_in(&after), "{way}");
            close(&after);
        }
        settle();
        assert!(!active(), "{way}");
    }
}

pub(super) fn settings_that_never_opened_leave_fuyu_too() {
    drop(settings_in_front());
    DESK.with(|desk| desk.shown.take());
    pass_the_keyboard(None);
    in_dock(false);
    settle();
    assert!(!active());
}

pub(super) fn the_cover_clicked_last_keeps_the_keyboard_and_settings_get_it_afterwards() {
    for pinned in [false, true] {
        let settings = settings_in_front();
        let _pin = pinned.then(|| shown(Kind::Pin));
        let (first, second) = (shown(Kind::Popup), shown(Kind::Popup));
        assert!(first.panel.take_keyboard(Reason::Asked));
        assert!(types_in(&first.window) && !types_in(&settings));
        let before = first.panel.clone();
        second.panel.soon(move |panel| {
            assert!(panel.take_keyboard_from(&before, Reason::Asked));
        });
        settle();
        assert!(types_in(&second.window) && !types_in(&settings), "with a pin: {pinned}");
        let covers = [first.panel.clone(), second.panel.clone()];
        second.panel.soon(move |panel| {
            panel.give_back_keyboard(Reason::Asked);
            covers.iter().for_each(|cover| cover.show(false));
        });
        settle();
        assert!(active() && types_in(&settings), "with a pin: {pinned}");
    }
}

fn close_a_pin(pin: Shown) {
    pin.panel.give_back_keyboard(Reason::Asked);
    later_like_gpui(move || pin.window.close());
    settle();
}

pub(super) fn closing_a_pin_the_user_clicked_gives_settings_the_keyboard() {
    let settings = settings_in_front();
    let pin = shown(Kind::Pin);
    click(&pin.window);
    close_a_pin(pin);
    assert!(active() && types_in(&settings));

    let (older, newer) = (shown(Kind::Pin), shown(Kind::Pin));
    click(&older.window);
    click(&newer.window);
    close_a_pin(newer);
    assert!(active() && types_in(&settings), "not the pin that was clicked before");
}

pub(super) fn a_pin_gets_the_keyboard_back_from_a_pop_up() {
    let _settings = settings_in_front();
    let (pin, pop_up) = (shown(Kind::Pin), shown(Kind::Popup));
    click(&pin.window);
    assert!(pop_up.panel.take_keyboard(Reason::Asked));
    pop_up.panel.give_back_keyboard(Reason::Asked);
    settle();
    assert!(active() && types_in(&pin.window));
}

pub(super) fn settings_nobody_can_see_are_not_given_the_keyboard() {
    let _settings = settings_in_front();
    let pin = shown(Kind::Pin);
    click(&pin.window);
    DESK.with(|desk| desk.other_desktop.set(true));
    close_a_pin(pin);
    assert!(!active(), "they are on another desktop");
}

pub(super) fn a_return_is_dropped_when_the_user_went_to_another_program() {
    let _settings = settings_in_front();
    let pop_up = shown(Kind::Popup);
    assert!(pop_up.panel.take_keyboard(Reason::Asked));
    pop_up.panel.give_back_keyboard(Reason::Asked);
    application().deactivate();
    let asked = DESK.with(|desk| desk.asked.get());
    settle();
    assert_eq!(DESK.with(|desk| desk.asked.get()), asked);
}

fn adopted_normal() -> Shown {
    let style = NSWindowStyleMask::Titled
        | NSWindowStyleMask::Closable
        | NSWindowStyleMask::Miniaturizable
        | NSWindowStyleMask::Resizable;
    let made: Retained<BenchWindow> = unsafe {
        msg_send![BenchWindow::alloc(main_thread()), initWithContentRect: anywhere(), styleMask: style, backing: NSBackingStoreType::Buffered, defer: true]
    };
    unsafe { made.setReleasedWhenClosed(false) };
    let view = made.contentView().expect("a window has a view");
    let panel = Panel::adopt(&Handle(NonNull::from(&*view).cast()), Kind::Normal, Rc::new(|_| {})).expect("it is a Mac window");
    settle();
    Shown { window: made.into_super(), panel }
}

pub(super) fn a_normal_window_joins_the_dock_like_settings_and_shares_it() {
    DESK.with(|desk| {
        desk.key.take();
        desk.shown.take();
        desk.miniaturized.take();
        desk.other_desktop.set(false);
        desk.hidden.set(false);
        desk.active.set(false);
    });
    in_dock(false);
    settle();
    assert!(!DESK.with(|desk| desk.in_dock.get()));

    let normal = adopted_normal();
    assert_eq!(normal.window.level(), 0);
    assert!(normal.window.hasShadow());
    assert!(!DESK.with(|desk| desk.in_dock.get()));

    normal.panel.show(true);
    assert!(DESK.with(|desk| desk.in_dock.get()));
    assert!(normal.panel.take_keyboard(Reason::Asked));
    settle();
    assert!(active() && types_in(&normal.window));

    DESK.with(|desk| desk.miniaturized.borrow_mut().push(normal.window.clone()));
    pass_the_keyboard(None);
    assert!(!normal.panel.visible());
    assert!(normal.panel.take_keyboard(Reason::Asked));
    settle();
    assert!(!normal.window.isMiniaturized() && active() && types_in(&normal.window));

    DESK.with(|desk| {
        desk.hidden.set(true);
        desk.active.set(false);
    });
    pass_the_keyboard(None);
    assert!(!normal.panel.visible());
    assert!(normal.panel.take_keyboard(Reason::Asked));
    settle();
    assert!(!application().isHidden() && active() && types_in(&normal.window));

    let settings = settings();
    assert!(active() && types_in(&settings));
    with_the_red_button(&settings);
    settle();
    assert!(DESK.with(|desk| desk.in_dock.get()));
    assert!(active() && types_in(&normal.window));

    normal.panel.give_back_keyboard(Reason::Asked);
    normal.panel.show(false);
    settle();
    assert!(!normal.panel.take_keyboard(Reason::Asked));
    assert!(!DESK.with(|desk| desk.in_dock.get()));
    assert!(!active() && key().is_none());
}
