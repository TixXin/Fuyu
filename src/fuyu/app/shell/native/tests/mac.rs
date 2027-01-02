#![cfg_attr(target_os = "macos", no_main)]
#![cfg(target_os = "macos")]

use std::{
    cell::{Cell, RefCell},
    ffi::c_void,
    panic::{AssertUnwindSafe, catch_unwind},
    ptr::NonNull,
    rc::Rc,
};

use app_shell_native::{Kind, Moment, Outline, Panel, Pixels, Point, Reason, Signals, comfort, cursor, left_button_down, screens};
use objc2::{
    ClassType, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::{AnyClass, AnyObject, Imp, NSObject, NSObjectProtocol, Sel},
    sel,
};
use objc2_app_kit::{
    NSApplicationActivationPolicy, NSBackingStoreType, NSColorSpace, NSEvent, NSPanel, NSPopUpMenuWindowLevel, NSResponder, NSScreen, NSSystemColorsDidChangeNotification, NSView, NSWindow,
    NSWindowDidChangeBackingPropertiesNotification, NSWindowCollectionBehavior, NSWindowSharingType, NSWindowStyleMask, NSWorkspace, NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification, NSWorkspaceActiveSpaceDidChangeNotification,
    NSWorkspaceWillPowerOffNotification,
};
use objc2_foundation::{NSNotificationCenter, NSPoint, NSRect, NSSize};
use objc2_quartz_core::CALayer;
use raw_window_handle::{AppKitWindowHandle, HandleError, HasWindowHandle, RawWindowHandle, WindowHandle};

#[path = "mac/haptic.rs"]
mod haptic;
#[path = "mac/keyboard.rs"]
mod keyboard;
#[path = "mac/menu.rs"]
mod menu;

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    static kCFRunLoopDefaultMode: *const c_void;
    fn CFRunLoopRunInMode(mode: *const c_void, seconds: f64, after_one: u8) -> i32;
}

define_class!(
    #[unsafe(super(NSPanel, NSWindow, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "FuyuNeverShownPanel"]
    struct NeverShown;

    unsafe impl NSObjectProtocol for NeverShown {}

    impl NeverShown {
        #[unsafe(method(isVisible))]
        fn is_visible(&self) -> bool {
            true
        }

        #[unsafe(method(canBecomeKeyWindow))]
        fn can_become_key(&self) -> bool {
            true
        }

        #[unsafe(method(display))]
        fn draw(&self) {}

        #[unsafe(method(displayIfNeeded))]
        fn draw_if_needed(&self) {}

        #[unsafe(method(orderFrontRegardless))]
        fn order_front(&self) {
            self.constrain();
        }

        #[unsafe(method(makeKeyAndOrderFront:))]
        fn take_key(&self, _: Option<&AnyObject>) {
            self.constrain();
        }

        #[unsafe(method(mouseLocationOutsideOfEventStream))]
        fn pointer(&self) -> NSPoint {
            let (at, frame) = (NSEvent::mouseLocation(), self.frame());
            NSPoint::new(at.x - frame.origin.x, at.y - frame.origin.y)
        }
    }
);

impl NeverShown {
    fn constrain(&self) {
        let frame = self.constrainFrameRect_toScreen(self.frame(), NSScreen::screens(self.mtm()).firstObject().as_deref());
        self.setFrame_display(frame, false);
    }
}

define_class!(
    #[unsafe(super(NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "FuyuListeningView"]
    #[ivars = RefCell<Vec<NSPoint>>]
    struct Listening;

    unsafe impl NSObjectProtocol for Listening {}

    impl Listening {
        #[unsafe(method(mouseMoved:))]
        fn moved(&self, event: &NSEvent) {
            self.ivars().borrow_mut().push(event.locationInWindow());
        }
    }
);

struct Bench {
    window: Retained<NeverShown>,
    view: Retained<Listening>,
}

impl HasWindowHandle for Bench {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        let view = NonNull::from(&*self.view).cast::<c_void>();
        Ok(unsafe { WindowHandle::borrow_raw(RawWindowHandle::AppKit(AppKitWindowHandle::new(view))) })
    }
}

fn main_thread() -> MainThreadMarker {
    MainThreadMarker::new().expect("these run on the main thread")
}

fn ground() -> f64 {
    NSScreen::screens(main_thread()).firstObject().expect("there is a screen").frame().size.height
}

fn cocoa(area: Pixels) -> NSRect {
    let size = NSSize::new(f64::from(area.width()), f64::from(area.height()));
    NSRect::new(NSPoint::new(f64::from(area.left), ground() - f64::from(area.bottom)), size)
}

fn made_like_gpui(area: Pixels) -> Bench {
    let marker = main_thread();
    let style = NSWindowStyleMask::Titled | NSWindowStyleMask::FullSizeContentView | NSWindowStyleMask::NonactivatingPanel;
    let window: Retained<NeverShown> = unsafe {
        msg_send![NeverShown::alloc(marker), initWithContentRect: cocoa(area), styleMask: style, backing: NSBackingStoreType::Buffered, defer: true]
    };
    unsafe { window.setReleasedWhenClosed(false) };
    window.setLevel(NSPopUpMenuWindowLevel);
    let whole = NSRect::new(NSPoint::new(0.0, 0.0), cocoa(area).size);
    let view = Listening::alloc(marker).set_ivars(RefCell::default());
    let view: Retained<Listening> = unsafe { msg_send![super(view), initWithFrame: whole] };
    window.contentView().expect("a window has a view").addSubview(&view);
    window.setFrame_display(cocoa(area), false);
    Bench { window, view }
}

fn settle() {
    unsafe { CFRunLoopRunInMode(kCFRunLoopDefaultMode, 0.05, 0) };
}

fn adopt(bench: &Bench, kind: Kind) -> Panel {
    let panel = Panel::adopt(bench, kind, Rc::new(|_| {})).expect("it is a Mac window");
    settle();
    panel
}

fn at_the_top() -> Pixels {
    let screen = screens().into_iter().find(|screen| screen.primary).expect("there is a first screen").area;
    Pixels::new(screen.left + 40, screen.top, 400, 300)
}

fn every_screen_is_known_by_its_own_display() {
    let found = screens();
    assert!(!found.is_empty());
    for (at, screen) in found.iter().enumerate() {
        assert_ne!(screen.id, "display-0");
        assert!(found[..at].iter().all(|other| other.id != screen.id), "{}", screen.id);
    }
}

fn pop_ups_and_pins_stay_on_their_own_level() {
    for (kind, level) in [(Kind::Popup, 28), (Kind::Pin, 3), (Kind::Taskbar, 3)] {
        let bench = made_like_gpui(at_the_top());
        let _panel = adopt(&bench, kind);
        assert_eq!(bench.window.level(), level, "{kind:?}");
    }
}

fn a_card_on_the_desktop_stays_above_the_icons_and_out_of_full_screen() {
    let bench = made_like_gpui(at_the_top());
    let panel = adopt(&bench, Kind::Desktop);
    let level = bench.window.level();
    assert!(level > -2_147_483_603 && level < -1_000_000, "{level}");
    let spaces = bench.window.collectionBehavior();
    assert!(spaces.contains(NSWindowCollectionBehavior::CanJoinAllSpaces | NSWindowCollectionBehavior::Stationary));
    assert!(!spaces.contains(NSWindowCollectionBehavior::FullScreenAuxiliary));
    assert!(!panel.settle());
    bench.window.setLevel(0);
    assert!(panel.settle() && bench.window.level() == level);
    assert!(!panel.settle());
}

fn a_panel_can_be_kept_out_of_pictures() {
    let bench = made_like_gpui(at_the_top());
    let panel = adopt(&bench, Kind::Popup);
    assert_ne!(bench.window.sharingType(), NSWindowSharingType::None);
    assert_eq!(panel.keep_out_of_pictures(true), app_shell_native::keeps_out_of_pictures());
    assert_eq!(bench.window.sharingType(), NSWindowSharingType::None);
    assert!(panel.keep_out_of_pictures(false));
    assert_eq!(bench.window.sharingType(), NSWindowSharingType::ReadOnly);
}

fn a_panel_beside_the_menu_bar_is_not_pushed_below_it() {
    let area = at_the_top();
    let bench = made_like_gpui(area);
    let panel = adopt(&bench, Kind::Popup);
    panel.place(area);
    assert_eq!(panel.frame(), area, "after it was placed");
    panel.show(true);
    assert_eq!(panel.frame(), area, "after it was shown");
    panel.take_keyboard(Reason::Asked);
    assert_eq!(panel.frame(), area, "after it asked for the keyboard");
    panel.move_to(Point { x: area.left + 30, y: area.top });
    assert_eq!(panel.frame(), Pixels::new(area.left + 30, area.top, area.width(), area.height()), "after it was dragged along the edge");
}

fn a_cover_opened_below_the_menu_bar_goes_back_over_its_whole_screen() {
    for screen in screens() {
        let bench = made_like_gpui(screen.area);
        assert!(bench.window.frame().origin.y < cocoa(screen.area).origin.y, "AppKit pushes a window with a title bar down");
        let panel = adopt(&bench, Kind::Popup);
        assert_eq!(panel.frame(), screen.area);
    }
}

thread_local! {
    static POINTER: Cell<NSPoint> = const { Cell::new(NSPoint::new(0.0, 0.0)) };
}

unsafe extern "C-unwind" fn pointer(_: *mut AnyObject, _: Sel) -> NSPoint {
    POINTER.get()
}

unsafe extern "C-unwind" fn no_other_program(_: *mut AnyObject, _: Sel) -> *mut AnyObject {
    std::ptr::null_mut()
}

fn stand_in_for_the_user() {
    let where_it_is = NSEvent::class().class_method(sel!(mouseLocation)).expect("AppKit tells where the pointer is");
    let who_is_in_front = NSWorkspace::class().instance_method(sel!(frontmostApplication)).expect("AppKit tells who is in front");
    unsafe {
        where_it_is.set_implementation(std::mem::transmute::<unsafe extern "C-unwind" fn(*mut AnyObject, Sel) -> NSPoint, Imp>(pointer));
        who_is_in_front.set_implementation(std::mem::transmute::<unsafe extern "C-unwind" fn(*mut AnyObject, Sel) -> *mut AnyObject, Imp>(no_other_program));
    }
}

fn a_view_hears_when_the_shape_grows_under_the_pointer_and_shrinks_away_from_it() {
    if left_button_down() {
        println!("not looked at: a mouse button is down, and then the view is told nothing");
        return;
    }
    let first = NSScreen::screens(main_thread()).firstObject().expect("there is a screen").frame();
    let across = first.origin.x + first.size.width / 2.0;
    for (place, height) in [("the middle of the screen", first.size.height / 2.0), ("the menu bar", first.size.height - 5.0)] {
        POINTER.set(NSPoint::new(across, first.origin.y + height));
        let at = cursor().expect("the pointer is somewhere");
        let area = Pixels::new(at.x - 200, at.y - 150, 400, 300);
        let bench = made_like_gpui(area);
        let panel = adopt(&bench, Kind::Popup);
        panel.place(area);
        let small = Outline { width: 4.0, height: 4.0, ..Outline::default() };
        panel.outline(&[small]);
        settle();
        let last = || bench.view.ivars().take().last().copied();
        assert!(bench.window.ignoresMouseEvents(), "the pointer is beside the shape, in {place}");
        assert_eq!(last(), None, "{place}");

        panel.outline(&[Outline { width: 400.0, height: 300.0, ..Outline::default() }]);
        assert!(!bench.window.ignoresMouseEvents(), "the pointer is on the shape, in {place}");
        settle();
        let come = last().expect("the view was told that it came");
        assert!((0.0..400.0).contains(&come.x) && (0.0..300.0).contains(&come.y), "{come:?}, in {place}");

        panel.outline(&[small]);
        assert!(bench.window.ignoresMouseEvents(), "the pointer is beside the shape again, in {place}");
        settle();
        let gone = last().expect("the view was told that it left");
        assert!(gone.x < 0.0 && gone.y < 0.0, "{gone:?}, in {place}");
    }
}

fn a_panel_is_drawn_in_srgb_and_stays_so() {
    let srgb = NSColorSpace::sRGBColorSpace().CGColorSpace();
    let metal = AnyClass::get(c"CAMetalLayer").expect("QuartzCore is loaded");
    let layer: Retained<CALayer> = unsafe { msg_send![metal, layer] };
    let space_of = |layer: &CALayer| {
        let mut space = srgb.clone();
        space.clone_from(&unsafe { msg_send![layer, colorspace] });
        space
    };
    let area = at_the_top();
    let bench = made_like_gpui(area);
    bench.view.setLayer(Some(&layer));
    bench.view.setWantsLayer(true);
    assert!(space_of(&layer).is_none(), "GPUI gives it none");
    let panel = adopt(&bench, Kind::Popup);
    assert!(srgb.is_some() && space_of(&layer) == srgb);

    panel.place(Pixels::new(area.left, area.top, area.width() * 2, area.height() * 2));
    layer.setContentsScale(3.0);
    settle();
    assert!(space_of(&layer) == srgb, "after another size and scale");

    let nothing = space_of(&layer).filter(|_| false);
    let _: () = unsafe { msg_send![&*layer, setColorspace: nothing.as_deref()] };
    assert!(space_of(&layer).is_none());
    unsafe { NSNotificationCenter::defaultCenter().postNotificationName_object(NSWindowDidChangeBackingPropertiesNotification, Some(&bench.window)) };
    assert!(space_of(&layer) == srgb, "after it came to another screen");

    let plain = made_like_gpui(area);
    plain.view.setLayer(Some(&CALayer::new()));
    plain.view.setWantsLayer(true);
    let _panel = adopt(&plain, Kind::Popup);
}

fn a_log_out_that_was_only_asked_for_ends_nothing() {
    let heard = Rc::new(RefCell::new(Vec::new()));
    let ears = Rc::clone(&heard);
    let signals = Signals::listen(Rc::new(move |moment| ears.borrow_mut().push(moment))).expect("this is the main thread");
    let center = NSWorkspace::sharedWorkspace().notificationCenter();
    unsafe { center.postNotificationName_object(NSWorkspaceWillPowerOffNotification, None) };
    drop(signals);
    assert_eq!(*heard.borrow(), [Moment::SessionEnding]);
}

fn a_space_change_tells_front_before_space() {
    let heard = Rc::new(RefCell::new(Vec::new()));
    let ears = Rc::clone(&heard);
    let signals = Signals::listen(Rc::new(move |moment| ears.borrow_mut().push(moment))).expect("this is the main thread");
    let center = NSWorkspace::sharedWorkspace().notificationCenter();
    unsafe { center.postNotificationName_object(NSWorkspaceActiveSpaceDidChangeNotification, None) };
    drop(signals);
    assert_eq!(*heard.borrow(), [Moment::FrontChanged, Moment::SpaceChanged]);
}

fn the_accent_colour_of_the_system_can_be_read() {
    let accent = comfort().accent.expect("a Mac always has one");
    assert!(accent <= 0xFF_FFFF, "{accent:#x}");
}

fn other_colours_and_other_comforts_of_the_system_are_told_at_once() {
    let heard = Rc::new(RefCell::new(Vec::new()));
    let ears = Rc::clone(&heard);
    let signals = Signals::listen(Rc::new(move |moment| ears.borrow_mut().push(moment))).expect("this is the main thread");
    unsafe { NSNotificationCenter::defaultCenter().postNotificationName_object(NSSystemColorsDidChangeNotification, None) };
    assert_eq!(*heard.borrow(), [Moment::ComfortChanged]);
    unsafe { NSWorkspace::sharedWorkspace().notificationCenter().postNotificationName_object(NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification, None) };
    let told = heard.borrow().len();
    assert!(told > 1 && heard.borrow().iter().all(|moment| *moment == Moment::ComfortChanged), "{:?}", heard.borrow());
    drop(signals);
    unsafe { NSNotificationCenter::defaultCenter().postNotificationName_object(NSSystemColorsDidChangeNotification, None) };
    assert_eq!(heard.borrow().len(), told, "nobody listens any more");
}

#[unsafe(no_mangle)]
extern "C" fn main() -> i32 {
    keyboard::application().setActivationPolicy(NSApplicationActivationPolicy::Prohibited);
    stand_in_for_the_user();
    let tests: [(&str, fn()); 29] = [
        ("every_screen_is_known_by_its_own_display", every_screen_is_known_by_its_own_display),
        ("a_card_on_the_desktop_stays_above_the_icons_and_out_of_full_screen", a_card_on_the_desktop_stays_above_the_icons_and_out_of_full_screen),
        ("a_panel_can_be_kept_out_of_pictures", a_panel_can_be_kept_out_of_pictures),
        ("pop_ups_and_pins_stay_on_their_own_level", pop_ups_and_pins_stay_on_their_own_level),
        ("the_accent_colour_of_the_system_can_be_read", the_accent_colour_of_the_system_can_be_read),
        ("other_colours_and_other_comforts_of_the_system_are_told_at_once", other_colours_and_other_comforts_of_the_system_are_told_at_once),
        ("a_panel_beside_the_menu_bar_is_not_pushed_below_it", a_panel_beside_the_menu_bar_is_not_pushed_below_it),
        ("a_cover_opened_below_the_menu_bar_goes_back_over_its_whole_screen", a_cover_opened_below_the_menu_bar_goes_back_over_its_whole_screen),
        ("a_view_hears_when_the_shape_grows_under_the_pointer_and_shrinks_away_from_it", a_view_hears_when_the_shape_grows_under_the_pointer_and_shrinks_away_from_it),
        ("a_panel_is_drawn_in_srgb_and_stays_so", a_panel_is_drawn_in_srgb_and_stays_so),
        ("closing_settings_with_the_red_button_leaves_fuyu", keyboard::closing_settings_with_the_red_button_leaves_fuyu),
        ("closing_settings_with_escape_leaves_fuyu", keyboard::closing_settings_with_escape_leaves_fuyu),
        ("closing_settings_leaves_the_user_in_the_pin_they_type_in", keyboard::closing_settings_leaves_the_user_in_the_pin_they_type_in),
        ("a_panel_that_asks_while_settings_close_keeps_the_keyboard", keyboard::a_panel_that_asks_while_settings_close_keeps_the_keyboard),
        ("settings_opened_again_at_once_stay_and_can_be_closed_again", keyboard::settings_opened_again_at_once_stay_and_can_be_closed_again),
        ("settings_that_never_opened_leave_fuyu_too", keyboard::settings_that_never_opened_leave_fuyu_too),
        ("the_cover_clicked_last_keeps_the_keyboard_and_settings_get_it_afterwards", keyboard::the_cover_clicked_last_keeps_the_keyboard_and_settings_get_it_afterwards),
        ("closing_a_pin_the_user_clicked_gives_settings_the_keyboard", keyboard::closing_a_pin_the_user_clicked_gives_settings_the_keyboard),
        ("a_pin_gets_the_keyboard_back_from_a_pop_up", keyboard::a_pin_gets_the_keyboard_back_from_a_pop_up),
        ("settings_nobody_can_see_are_not_given_the_keyboard", keyboard::settings_nobody_can_see_are_not_given_the_keyboard),
        ("a_return_is_dropped_when_the_user_went_to_another_program", keyboard::a_return_is_dropped_when_the_user_went_to_another_program),
        ("a_normal_window_joins_the_dock_like_settings_and_shares_it", keyboard::a_normal_window_joins_the_dock_like_settings_and_shares_it),
        ("a_key_on_its_way_is_told_from_everything_else", menu::a_key_on_its_way_is_told_from_everything_else),
        ("only_a_window_with_a_close_button_can_be_closed_from_the_menu", menu::only_a_window_with_a_close_button_can_be_closed_from_the_menu),
        ("the_system_panel_about_fuyu_gets_its_name_and_version", menu::the_system_panel_about_fuyu_gets_its_name_and_version),
        ("the_last_menu_lists_the_windows_in_any_language", menu::the_last_menu_lists_the_windows_in_any_language),
        ("a_log_out_that_was_only_asked_for_ends_nothing", a_log_out_that_was_only_asked_for_ends_nothing),
        ("a_space_change_tells_front_before_space", a_space_change_tells_front_before_space),
        ("perform_on_sends_appkit_patterns_and_ignores_plain_objects", haptic::perform_on_sends_appkit_patterns_and_ignores_plain_objects),
    ];
    println!("\nrunning {} tests", tests.len());
    let failed = Cell::new(0);
    for (name, test) in tests {
        let good = catch_unwind(AssertUnwindSafe(test)).is_ok();
        println!("test {name} ... {}", if good { "ok" } else { "FAILED" });
        failed.set(failed.get() + usize::from(!good));
    }
    let (failed, verdict) = (failed.get(), if failed.get() == 0 { "ok" } else { "FAILED" });
    println!("\ntest result: {verdict}. {} passed; {failed} failed", tests.len() - failed);
    if failed == 0 { 0 } else { 101 }
}
