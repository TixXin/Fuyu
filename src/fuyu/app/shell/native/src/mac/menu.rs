use objc2::{
    MainThreadMarker, msg_send,
    rc::{Retained, Weak},
    runtime::AnyObject,
};
use objc2_app_kit::{NSAboutPanelOptionApplicationName, NSAboutPanelOptionApplicationVersion, NSApplication, NSEventModifierFlags, NSEventType, NSWindowStyleMask};
use objc2_foundation::{NSDictionary, NSString};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trigger {
    Key { repeat: bool },
    Click,
}

fn read(kind: NSEventType, held: NSEventModifierFlags, repeat: impl FnOnce() -> bool) -> Trigger {
    if kind == NSEventType::KeyDown && held.contains(NSEventModifierFlags::Command) { Trigger::Key { repeat: repeat() } } else { Trigger::Click }
}

#[must_use]
pub fn trigger() -> Trigger {
    let event = MainThreadMarker::new().and_then(|marker| NSApplication::sharedApplication(marker).currentEvent());
    event.map_or(Trigger::Click, |event| read(event.r#type(), event.modifierFlags(), || event.isARepeat()))
}

pub fn list_windows_in_the_last_one() {
    let Some(marker) = MainThreadMarker::new() else { return };
    let app = NSApplication::sharedApplication(marker);
    unsafe {
        let bar: Option<Retained<AnyObject>> = msg_send![&*app, mainMenu];
        let items: Option<Retained<AnyObject>> = bar.and_then(|bar| msg_send![&*bar, itemArray]);
        let last: Option<Retained<AnyObject>> = items.and_then(|items| msg_send![&*items, lastObject]);
        let menu: Option<Retained<AnyObject>> = last.and_then(|last| msg_send![&*last, submenu]);
        if let Some(menu) = menu {
            let _: () = msg_send![&*app, setWindowsMenu: &*menu];
        }
    }
}

pub fn about(name: &str, version: &str) {
    let Some(marker) = MainThreadMarker::new() else { return };
    let (name, version) = (NSString::from_str(name), NSString::from_str(version));
    unsafe {
        let keys = [NSAboutPanelOptionApplicationName, NSAboutPanelOptionApplicationVersion];
        let told: Retained<NSDictionary<NSString, AnyObject>> = NSDictionary::from_slices(&keys, &[name.as_ref(), version.as_ref()]);
        NSApplication::sharedApplication(marker).orderFrontStandardAboutPanelWithOptions(&told);
    }
}

pub fn close_typed_in() -> Option<Box<dyn FnOnce()>> {
    let window = NSApplication::sharedApplication(MainThreadMarker::new()?).keyWindow()?;
    if !window.styleMask().contains(NSWindowStyleMask::Closable) {
        return None;
    }
    let window = Weak::from_retained(&window);
    Some(Box::new(move || {
        if let Some(window) = window.load() {
            window.performClose(None);
        }
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_with_command_is_told_from_a_click_and_from_return_in_an_open_menu() {
        let command = NSEventModifierFlags::Command;
        let press = |kind, held, repeat| read(kind, held, || repeat);
        assert_eq!(press(NSEventType::KeyDown, command, false), Trigger::Key { repeat: false });
        assert_eq!(press(NSEventType::KeyDown, command, true), Trigger::Key { repeat: true });
        assert_eq!(press(NSEventType::KeyDown, NSEventModifierFlags::empty(), false), Trigger::Click);
        assert_eq!(read(NSEventType::LeftMouseUp, command, || panic!("only a key repeats")), Trigger::Click);
    }
}
