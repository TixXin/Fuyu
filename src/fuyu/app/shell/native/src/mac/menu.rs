use objc2::{MainThreadMarker, msg_send, rc::Retained, runtime::AnyObject, sel};
use objc2_app_kit::{NSAboutPanelOptionApplicationName, NSAboutPanelOptionApplicationVersion, NSApplication, NSEventModifierFlags, NSEventType};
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

fn last_menu(app: &NSApplication) -> Option<Retained<AnyObject>> {
    unsafe {
        let bar: Option<Retained<AnyObject>> = msg_send![app, mainMenu];
        let items: Option<Retained<AnyObject>> = bar.and_then(|bar| msg_send![&*bar, itemArray]);
        let last: Option<Retained<AnyObject>> = items.and_then(|items| msg_send![&*items, lastObject]);
        last.and_then(|last| msg_send![&*last, submenu])
    }
}

pub fn list_windows_in_the_last_one() {
    let Some(marker) = MainThreadMarker::new() else { return };
    let app = NSApplication::sharedApplication(marker);
    if let Some(menu) = last_menu(&app) {
        let _: () = unsafe { msg_send![&*app, setWindowsMenu: &*menu] };
    }
}

pub fn let_the_system_close(title: &str) {
    let Some(marker) = MainThreadMarker::new() else { return };
    let title = NSString::from_str(title);
    unsafe {
        let item: Option<Retained<AnyObject>> = last_menu(&NSApplication::sharedApplication(marker)).and_then(|menu| msg_send![&*menu, itemWithTitle: &*title]);
        if let Some(item) = item {
            let _: () = msg_send![&*item, setTarget: None::<&AnyObject>];
            let _: () = msg_send![&*item, setAction: sel!(performClose:)];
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
