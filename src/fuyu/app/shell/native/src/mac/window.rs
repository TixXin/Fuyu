use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use block2::RcBlock;
use objc2::{MainThreadMarker, msg_send, rc::Weak};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSPanel, NSRunningApplication, NSView, NSWorkspace, NSWorkspaceDidActivateApplicationNotification,
};
use objc2_foundation::NSOperationQueue;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

use super::{
    order::{external_front, hand_over},
    signals::Watch,
};
use crate::rules::{
    focus::may_get_it_back,
    mac::{KeyHolder, nobody_types_in_fuyu},
};

fn activate_self(app: &NSApplication) {
    let _: () = unsafe { msg_send![app, activateIgnoringOtherApps: true] };
}

struct Outside {
    process: Rc<Cell<Option<isize>>>,
    _watch: Watch,
}

thread_local! {
    static OUTSIDE: RefCell<Option<Outside>> = const { RefCell::new(None) };
}

impl Outside {
    fn follow() -> Self {
        let process = Rc::new(Cell::new(external_front()));
        let latest = Rc::clone(&process);
        let center = NSWorkspace::sharedWorkspace().notificationCenter();
        let watch = Watch::on(&center, unsafe { NSWorkspaceDidActivateApplicationNotification }, None, move || {
            if let Some(front) = external_front() {
                latest.set(Some(front));
            }
        });
        Self { process, _watch: watch }
    }
}

fn key_holder(app: &NSApplication) -> KeyHolder {
    match app.keyWindow() {
        None => KeyHolder::Nobody,
        Some(key) if key.downcast_ref::<NSPanel>().is_some() => KeyHolder::Panel,
        Some(_) => KeyHolder::Window,
    }
}

fn leave(app: &NSApplication, before_closing: KeyHolder, outside: Option<isize>) {
    let shows_in_dock = app.activationPolicy() != NSApplicationActivationPolicy::Accessory;
    if shows_in_dock || !app.isActive() || !nobody_types_in_fuyu(before_closing, key_holder(app)) {
        return;
    }
    let target = outside.and_then(|pid| i32::try_from(pid).ok()).and_then(NSRunningApplication::runningApplicationWithProcessIdentifier);
    match target.filter(|target| may_get_it_back(!target.isTerminated(), !target.isHidden(), false)) {
        Some(target) => hand_over(app, &target),
        None => app.deactivate(),
    }
}

pub fn in_dock(on: bool) {
    let Some(marker) = MainThreadMarker::new() else { return };
    let app = NSApplication::sharedApplication(marker);
    if on {
        OUTSIDE.with_borrow_mut(|outside| {
            outside.get_or_insert_with(Outside::follow);
        });
        app.setActivationPolicy(NSApplicationActivationPolicy::Regular);
        return;
    }
    let outside = OUTSIDE.take().and_then(|outside| outside.process.get());
    let before_closing = key_holder(&app);
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    let block = RcBlock::new(move || {
        if let Some(marker) = MainThreadMarker::new() {
            leave(&NSApplication::sharedApplication(marker), before_closing, outside);
        }
    });
    unsafe { NSOperationQueue::mainQueue().addOperationWithBlock(&block) };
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
