use objc2::{MainThreadMarker, msg_send, sel};
use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy, NSView};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

pub(super) fn activate_self(app: &NSApplication) {
    let modern: bool = unsafe { msg_send![app, respondsToSelector: sel!(activate)] };
    if modern {
        let _: () = unsafe { msg_send![app, activate] };
    } else {
        let _: () = unsafe { msg_send![app, activateIgnoringOtherApps: true] };
    }
}

pub fn in_dock(on: bool) {
    let Some(marker) = MainThreadMarker::new() else { return };
    let app = NSApplication::sharedApplication(marker);
    let policy = if on { NSApplicationActivationPolicy::Regular } else { NSApplicationActivationPolicy::Accessory };
    app.setActivationPolicy(policy);
    if !on && app.isActive() && app.keyWindow().is_none() {
        app.deactivate();
    }
}

pub fn to_front(window: &impl HasWindowHandle) -> Option<Box<dyn FnOnce()>> {
    let _ = MainThreadMarker::new()?;
    let RawWindowHandle::AppKit(handle) = window.window_handle().ok()?.as_raw() else { return None };
    let view = unsafe { handle.ns_view.cast::<NSView>().as_ref() };
    let window = view.window()?;
    Some(Box::new(move || {
        let Some(marker) = MainThreadMarker::new() else { return };
        let app = NSApplication::sharedApplication(marker);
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
