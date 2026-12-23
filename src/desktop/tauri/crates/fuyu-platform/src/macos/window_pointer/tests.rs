use std::cell::{Cell, RefCell};
use std::ptr;
use std::rc::Rc;

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject};
use objc2::{define_class, msg_send, AnyThread, DefinedClass, MainThreadMarker};
use objc2_app_kit::{NSEvent, NSTrackingArea, NSTrackingAreaOptions, NSWindow};
use objc2_foundation::{NSDate, NSPoint, NSRect, NSRunLoop, NSSize};

use super::{frame_contains, recheck_window_pointer, repeat_window_pointer, watch, SETTLE_SECONDS};

#[derive(Default)]
struct ViewState {
    areas: RefCell<Vec<Retained<NSTrackingArea>>>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[name = "FuyuTestPointerView"]
    #[ivars = ViewState]
    struct FakeView;

    impl FakeView {
        #[unsafe(method(addTrackingArea:))]
        fn add_tracking_area(&self, area: &NSTrackingArea) {
            self.ivars().areas.borrow_mut().push(unsafe { Retained::retain(ptr::from_ref(area).cast_mut()) }.expect("an area"));
        }
    }
);

struct WindowState {
    view: Retained<FakeView>,
    visible: Cell<bool>,
    ignores: Cell<bool>,
    covered: Cell<bool>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[name = "FuyuTestPointerWindow"]
    #[ivars = WindowState]
    struct FakeWindow;

    impl FakeWindow {
        #[unsafe(method(contentView))]
        fn content_view(&self) -> *mut AnyObject {
            Retained::as_ptr(&self.ivars().view).cast_mut().cast()
        }

        #[unsafe(method(isVisible))]
        fn is_visible(&self) -> bool {
            self.ivars().visible.get()
        }

        #[unsafe(method(ignoresMouseEvents))]
        fn ignores_mouse_events(&self) -> bool {
            self.ivars().ignores.get()
        }

        #[unsafe(method(frame))]
        fn frame(&self) -> NSRect {
            NSRect::new(NSPoint::new(-1e6, -1e6), NSSize::new(2e6, 2e6))
        }

        #[unsafe(method(windowNumber))]
        fn window_number(&self) -> isize {
            let top = NSWindow::windowNumberAtPoint_belowWindowWithWindowNumber(NSEvent::mouseLocation(), 0, any_thread());
            if self.ivars().covered.get() { top + 1 } else { top }
        }
    }
);

fn any_thread() -> MainThreadMarker {
    unsafe { MainThreadMarker::new_unchecked() }
}

struct Watched {
    window: Retained<FakeWindow>,
    heard: Rc<RefCell<Vec<bool>>>,
}

impl Watched {
    fn new() -> Self {
        let watched = Self::under_the_pointer();
        watched.window.ivars().covered.set(true);
        settle();
        watched.window.ivars().covered.set(false);
        watched
    }

    fn under_the_pointer() -> Self {
        let view: Retained<FakeView> = unsafe { msg_send![super(FakeView::alloc().set_ivars(ViewState::default())), init] };
        let state = WindowState { view, visible: Cell::new(true), ignores: Cell::new(false), covered: Cell::new(false) };
        let window: Retained<FakeWindow> = unsafe { msg_send![super(FakeWindow::alloc().set_ivars(state)), init] };
        let watched = Self { window, heard: Rc::default() };
        watched.install();
        watched
    }

    fn window(&self) -> &NSWindow {
        unsafe { &*Retained::as_ptr(&self.window).cast::<NSWindow>() }
    }

    fn install(&self) {
        let heard = Rc::clone(&self.heard);
        watch(self.window(), any_thread(), Box::new(move |inside| heard.borrow_mut().push(inside))).expect("the pointer is watched");
    }

    fn areas(&self) -> Vec<Retained<NSTrackingArea>> {
        self.window.ivars().view.ivars().areas.borrow().clone()
    }

    fn owner(&self) -> Retained<AnyObject> {
        self.areas()[0].owner().expect("the watcher lives as long as the window")
    }

    fn enter(&self) {
        let _: () = unsafe { msg_send![&*self.owner(), mouseEntered: ptr::null_mut::<AnyObject>()] };
        settle();
    }

    fn exit(&self) {
        let _: () = unsafe { msg_send![&*self.owner(), mouseExited: ptr::null_mut::<AnyObject>()] };
    }

    fn recheck(&self) {
        recheck_window_pointer(self.window());
    }

    fn heard(&self) -> Vec<bool> {
        self.heard.take()
    }
}

fn settle() {
    let until = NSDate::dateWithTimeIntervalSinceNow(SETTLE_SECONDS * 4.0);
    while until.timeIntervalSinceNow() > 0.0 {
        NSRunLoop::currentRunLoop().runUntilDate(&until);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

#[test]
fn entering_and_leaving_are_each_reported_once_whether_or_not_the_window_has_focus() {
    let watched = Watched::new();
    let options = watched.areas()[0].options();
    assert!(options.contains(NSTrackingAreaOptions::ActiveAlways));
    assert!(!options.contains(NSTrackingAreaOptions::MouseMoved), "moving inside the window costs nothing");
    watched.enter();
    watched.enter();
    assert_eq!(watched.heard(), [true]);
    watched.exit();
    watched.exit();
    assert_eq!(watched.heard(), [false]);
}

#[test]
fn passing_over_quickly_is_not_reported() {
    let watched = Watched::new();
    let _: () = unsafe { msg_send![&*watched.owner(), mouseEntered: ptr::null_mut::<AnyObject>()] };
    watched.window.ivars().covered.set(true);
    watched.exit();
    settle();
    assert!(watched.heard().is_empty());
}

#[test]
fn a_hidden_covered_or_click_through_window_is_never_entered() {
    let watched = Watched::new();
    let state = watched.window.ivars();
    for blocked in [&state.covered, &state.ignores] {
        blocked.set(true);
        watched.enter();
        assert!(watched.heard().is_empty());
        blocked.set(false);
    }
    state.visible.set(false);
    watched.enter();
    assert!(watched.heard().is_empty());
}

#[test]
fn a_window_that_stops_taking_the_pointer_is_left_at_once_and_entered_again_later() {
    let watched = Watched::new();
    watched.enter();
    watched.window.ivars().ignores.set(true);
    watched.recheck();
    assert_eq!(watched.heard(), [true, false]);
    watched.window.ivars().ignores.set(false);
    watched.recheck();
    settle();
    assert_eq!(watched.heard(), [true]);
    watched.window.ivars().visible.set(false);
    watched.recheck();
    assert_eq!(watched.heard(), [false]);
}

#[test]
fn a_window_that_opens_under_a_still_pointer_is_entered() {
    let watched = Watched::under_the_pointer();
    settle();
    assert_eq!(watched.heard(), [true]);
}

#[test]
fn a_window_that_takes_the_pointer_again_just_after_the_check_is_entered() {
    let watched = Watched::new();
    watched.window.ivars().ignores.set(true);
    watched.recheck();
    watched.window.ivars().ignores.set(false);
    settle();
    assert_eq!(watched.heard(), [true]);
}

#[test]
fn the_current_state_can_be_reported_again() {
    let watched = Watched::new();
    repeat_window_pointer(watched.window());
    watched.enter();
    repeat_window_pointer(watched.window());
    assert_eq!(watched.heard(), [false, true, true]);
}

#[test]
fn watching_the_same_window_again_changes_nothing() {
    let watched = Watched::new();
    watched.install();
    assert_eq!(watched.areas().len(), 1);
    watched.enter();
    assert_eq!(watched.heard(), [true]);
}

#[test]
fn a_pointer_on_the_far_edge_or_on_another_display_is_outside() {
    let left_display = NSRect::new(NSPoint::new(-1500.0, 200.0), NSSize::new(400.0, 300.0));
    assert!(frame_contains(left_display, NSPoint::new(-1500.0, 200.0)));
    assert!(frame_contains(left_display, NSPoint::new(-1101.0, 499.0)));
    assert!(!frame_contains(left_display, NSPoint::new(-1100.0, 300.0)));
    assert!(!frame_contains(left_display, NSPoint::new(-1300.0, 500.0)));
    assert!(!frame_contains(left_display, NSPoint::new(100.0, 300.0)));
}
