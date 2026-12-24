use std::{cell::RefCell, collections::HashMap, rc::Rc, time::Duration};

use gpui::{App, FocusHandle, Global, KeyContext, Keystroke, Modifiers, SharedString, Subscription, WeakEntity, Window, WindowId};

use crate::{button::Pressing, control::clock};

pub(crate) const TYPING: &str = "Typing";
const EDITING: [&str; 13] = ["a", "c", "v", "x", "y", "z", "left", "right", "up", "down", "home", "end", "backspace"];
const MOVING: [&str; 10] = ["enter", "space", "tab", "escape", "left", "right", "up", "down", "home", "end"];
const STUCK: Duration = Duration::from_millis(1200);

pub(crate) type Composing = Rc<dyn Fn(&Window, &App) -> Option<bool>>;
pub(crate) type Catch = Rc<dyn Fn(&Keystroke, &mut Window, &mut App) -> bool>;
pub(crate) type Shortcut = (SharedString, Keystroke);

#[derive(Default)]
struct Room {
    floor: Option<FocusHandle>,
    buttons: Vec<WeakEntity<Pressing>>,
    inputs: Vec<Composing>,
    held: Option<(Keystroke, Duration)>,
    catch: Option<Catch>,
}

struct Shortcuts {
    rooms: Rc<RefCell<HashMap<WindowId, Room>>>,
    _heard: [Subscription; 2],
}

impl Global for Shortcuts {}

pub(crate) fn install(cx: &mut App) {
    if cx.has_global::<Shortcuts>() {
        return;
    }
    let heard = cx.intercept_keystrokes(|event, window, cx| {
        if hear(&event.keystroke, &event.context_stack, window, cx) {
            cx.stop_propagation();
        }
    });
    let rooms: Rc<RefCell<HashMap<WindowId, Room>>> = Rc::default();
    let left = Rc::clone(&rooms);
    let closed = cx.on_window_closed(move |_, window| {
        left.borrow_mut().remove(&window);
    });
    cx.set_global(Shortcuts { rooms, _heard: [heard, closed] });
}

fn within<R>(window: &Window, cx: &App, work: impl FnOnce(&mut Room) -> R) -> Option<R> {
    let rooms = Rc::clone(&cx.try_global::<Shortcuts>()?.rooms);
    let mut rooms = rooms.borrow_mut();
    Some(work(rooms.entry(window.window_handle().window_id()).or_default()))
}

pub(crate) fn floor(handle: &FocusHandle, window: &Window, cx: &App) {
    within(window, cx, |room| room.floor = Some(handle.clone()));
}

pub(crate) fn on_floor(window: &Window, cx: &App) -> bool {
    let floor = within(window, cx, |room| room.floor.clone()).flatten();
    window.focused(cx).is_none_or(|focused| floor.is_some_and(|floor| floor == focused))
}

pub(crate) fn button(state: WeakEntity<Pressing>, window: &Window, cx: &App) {
    within(window, cx, |room| {
        room.buttons.retain(|kept| kept.entity_id() != state.entity_id() && kept.upgrade().is_some());
        room.buttons.push(state);
    });
}

pub(crate) fn input(composing: Composing, window: &Window, cx: &App) {
    within(window, cx, |room| room.inputs.push(composing));
}

pub(crate) fn catch(catch: Option<Catch>, window: &Window, cx: &App) {
    within(window, cx, |room| room.catch = catch);
}

pub(crate) fn lifted(window: &Window, cx: &App) {
    within(window, cx, |room| room.held = None);
}

pub(crate) fn read(keys: &str) -> Option<Keystroke> {
    let mut modifiers = Modifiers::default();
    let mut key = None;
    for part in keys.split('+').map(|part| part.trim().to_ascii_lowercase()).filter(|part| !part.is_empty()) {
        match part.as_str() {
            "mod" | "ctrl" | "cmd" if cfg!(target_os = "macos") => modifiers.platform = true,
            "mod" | "ctrl" | "cmd" | "control" => modifiers.control = true,
            "meta" | "win" => modifiers.platform = true,
            "alt" | "option" => modifiers.alt = true,
            "shift" => modifiers.shift = true,
            _ if key.is_some() => return None,
            _ => {
                key = Some(match part.as_str() {
                    "return" => "enter".to_owned(),
                    "esc" => "escape".to_owned(),
                    "del" => "delete".to_owned(),
                    _ => part,
                });
            }
        }
    }
    Some(Keystroke { modifiers, key: key?, ..Keystroke::default() })
}

pub(crate) fn same(wanted: &Keystroke, pressed: &Keystroke) -> bool {
    wanted.modifiers == pressed.modifiers && wanted.key.eq_ignore_ascii_case(&pressed.key)
}

fn belongs_elsewhere(pressed: &Keystroke, contexts: &[KeyContext], on_floor: bool) -> bool {
    let typing = contexts.iter().any(|context| context.contains("Input") || context.contains(TYPING));
    let bare = !(pressed.modifiers.control || pressed.modifiers.alt || pressed.modifiers.platform);
    let key = pressed.key.as_str();
    let function = key.len() > 1 && key.starts_with('f') && key[1..].chars().all(|digit| digit.is_ascii_digit());
    if typing {
        return if bare { !function } else { EDITING.contains(&key) };
    }
    bare && !on_floor && MOVING.contains(&key)
}

fn hear(pressed: &Keystroke, contexts: &[KeyContext], window: &mut Window, cx: &mut App) -> bool {
    if let Some(catch) = within(window, cx, |room| room.catch.clone()).flatten() && catch(pressed, window, cx) {
        return true;
    }
    let Some((floor, buttons, inputs)) = within(window, cx, |room| {
        room.buttons.retain(|kept| kept.upgrade().is_some());
        (room.floor.clone(), room.buttons.clone(), room.inputs.clone())
    }) else {
        return false;
    };
    let mut meant = buttons.iter().filter_map(WeakEntity::upgrade).filter(|state| state.read(cx).shortcut.as_ref().is_some_and(|(_, keys)| same(keys, pressed)));
    let (Some(one), None) = (meant.next(), meant.next()) else {
        return false;
    };
    let on_floor = floor.is_none_or(|floor| floor.is_focused(window)) || window.focused(cx).is_none();
    let (mut there, mut composing) = (Vec::new(), false);
    for input in inputs {
        if let Some(busy) = input(window, cx) {
            composing |= busy;
            there.push(input);
        }
    }
    within(window, cx, |room| room.inputs = there);
    if belongs_elsewhere(pressed, contexts, on_floor) || composing {
        return false;
    }
    let now = clock(cx);
    let held = within(window, cx, |room| {
        let held = room.held.as_ref().is_some_and(|(keys, at)| same(keys, pressed) && now.saturating_sub(*at) < STUCK);
        room.held = Some((pressed.clone(), now));
        held
    });
    if held != Some(true) && let Some(press) = one.read(cx).press.clone() {
        press(window, cx);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shortcut_is_read_into_keys() {
        let keys = read("Ctrl+Shift+Enter").expect("it has a key");
        assert_eq!(keys.key, "enter");
        assert!(keys.modifiers.shift && (keys.modifiers.control || keys.modifiers.platform));
        assert_eq!(read("Esc").map(|keys| keys.key), Some("escape".to_owned()));
        assert!(read("Ctrl").is_none());
        assert!(read("A+B").is_none());
        assert!(read("").is_none());
    }
}
