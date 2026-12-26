use std::{ptr::NonNull, sync::Arc};

use app_system_base::subscription::Subscription;
use block2::RcBlock;
use objc2::{
    rc::{Retained, autoreleasepool},
    runtime::ProtocolObject,
};
use objc2_app_kit::{
    NSWorkspace, NSWorkspaceScreensDidSleepNotification, NSWorkspaceScreensDidWakeNotification,
};
use objc2_foundation::{NSNotification, NSNotificationName, NSObjectProtocol};

use super::Report;

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGMainDisplayID() -> u32;
    fn CGDisplayIsAsleep(display: u32) -> u32;
}

fn awake() -> bool {
    unsafe { CGDisplayIsAsleep(CGMainDisplayID()) == 0 }
}

fn hear(name: &NSNotificationName, awake: bool, told: Arc<Report>) -> Subscription {
    let block = RcBlock::new(move |_: NonNull<NSNotification>| told(awake));
    let center = NSWorkspace::sharedWorkspace().notificationCenter();
    let token = unsafe {
        center.addObserverForName_object_queue_usingBlock(Some(name), None, None, &block)
    };
    let token = Token(token);
    Subscription::new(move || autoreleasepool(|_| token.forget()))
}

struct Token(Retained<ProtocolObject<dyn NSObjectProtocol>>);

unsafe impl Send for Token {}

impl Token {
    fn forget(self) {
        let center = NSWorkspace::sharedWorkspace().notificationCenter();
        unsafe { center.removeObserver((*self.0).as_ref()) };
    }
}

pub(super) fn watch(report: Report) -> Subscription {
    let told = Arc::new(report);
    if !awake() {
        told(false);
    }
    autoreleasepool(|_| {
        let slept = hear(
            unsafe { NSWorkspaceScreensDidSleepNotification },
            false,
            Arc::clone(&told),
        );
        let woke = hear(unsafe { NSWorkspaceScreensDidWakeNotification }, true, told);
        Subscription::new(move || drop((slept, woke)))
    })
}
