use std::cell::Cell;
use std::ffi::c_void;

use objc2::rc::{Retained, Weak};
use objc2::runtime::{AnyObject, NSObject};
use objc2::{define_class, ffi, msg_send, sel, AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{NSEvent, NSTrackingArea, NSTrackingAreaOptions, NSWindow};
use objc2_foundation::{NSPoint, NSRect};

const SETTLE_SECONDS: f64 = 0.05;

static WATCHER_KEY: u8 = 0;

struct WatcherState {
    mtm: MainThreadMarker,
    window: Weak<NSWindow>,
    inside: Cell<bool>,
    report: Box<dyn Fn(bool)>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "FuyuWindowPointerWatcher"]
    #[ivars = WatcherState]
    struct PointerWatcher;

    impl PointerWatcher {
        #[unsafe(method(mouseEntered:))]
        fn mouse_entered(&self, _event: Option<&NSEvent>) {
            self.settle_soon();
        }

        #[unsafe(method(mouseExited:))]
        fn mouse_exited(&self, _event: Option<&NSEvent>) {
            self.set_inside(false);
        }

        #[unsafe(method(fuyuSettlePointer:))]
        fn settle_pointer(&self, _argument: Option<&AnyObject>) {
            let window = self.ivars().window.load();
            self.set_inside(window.is_some_and(|window| pointer_is_on(&window, self.ivars().mtm)));
        }
    }
);

impl PointerWatcher {
    fn new(window: &NSWindow, mtm: MainThreadMarker, report: Box<dyn Fn(bool)>) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(WatcherState {
            mtm,
            window: Weak::new(window),
            inside: Cell::new(false),
            report,
        });
        unsafe { msg_send![super(this), init] }
    }

    fn set_inside(&self, inside: bool) {
        if self.ivars().inside.replace(inside) != inside {
            (self.ivars().report)(inside);
        }
    }

    fn settle_soon(&self) {
        let nothing: Option<&AnyObject> = None;
        unsafe {
            let _: () = msg_send![
                self,
                performSelector: sel!(fuyuSettlePointer:),
                withObject: nothing,
                afterDelay: SETTLE_SECONDS
            ];
        }
    }
}

fn frame_contains(frame: NSRect, point: NSPoint) -> bool {
    point.x >= frame.origin.x
        && point.x < frame.origin.x + frame.size.width
        && point.y >= frame.origin.y
        && point.y < frame.origin.y + frame.size.height
}

fn takes_the_pointer(window: &NSWindow) -> bool {
    window.isVisible() && !window.ignoresMouseEvents()
}

fn pointer_is_on(window: &NSWindow, mtm: MainThreadMarker) -> bool {
    let point = NSEvent::mouseLocation();
    takes_the_pointer(window)
        && frame_contains(window.frame(), point)
        && NSWindow::windowNumberAtPoint_belowWindowWithWindowNumber(point, 0, mtm) == window.windowNumber()
}

fn watcher_key() -> *const c_void {
    std::ptr::from_ref(&WATCHER_KEY).cast()
}

fn watcher_of(window: &NSWindow) -> Option<Retained<PointerWatcher>> {
    unsafe {
        let stored = ffi::objc_getAssociatedObject(std::ptr::from_ref(window).cast(), watcher_key());
        Retained::retain(stored.cast_mut().cast::<PointerWatcher>())
    }
}

fn watch(window: &NSWindow, mtm: MainThreadMarker, report: Box<dyn Fn(bool)>) -> Result<(), String> {
    if watcher_of(window).is_some() {
        return Ok(());
    }
    let view = window.contentView().ok_or("The window has no content view yet.")?;
    let watcher = PointerWatcher::new(window, mtm, report);
    let options = NSTrackingAreaOptions::MouseEnteredAndExited
        | NSTrackingAreaOptions::ActiveAlways
        | NSTrackingAreaOptions::InVisibleRect;
    let area = unsafe {
        ffi::objc_setAssociatedObject(
            std::ptr::from_ref(window).cast_mut().cast(),
            watcher_key(),
            Retained::as_ptr(&watcher).cast_mut().cast(),
            ffi::OBJC_ASSOCIATION_RETAIN_NONATOMIC,
        );
        NSTrackingArea::initWithRect_options_owner_userInfo(NSTrackingArea::alloc(), NSRect::ZERO, options, Some(&watcher), None)
    };
    view.addTrackingArea(&area);
    watcher.settle_soon();
    Ok(())
}

pub fn watch_window_pointer(window: &NSWindow, report: impl Fn(bool) + 'static) -> Result<(), String> {
    let mtm = MainThreadMarker::new().ok_or("The pointer can only be watched from the main thread.")?;
    watch(window, mtm, Box::new(report))
}

pub fn recheck_window_pointer(window: &NSWindow) {
    let Some(watcher) = watcher_of(window) else {
        return;
    };
    if !takes_the_pointer(window) {
        watcher.set_inside(false);
    }
    watcher.settle_soon();
}

pub fn repeat_window_pointer(window: &NSWindow) {
    if let Some(watcher) = watcher_of(window) {
        (watcher.ivars().report)(watcher.ivars().inside.get());
    }
}

#[cfg(test)]
mod tests;
