use objc2::MainThreadMarker;
use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy};
use raw_window_handle::HasWindowHandle;

pub fn in_dock(on: bool) {
    let Some(marker) = MainThreadMarker::new() else { return };
    let policy = if on { NSApplicationActivationPolicy::Regular } else { NSApplicationActivationPolicy::Accessory };
    NSApplication::sharedApplication(marker).setActivationPolicy(policy);
}

pub fn to_front(_: &impl HasWindowHandle) -> Option<Box<dyn FnOnce()>> {
    None
}
