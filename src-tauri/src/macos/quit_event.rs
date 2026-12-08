use objc2::MainThreadMarker;
use objc2_app_kit::{NSApplication, NSEventModifierFlags, NSEventType};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum QuitTrigger {
    Keyboard { repeat: bool },
    MenuClick,
}

fn classify(kind: NSEventType, flags: NSEventModifierFlags, repeat: bool) -> QuitTrigger {
    if kind == NSEventType::KeyDown && flags.contains(NSEventModifierFlags::Command) {
        QuitTrigger::Keyboard { repeat }
    } else {
        QuitTrigger::MenuClick
    }
}

pub(crate) fn current_trigger() -> QuitTrigger {
    let Some(mtm) = MainThreadMarker::new() else {
        return QuitTrigger::MenuClick;
    };
    let app = NSApplication::sharedApplication(mtm);
    let Some(event) = app.currentEvent() else {
        return QuitTrigger::MenuClick;
    };
    let kind = event.r#type();
    let flags = event.modifierFlags();
    let repeat = if kind == NSEventType::KeyDown {
        event.isARepeat()
    } else {
        false
    };
    classify(kind, flags, repeat)
}

#[cfg(test)]
mod tests {
    use super::{classify, QuitTrigger};
    use objc2_app_kit::{NSEventModifierFlags, NSEventType};

    #[test]
    fn distinguishes_command_keydown_from_mouse_and_plain_menu_activation() {
        assert_eq!(
            classify(NSEventType::KeyDown, NSEventModifierFlags::Command, false),
            QuitTrigger::Keyboard { repeat: false }
        );
        assert_eq!(
            classify(NSEventType::KeyDown, NSEventModifierFlags::Command, true),
            QuitTrigger::Keyboard { repeat: true }
        );
        assert_eq!(
            classify(NSEventType::KeyDown, NSEventModifierFlags::empty(), false),
            QuitTrigger::MenuClick
        );
        assert_eq!(
            classify(NSEventType::LeftMouseUp, NSEventModifierFlags::Command, false),
            QuitTrigger::MenuClick
        );
    }
}
