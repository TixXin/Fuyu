use block2::RcBlock;
use objc2::{
    MainThreadMarker, msg_send,
    rc::{Retained, Weak},
    runtime::AnyObject,
    sel,
};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationOptions, NSFloatingWindowLevel, NSMainMenuWindowLevel, NSPanel, NSRunningApplication, NSView, NSWindow,
    NSWindowAnimationBehavior, NSWindowCollectionBehavior, NSWindowStyleMask,
};
use objc2_foundation::{NSOperationQueue, NSPoint, NSRect, NSSize};

use super::space;
use crate::{
    panel::Kind,
    rules::{
        focus::Reason,
        mac::{FocusContext, FocusReturn, plan_focus_return, to_cocoa_rect},
    },
    screen::Pixels,
};

const ABOVE_THE_MENU_BAR: isize = 3;
const WITH_A_TITLE_BAR: NSWindowStyleMask = NSWindowStyleMask::Titled
    .union(NSWindowStyleMask::Closable)
    .union(NSWindowStyleMask::Miniaturizable)
    .union(NSWindowStyleMask::Resizable);

pub(super) fn level_of(kind: Kind) -> isize {
    match kind {
        Kind::Island => NSMainMenuWindowLevel + ABOVE_THE_MENU_BAR,
        Kind::Popup => NSMainMenuWindowLevel + ABOVE_THE_MENU_BAR + 1,
        Kind::Pin | Kind::Taskbar => NSFloatingWindowLevel,
    }
}

pub(super) fn dress(window: &NSWindow, view: &NSView, kind: Kind) {
    window.setLevel(level_of(kind));
    window.setCollectionBehavior(
        NSWindowCollectionBehavior::CanJoinAllSpaces
            | NSWindowCollectionBehavior::Stationary
            | NSWindowCollectionBehavior::FullScreenAuxiliary
            | NSWindowCollectionBehavior::IgnoresCycle,
    );
    if let Some(panel) = window.downcast_ref::<NSPanel>() {
        panel.setBecomesKeyOnlyIfNeeded(kind.is_quiet());
        let _ = window.makeFirstResponder(Some(view));
    }
    window.setAnimationBehavior(NSWindowAnimationBehavior::None);
    window.setHasShadow(false);
    window.setHidesOnDeactivate(false);
    window.setAcceptsMouseMovedEvents(true);
    if kind == Kind::Island {
        window.setIgnoresMouseEvents(true);
    }
    if matches!(kind, Kind::Island | Kind::Popup) {
        let _ = space::allow_background_cursor();
    }
}

pub(super) fn take_off_the_title_bar(window: &NSWindow, view: &NSView) {
    let mask = window.styleMask();
    let bare = mask.difference(WITH_A_TITLE_BAR) | NSWindowStyleMask::NonactivatingPanel;
    if window.downcast_ref::<NSPanel>().is_some() && mask != bare {
        window.setStyleMask(bare);
        let _ = window.makeFirstResponder(Some(view));
    }
}

pub(super) fn ensure_first_responder(window: &NSWindow, view: &NSView) {
    let missing = match window.firstResponder() {
        None => true,
        Some(responder) => {
            let one: &AnyObject = responder.as_ref();
            let other: &AnyObject = window.as_ref();
            std::ptr::eq(one, other)
        }
    };
    if missing {
        let _ = window.makeFirstResponder(Some(view));
    }
}

pub(super) fn place_frame(window: &NSWindow, area: Pixels, ground: f64) {
    let (x, y, width, height) = to_cocoa_rect(area, ground);
    window.setFrame_display(NSRect::new(NSPoint::new(x, y), NSSize::new(width, height)), true);
}

pub(super) fn external_front() -> Option<isize> {
    let pid = super::front::process()?;
    (u32::try_from(pid).ok() != Some(std::process::id())).then_some(pid as isize)
}

pub(super) struct Previous {
    pub(super) process: Option<isize>,
    pub(super) window: Option<Weak<NSWindow>>,
}

pub(super) fn own_key_window(window: &NSWindow, marker: MainThreadMarker) -> Option<Weak<NSWindow>> {
    let app = NSApplication::sharedApplication(marker);
    let key = app.keyWindow().filter(|key| app.isActive() && !std::ptr::eq(&**key, window))?;
    Some(Weak::from_retained(&key))
}

fn may_type_again(window: &NSWindow) -> bool {
    window.isVisible() && window.canBecomeKeyWindow()
}

fn type_again_in(window: Retained<NSWindow>) {
    let block = RcBlock::new(move || {
        if may_type_again(&window) {
            window.makeKeyWindow();
        }
    });
    unsafe { NSOperationQueue::mainQueue().addOperationWithBlock(&block) };
}

pub(super) fn hand_over(app: &NSApplication, target: &NSRunningApplication) {
    let yields: bool = unsafe { msg_send![app, respondsToSelector: sel!(yieldActivationToApplication:)] };
    if yields {
        let _: () = unsafe { msg_send![app, yieldActivationToApplication: target] };
    }
    let _ = target.activateWithOptions(NSApplicationActivationOptions::empty());
}

pub(super) fn give_back(window: &NSWindow, marker: MainThreadMarker, still_holds_asked: bool, why: Reason, previous: Previous) {
    let app = NSApplication::sharedApplication(marker);
    let is_key = window.isKeyWindow();
    let other_fuyu_key = app.keyWindow().is_some_and(|key| !std::ptr::eq(&*key, window));
    let front_pid = external_front();
    let target_pid = previous.process.or(front_pid);
    let own_window = previous.window.and_then(|own| own.load()).filter(|own| may_type_again(own));
    let target = target_pid
        .and_then(|pid| i32::try_from(pid).ok())
        .and_then(NSRunningApplication::runningApplicationWithProcessIdentifier);
    let (target_alive, target_visible) = target.as_ref().map_or((false, false), |running| (!running.isTerminated(), !running.isHidden()));
    let plan = plan_focus_return(FocusContext {
        is_key,
        app_active: app.isActive(),
        other_fuyu_key,
        own_window_waits: own_window.is_some(),
        still_holds_asked,
        why,
        front_pid,
        target_pid,
        target_alive,
        target_visible,
    });
    match plan {
        FocusReturn::Keep => {}
        FocusReturn::ResignOnly => window.resignKeyWindow(),
        FocusReturn::OwnWindow => {
            if let Some(own) = own_window {
                type_again_in(own);
            }
        }
        FocusReturn::DeactivateSelf { resign } => {
            if resign {
                window.resignKeyWindow();
            }
            app.deactivate();
        }
        FocusReturn::Activate { pid, resign } => {
            if resign {
                window.resignKeyWindow();
            }
            if let Some(target) = target.or_else(|| NSRunningApplication::runningApplicationWithProcessIdentifier(pid)) {
                hand_over(&app, &target);
            }
        }
    }
}
