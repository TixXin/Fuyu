use super::layout::Step;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Held {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct KeyPress<'a> {
    pub key: &'a str,
    pub held: Held,
    pub repeat: bool,
    pub composing: bool,
    pub handled: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyAction {
    Turn(Step),
    Collapse,
    Open,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Focus {
    #[default]
    Nothing,
    EmptyText,
    FilledText,
    ValueField,
    ArrowOwner,
    Pressable,
}

pub fn action(press: &KeyPress<'_>, expanded: bool, focus: Focus) -> Option<KeyAction> {
    let held = press.held;
    if press.handled || press.repeat || press.composing || held.alt || held.ctrl || held.win {
        return None;
    }
    let action = match (press.key, expanded) {
        ("tab", true) if held.shift => KeyAction::Turn(Step::Back),
        ("tab", true) => KeyAction::Turn(Step::Forward),
        _ if held.shift => return None,
        ("left", true) => KeyAction::Turn(Step::Back),
        ("right", true) => KeyAction::Turn(Step::Forward),
        ("up", true) => KeyAction::Collapse,
        ("down" | "enter", false) => KeyAction::Open,
        _ => return None,
    };
    let allowed = match focus {
        Focus::Nothing => true,
        Focus::FilledText | Focus::ValueField => false,
        Focus::EmptyText => action != KeyAction::Open,
        Focus::ArrowOwner => press.key == "tab" || action == KeyAction::Open,
        Focus::Pressable => action != KeyAction::Open || press.key != "enter",
    };
    allowed.then_some(action)
}

pub fn escape_closes(press: &KeyPress<'_>, overlay_open: bool) -> bool {
    press.key == "escape" && !press.handled && !press.composing && !overlay_open
}
