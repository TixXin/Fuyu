use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use objc2::{AnyThread, MainThreadMarker, msg_send, rc::{Retained, Weak}};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSImage, NSRunningApplication, NSView, NSWorkspace, NSWorkspaceDidActivateApplicationNotification,
};
use objc2_foundation::{NSBundle, NSData};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use tray_icon::menu::{ContextMenu, Menu};

use super::{
    keyboard::{Keyboard, key_holder},
    order::{self, draw_in_srgb, external_front, hand_over},
    signals::Watch,
};
use crate::rules::{
    focus::may_get_it_back,
    mac::{KeyHolder, nobody_types_in_fuyu},
};

pub(super) fn activate_self(app: &NSApplication) {
    let _: () = unsafe { msg_send![app, activateIgnoringOtherApps: true] };
}

#[derive(Clone, Copy)]
struct Dock {
    settings: bool,
    normal_windows: usize,
}

struct Outside {
    process: Rc<Cell<Option<isize>>>,
    _watch: Watch,
}

thread_local! {
    static DOCK: Cell<Dock> = const { Cell::new(Dock { settings: false, normal_windows: 0 }) };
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

fn wear_icon_without_bundle(app: &NSApplication) {
    if NSBundle::mainBundle().bundlePath().to_string().ends_with(".app") {
        return;
    }
    let data = NSData::with_bytes(include_bytes!("../../../../fuyu/icons/icon.icns"));
    if let Some(icon) = NSImage::initWithData(NSImage::alloc(), &data) {
        unsafe { app.setApplicationIconImage(Some(&icon)) };
    }
}

pub(super) fn outside_process() -> Option<isize> {
    OUTSIDE.with_borrow(|outside| outside.as_ref().and_then(|outside| outside.process.get()))
}

fn apply_dock(on: bool) {
    let Some(marker) = MainThreadMarker::new() else { return };
    let app = NSApplication::sharedApplication(marker);
    let keyboard = Keyboard::follow(marker);
    if on {
        OUTSIDE.with_borrow_mut(|outside| {
            outside.get_or_insert_with(Outside::follow);
        });
        keyboard.stay();
        app.setActivationPolicy(NSApplicationActivationPolicy::Regular);
        wear_icon_without_bundle(&app);
        return;
    }
    let outside = OUTSIDE.take().and_then(|outside| outside.process.get());
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    keyboard.leave_when_closed(move |before_closing| leave(&app, before_closing, outside));
}

pub fn in_dock(on: bool) {
    let mut dock = DOCK.get();
    dock.settings = on;
    DOCK.set(dock);
    if on || dock.normal_windows == 0 {
        apply_dock(on);
    }
}

pub(super) fn normal_in_dock(on: bool) {
    let mut dock = DOCK.get();
    dock.normal_windows = if on {
        dock.normal_windows.saturating_add(1)
    } else {
        dock.normal_windows.saturating_sub(1)
    };
    DOCK.set(dock);
    if on || (!dock.settings && dock.normal_windows == 0) {
        apply_dock(on);
    }
}

pub fn give_back_canvases(window: &impl HasWindowHandle) {
    let Ok(RawWindowHandle::AppKit(handle)) = window.window_handle().map(|handle| handle.as_raw()) else { return };
    if MainThreadMarker::new().is_some() {
        order::give_back_canvases(unsafe { handle.ns_view.cast::<NSView>().as_ref() });
    }
}

pub fn to_front(window: &impl HasWindowHandle) -> Option<Box<dyn FnOnce()>> {
    let _ = MainThreadMarker::new()?;
    let RawWindowHandle::AppKit(handle) = window.window_handle().ok()?.as_raw() else { return None };
    let view = unsafe { handle.ns_view.cast::<NSView>().as_ref() };
    draw_in_srgb(view);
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
        Keyboard::follow(marker).taken_by(&window);
    }))
}

pub fn pop_up_menu(menu: Menu, window: &impl HasWindowHandle) -> Option<Box<dyn FnOnce() -> bool>> {
    let RawWindowHandle::AppKit(handle) = window.window_handle().ok()?.as_raw() else { return None };
    let view = unsafe { Retained::retain(handle.ns_view.cast::<NSView>().as_ptr()) }?;
    Some(Box::new(move || unsafe { menu.show_context_menu_for_nsview(Retained::as_ptr(&view).cast(), None) }))
}
