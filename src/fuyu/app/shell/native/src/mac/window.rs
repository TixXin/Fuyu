use block2::RcBlock;
use objc2::{MainThreadMarker, msg_send, rc::Weak};
use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy, NSView};
use objc2_foundation::NSOperationQueue;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

fn activate_self(app: &NSApplication) {
    let _: () = unsafe { msg_send![app, activateIgnoringOtherApps: true] };
}

fn deactivate_if_idle(app: &NSApplication) {
    if app.activationPolicy() == NSApplicationActivationPolicy::Accessory && app.isActive() && app.keyWindow().is_none() {
        app.deactivate();
    }
}

pub fn in_dock(on: bool) {
    let Some(marker) = MainThreadMarker::new() else { return };
    let app = NSApplication::sharedApplication(marker);
    let policy = if on { NSApplicationActivationPolicy::Regular } else { NSApplicationActivationPolicy::Accessory };
    app.setActivationPolicy(policy);
    if !on {
        deactivate_if_idle(&app);
        if app.isActive() {
            let block = RcBlock::new(move || {
                if let Some(marker) = MainThreadMarker::new() {
                    deactivate_if_idle(&NSApplication::sharedApplication(marker));
                }
            });
            unsafe { NSOperationQueue::mainQueue().addOperationWithBlock(&block) };
        }
    }
}

pub fn to_front(window: &impl HasWindowHandle) -> Option<Box<dyn FnOnce()>> {
    let _ = MainThreadMarker::new()?;
    let RawWindowHandle::AppKit(handle) = window.window_handle().ok()?.as_raw() else { return None };
    let view = unsafe { handle.ns_view.cast::<NSView>().as_ref() };
    let window = Weak::from_retained(&view.window()?);
    Some(Box::new(move || {
        let Some(marker) = MainThreadMarker::new() else { return };
        let Some(window) = window.load() else { return };
        let app = NSApplication::sharedApplication(marker);
        if !app.windows().iter().any(|open| std::ptr::eq(&*open, &*window)) {
            return;
        }
        if app.isHidden() {
            app.unhide(None);
        }
        if window.isMiniaturized() {
            window.deminiaturize(None);
        }
        activate_self(&app);
        window.makeKeyAndOrderFront(None);
        window.orderFrontRegardless();
    }))
}
