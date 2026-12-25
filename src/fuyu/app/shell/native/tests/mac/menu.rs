use std::cell::RefCell;

use app_shell_native::{
    Kind,
    menu::{Trigger, about, close_typed_in, list_windows_in_the_last_one, trigger},
};
use objc2::{class, msg_send, rc::Retained, runtime::AnyObject};
use objc2_app_kit::{NSApplication, NSEvent, NSEventMask, NSEventModifierFlags, NSEventType};
use objc2_foundation::{NSDate, NSDictionary, NSPoint, NSString};

use super::{
    keyboard::{application, settings_in_front, shown, types_in_nothing},
    settle,
};

thread_local! {
    static ABOUT: RefCell<Vec<(String, String)>> = const { RefCell::new(Vec::new()) };
}

pub(super) fn heard_about(told: &NSDictionary<NSString, AnyObject>) {
    let read = |key: &str| told.objectForKey(&NSString::from_str(key)).and_then(|value| value.downcast::<NSString>().ok()).map_or_else(String::new, |value| value.to_string());
    ABOUT.with_borrow_mut(|heard| heard.push((read("ApplicationName"), read("ApplicationVersion"))));
}

fn next_from_the_queue(app: &NSApplication, held: NSEventModifierFlags, repeat: bool) -> Trigger {
    let key = NSString::from_str("q");
    let event = NSEvent::keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode(
        NSEventType::KeyDown,
        NSPoint::new(0.0, 0.0),
        held,
        0.0,
        0,
        None,
        &key,
        &key,
        repeat,
        12,
    );
    app.postEvent_atStart(&event.expect("it is a key"), false);
    let soon = NSDate::dateWithTimeIntervalSinceNow(1.0);
    let come = app.nextEventMatchingMask_untilDate_inMode_dequeue(NSEventMask::KeyDown, Some(&soon), &NSString::from_str("kCFRunLoopDefaultMode"), true);
    assert!(come.is_some(), "nobody else reads this queue");
    trigger()
}

pub(super) fn a_key_on_its_way_is_told_from_everything_else() {
    let app = application();
    let command = NSEventModifierFlags::Command;
    assert_eq!(next_from_the_queue(&app, command, false), Trigger::Key { repeat: false });
    assert_eq!(next_from_the_queue(&app, command, true), Trigger::Key { repeat: true });
    assert_eq!(next_from_the_queue(&app, NSEventModifierFlags::empty(), false), Trigger::Click);
}

pub(super) fn only_a_window_with_a_close_button_can_be_closed_from_the_menu() {
    let window = settings_in_front();
    let close = close_typed_in().expect("it has a close button");
    assert!(window.isVisible());
    close();
    settle();
    assert!(!window.isVisible());

    let island = shown(Kind::Island);
    island.window.makeKeyWindow();
    assert!(close_typed_in().is_none(), "the island stays");
    island.window.orderOut(None);
    types_in_nothing();
    assert!(close_typed_in().is_none());
}

pub(super) fn the_system_panel_about_fuyu_gets_its_name_and_version() {
    about("浮屿", "4.0.0");
    assert_eq!(ABOUT.take(), [("浮屿".to_owned(), "4.0.0".to_owned())]);
}

pub(super) fn the_last_menu_lists_the_windows_in_any_language() {
    let app = application();
    list_windows_in_the_last_one();
    let last: Retained<AnyObject> = unsafe {
        let bar: Retained<AnyObject> = msg_send![class!(NSMenu), new];
        let mut last = None;
        for _ in 0..2 {
            let (item, menu): (Retained<AnyObject>, Retained<AnyObject>) = (msg_send![class!(NSMenuItem), new], msg_send![class!(NSMenu), new]);
            let _: () = msg_send![&*item, setSubmenu: &*menu];
            let _: () = msg_send![&*bar, addItem: &*item];
            last = Some(menu);
        }
        let _: () = msg_send![&*app, setMainMenu: &*bar];
        last.expect("there are two")
    };
    list_windows_in_the_last_one();
    let listed: Option<Retained<AnyObject>> = unsafe { msg_send![&*app, windowsMenu] };
    assert!(listed.is_some_and(|listed| std::ptr::eq(&*listed, &*last)));
}
