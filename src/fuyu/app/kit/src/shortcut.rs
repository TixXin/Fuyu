use std::{cell::RefCell, collections::HashMap, rc::Rc, time::Duration};

use gpui_base::input::{InputBaseState, InputModeKind};
use gpui::{App, Context, Entity, EntityId, FocusHandle, Focusable, Global, KeyContext, KeyDownEvent, Keystroke, Modifiers, SharedString, Subscription, WeakEntity, Window, WindowId};

use crate::{button::Pressing, control::clock};

pub(crate) const TYPING: &str = "Typing";
pub(crate) const PICKING: &str = "Picking";
const EDITING: [&str; 13] = ["a", "c", "v", "x", "y", "z", "left", "right", "up", "down", "home", "end", "backspace"];
const MOVING: [&str; 10] = ["enter", "space", "tab", "escape", "left", "right", "up", "down", "home", "end"];
const STUCK: Duration = Duration::from_millis(1200);

type Editing = Box<dyn Fn(&Window, &App) -> Option<EditorFocus>>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditorFocus {
    Floor,
    Control,
    Empty,
    Filled,
    Arrows,
    Composing,
}

pub(crate) type Catch = Rc<dyn Fn(&Keystroke, &mut Window, &mut App) -> bool>;
pub(crate) type Shortcut = (SharedString, Keystroke);

#[derive(Default)]
struct Room {
    floor: Option<FocusHandle>,
    buttons: Vec<WeakEntity<Pressing>>,
    asking: Vec<WeakEntity<Pressing>>,
    escape_held: bool,
    inputs: HashMap<EntityId, Editing>,
    held: Option<(Keystroke, Duration)>,
    catch: Option<(EntityId, Catch)>,
    measuring: bool,
}

impl Room {
    fn latest(&mut self, cx: &App) -> Option<Entity<Pressing>> {
        while let Some(last) = self.asking.last() {
            if let Some(button) = last.upgrade().filter(|button| button.read(cx).asking()) {
                return Some(button);
            }
            self.asking.pop();
        }
        None
    }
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

fn remember(list: &mut Vec<WeakEntity<Pressing>>, state: WeakEntity<Pressing>) {
    list.retain(|kept| kept.entity_id() != state.entity_id() && kept.upgrade().is_some());
    list.push(state);
}

pub(crate) fn button(state: WeakEntity<Pressing>, window: &Window, cx: &App) {
    within(window, cx, |room| remember(&mut room.buttons, state));
}

pub(crate) fn asked(state: WeakEntity<Pressing>, window: &Window, cx: &App) {
    within(window, cx, |room| remember(&mut room.asking, state));
}

fn bare_escape(key: &Keystroke) -> bool {
    key.key == "escape" && !key.modifiers.modified()
}

pub(crate) fn cancel_confirmation(event: &KeyDownEvent, window: &mut Window, cx: &mut App) {
    if !bare_escape(&event.keystroke) || window.default_prevented() || cx.has_active_drag() || crate::DragOut::is_on(cx) {
        return;
    }
    let Some((held, latest)) = within(window, cx, |room| (room.escape_held, room.latest(cx))) else {
        return;
    };
    if held || event.is_held && latest.is_some() {
        cx.stop_propagation();
    } else if let Some(button) = latest && editor_focus(window, cx) != EditorFocus::Composing {
        within(window, cx, |room| {
            room.asking.pop();
            room.escape_held = true;
        });
        button.update(cx, Pressing::cancel);
        cx.stop_propagation();
    }
}

pub(crate) fn release_escape(window: &Window, cx: &App) {
    within(window, cx, |room| room.escape_held = false);
}

pub(crate) fn is_measuring(window: &Window, cx: &App) -> bool {
    within(window, cx, |room| room.measuring).unwrap_or(false)
}

pub fn measuring<R>(window: &mut Window, cx: &mut App, work: impl FnOnce(&mut Window, &mut App) -> R) -> R {
    let previous = within(window, cx, |room| {
        std::mem::replace(&mut room.measuring, true)
    });
    let made = work(window, cx);
    within(window, cx, |room| room.measuring = previous.unwrap_or(false));
    made
}

pub(crate) fn input<M: InputModeKind>(state: &InputBaseState<M>, arrows: bool, window: &Window, cx: &mut Context<InputBaseState<M>>) {
    let id = cx.entity_id();
    if !crate::theme::lively(cx) || within(window, cx, |room| room.measuring || room.inputs.contains_key(&id)) != Some(false) {
        return;
    }
    let focus = state.focus_handle(cx);
    let editor = cx.weak_entity();
    let read: Editing = Box::new(move |window, cx| {
        if !focus.is_focused(window) {
            return None;
        }
        let editor = editor.upgrade()?;
        let state = editor.read(cx);
        Some(if state.is_composing() {
            EditorFocus::Composing
        } else if arrows {
            EditorFocus::Arrows
        } else if state.text().len() == 0 {
            EditorFocus::Empty
        } else {
            EditorFocus::Filled
        })
    });
    within(window, cx, |room| room.inputs.insert(id, read));
    let window = window.window_handle().window_id();
    cx.on_release(move |_, cx| {
        if let Some(all) = cx.try_global::<Shortcuts>()
            && let Some(room) = all.rooms.borrow_mut().get_mut(&window)
        {
            room.inputs.remove(&id);
        }
    }).detach();
}

pub fn editor_focus(window: &Window, cx: &App) -> EditorFocus {
    if on_floor(window, cx) {
        return EditorFocus::Floor;
    }
    if let Some(focus) = within(window, cx, |room| room.inputs.values().find_map(|read| read(window, cx))).flatten() {
        return focus;
    }
    if window.context_stack().iter().any(|context| context.contains(TYPING) || context.contains(PICKING) || context.contains("Input")) {
        EditorFocus::Arrows
    } else {
        EditorFocus::Control
    }
}

pub(crate) fn catch(owner: EntityId, catch: Option<Catch>, window: &Window, cx: &App) {
    within(window, cx, |room| match catch {
        Some(catch) => room.catch = Some((owner, catch)),
        None if room.catch.as_ref().is_some_and(|(holder, _)| *holder == owner) => room.catch = None,
        None => {}
    });
}

pub(crate) fn lifted(key: &Keystroke, window: &Window, cx: &App) {
    within(window, cx, |room| {
        if key.key == "escape" {
            room.escape_held = false;
        }
        if room.held.as_ref().is_some_and(|(pressed, _)| pressed.key == key.key) {
            room.held = None;
        }
    });
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Held {
    Control,
    Alt,
    Shift,
    Command,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Reach {
    Window,
    System,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Part {
    Held(Held),
    Key(String),
}

#[derive(Clone, Debug)]
pub struct Keys(Vec<Part>);

type Named = (&'static str, &'static str, &'static str, &'static [&'static str]);

const NAMED: [Named; 17] = [
    ("escape", "Esc", "Esc", &["esc"]),
    ("tab", "Tab", "Tab", &[]),
    ("enter", "Enter", "↩", &["return"]),
    ("space", "Space", "Space", &[]),
    ("backspace", "Backspace", "⌫", &[]),
    ("delete", "Delete", "⌦", &["del"]),
    ("insert", "Insert", "Insert", &["ins"]),
    ("home", "Home", "Home", &[]),
    ("end", "End", "End", &[]),
    ("pageup", "PageUp", "PageUp", &["page up"]),
    ("pagedown", "PageDown", "PageDown", &["page down"]),
    ("up", "↑", "↑", &["arrowup"]),
    ("down", "↓", "↓", &["arrowdown"]),
    ("left", "←", "←", &["arrowleft"]),
    ("right", "→", "→", &["arrowright"]),
    ("printscreen", "PrintScreen", "PrintScreen", &["print screen", "prtsc", "prtscr", "snapshot"]),
    ("pause", "Pause", "Pause", &["pausebreak"]),
];

const MAC: bool = cfg!(target_os = "macos");

impl Held {
    const ALL: [Self; 4] = [Self::Control, Self::Alt, Self::Shift, Self::Command];

    fn read(word: &str, reach: Reach) -> Option<Self> {
        Some(match (reach, word) {
            (_, "control") => Self::Control,
            (_, "alt" | "option") => Self::Alt,
            (_, "shift") => Self::Shift,
            (_, "win" | "meta") => Self::Command,
            (Reach::Window, "mod" | "ctrl" | "cmd") if MAC => Self::Command,
            (Reach::Window, "mod" | "ctrl" | "cmd") | (Reach::System, "ctrl") => Self::Control,
            (Reach::System, "windows" | "cmd" | "command" | "super") => Self::Command,
            _ => return None,
        })
    }

    fn sign(self) -> char {
        match self {
            Self::Control => '⌃',
            Self::Alt => '⌥',
            Self::Shift => '⇧',
            Self::Command => '⌘',
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Control => "Ctrl",
            Self::Alt => "Alt",
            Self::Shift => "Shift",
            Self::Command => "Win",
        }
    }
}

fn named(key: &str) -> Option<&'static Named> {
    let lower = key.to_lowercase();
    NAMED.iter().find(|(name, usual, mac, others)| *name == lower || *usual == key || MAC && *mac == key || others.contains(&lower.as_str()))
}

fn cap(key: &str) -> String {
    let is_function = key.strip_prefix(['f', 'F']).is_some_and(|number| !number.is_empty() && number.bytes().all(|digit| digit.is_ascii_digit()));
    match named(key) {
        Some((_, usual, mac, _)) => if MAC { *mac } else { *usual }.to_owned(),
        None if is_function || key.chars().count() == 1 => key.to_uppercase(),
        None => key.to_owned(),
    }
}

fn signs(mut word: &str) -> (Vec<Part>, &str) {
    let mut held = Vec::new();
    while let Some(one) = Held::ALL.into_iter().find(|one| MAC && word.starts_with(one.sign())) {
        held.push(Part::Held(one));
        word = &word[one.sign().len_utf8()..];
    }
    (held, word)
}

impl Keys {
    fn parse(keys: &str, reach: Reach) -> Self {
        let mut parts = Vec::new();
        for word in keys.split('+').map(str::trim) {
            let (held, word) = if reach == Reach::Window { signs(word) } else { (Vec::new(), word) };
            parts.extend(held);
            if !word.is_empty() {
                parts.push(Held::read(&word.to_ascii_lowercase(), reach).map_or_else(|| Part::Key(word.to_owned()), Part::Held));
            }
        }
        Self(parts)
    }

    pub fn in_window(keys: &str) -> Self {
        Self::parse(keys, Reach::Window)
    }

    pub fn system_wide(keys: &str) -> Self {
        Self::parse(keys, Reach::System)
    }

    fn held(&self) -> Vec<Held> {
        Held::ALL.into_iter().filter(|one| self.0.contains(&Part::Held(*one))).collect()
    }

    fn pressed(&self) -> impl Iterator<Item = &str> {
        self.0.iter().filter_map(|part| if let Part::Key(key) = part { Some(key.as_str()) } else { None })
    }

    pub fn caps(&self) -> Vec<SharedString> {
        if MAC {
            let held = self.held().into_iter().map(|one| one.sign().to_string());
            return held.chain(self.pressed().map(cap)).map(SharedString::from).collect();
        }
        let shown = |part: &Part| match part {
            Part::Held(one) => one.name().to_owned(),
            Part::Key(key) => cap(key),
        };
        self.0.iter().map(shown).map(SharedString::from).collect()
    }

    pub fn shown(&self) -> SharedString {
        if MAC {
            let held: String = self.held().into_iter().map(Held::sign).collect();
            return format!("{held}{}", self.pressed().map(cap).collect::<Vec<_>>().join("+")).into();
        }
        let word = |part: &Part| match part {
            Part::Held(one) => one.name().to_owned(),
            Part::Key(key) => key.clone(),
        };
        self.0.iter().map(word).collect::<Vec<_>>().join("+").into()
    }

    pub fn accelerator(&self) -> Option<String> {
        let mut pressed = self.pressed();
        let (key, None) = (pressed.next()?, pressed.next()) else {
            return None;
        };
        let mut words: Vec<&str> = self.held().into_iter().map(Held::name).collect();
        words.push(key);
        Some(words.join("+"))
    }

    pub fn keystroke(&self) -> Option<Keystroke> {
        let mut pressed = self.pressed();
        let (key, None) = (pressed.next()?, pressed.next()) else {
            return None;
        };
        let key = named(key).map_or_else(|| key.to_lowercase(), |(name, ..)| (*name).to_owned());
        let held = self.held();
        let on = |one| held.contains(&one);
        let modifiers = Modifiers { control: on(Held::Control), alt: on(Held::Alt), shift: on(Held::Shift), platform: on(Held::Command), ..Modifiers::default() };
        Some(Keystroke { modifiers, key, ..Keystroke::default() })
    }
}

impl PartialEq for Keys {
    fn eq(&self, other: &Self) -> bool {
        match (self.keystroke(), other.keystroke()) {
            (Some(one), Some(two)) => same(&one, &two),
            _ => self.0 == other.0,
        }
    }
}

pub(crate) fn read(keys: &str) -> Option<Keystroke> {
    Keys::in_window(keys).keystroke()
}

pub(crate) fn same(wanted: &Keystroke, pressed: &Keystroke) -> bool {
    wanted.modifiers == pressed.modifiers && wanted.key.eq_ignore_ascii_case(&pressed.key)
}

const ABOVE_DIGITS: [&str; 10] = [")", "!", "@", "#", "$", "%", "^", "&", "*", "("];

#[cfg(not(target_os = "macos"))]
fn digit_of_row(pressed: &Keystroke, row: &[(String, String); 10]) -> Option<Keystroke> {
    let alone = row.iter().position(|(alone, _)| *alone == pressed.key).map(|digit| (digit, pressed.modifiers.shift));
    let (digit, shift) = alone.or_else(|| row.iter().position(|(_, above)| *above == pressed.key).map(|digit| (digit, true)))?;
    let modifiers = Modifiers { shift, ..pressed.modifiers };
    Some(Keystroke { modifiers, key: digit.to_string(), key_char: pressed.key_char.clone() })
}

#[cfg(not(target_os = "macos"))]
fn digit_row(mapper: &dyn gpui::PlatformKeyboardMapper) -> [(String, String); 10] {
    std::array::from_fn(|digit| {
        let asked = Keystroke { modifiers: Modifiers::shift(), key: digit.to_string(), ..Keystroke::default() };
        let mapped = mapper.map_key_equivalent(asked, true);
        let is_known = !mapped.inner().modifiers.shift;
        let above = if is_known { mapped.inner().key.clone() } else { ABOVE_DIGITS[digit].to_owned() };
        (mapped.key().to_owned(), above)
    })
}

#[cfg(target_os = "macos")]
fn digit_put_back<T: AsRef<str>>(pressed: &Keystroke, above: &[T; 10]) -> Option<Keystroke> {
    let found = above.iter().position(|sign| sign.as_ref() == pressed.key)?;
    let modifiers = Modifiers { shift: true, ..pressed.modifiers };
    Some(Keystroke { modifiers, key: found.to_string(), key_char: pressed.key_char.clone() })
}

#[cfg(not(target_os = "macos"))]
pub fn with_digit(pressed: &Keystroke, cx: &App) -> Keystroke {
    if pressed.key.chars().count() != 1 || pressed.key.starts_with(|letter: char| letter.is_ascii_alphabetic()) {
        return pressed.clone();
    }
    digit_of_row(pressed, &digit_row(cx.keyboard_mapper().as_ref())).unwrap_or_else(|| pressed.clone())
}

#[cfg(target_os = "macos")]
pub fn with_digit(pressed: &Keystroke, _: &App) -> Keystroke {
    let mut letters = pressed.key.chars();
    let is_sign = letters.next().is_some_and(|letter| !letter.is_ascii_alphanumeric()) && letters.next().is_none();
    if !is_sign || pressed.modifiers.shift {
        return pressed.clone();
    }
    if let Some(above) = crate::badge::mac::now_above_digits(pressed.modifiers.platform) {
        return digit_put_back(pressed, &above).unwrap_or_else(|| pressed.clone());
    }
    digit_put_back(pressed, &ABOVE_DIGITS).unwrap_or_else(|| pressed.clone())
}

fn belongs_elsewhere(pressed: &Keystroke, contexts: &[KeyContext], on_floor: bool) -> bool {
    let typing = contexts.iter().any(|context| context.contains("Input") || context.contains(TYPING));
    let bare = !(pressed.modifiers.control || pressed.modifiers.alt || pressed.modifiers.platform);
    let key = pressed.key.as_str();
    let function = key.len() > 1 && key.starts_with('f') && key[1..].chars().all(|digit| digit.is_ascii_digit());
    if typing {
        return if bare { !function } else { EDITING.contains(&key) };
    }
    if contexts.iter().any(|context| context.contains(PICKING)) {
        return bare && !function;
    }
    bare && !on_floor && MOVING.contains(&key)
}

fn hear(pressed: &Keystroke, contexts: &[KeyContext], window: &mut Window, cx: &mut App) -> bool {
    if let Some((_, catch)) = within(window, cx, |room| room.catch.clone()).flatten()
        && editor_focus(window, cx) != EditorFocus::Composing && catch(pressed, window, cx)
    {
        return true;
    }
    if bare_escape(pressed) && within(window, cx, |room| room.escape_held || room.latest(cx).is_some()) == Some(true) {
        return false;
    }
    let Some((floor, buttons)) = within(window, cx, |room| {
        room.buttons.retain(|kept| kept.upgrade().is_some());
        (room.floor.clone(), room.buttons.clone())
    }) else {
        return false;
    };
    let digit = with_digit(pressed, cx);
    let mut meant = buttons.iter().filter_map(WeakEntity::upgrade).filter(|state| state.read(cx).shortcut.as_ref().is_some_and(|(_, keys)| same(keys, pressed) || same(keys, &digit)));
    let (Some(one), None) = (meant.next(), meant.next()) else {
        return false;
    };
    let on_floor = floor.is_none_or(|floor| floor.is_focused(window)) || window.focused(cx).is_none();
    if belongs_elsewhere(pressed, contexts, on_floor) || editor_focus(window, cx) == EditorFocus::Composing {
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

    #[gpui::test]
    fn released_editors_leave_no_keyboard_checks(cx: &mut gpui::TestAppContext) {
        use gpui::ParentElement;
        use crate::{input::{Input, InputSpec}, testing::Seen};
        let visible = Rc::new(std::cell::Cell::new(true));
        let shown = Rc::clone(&visible);
        let cx = crate::testing::show(cx, move |window, cx| {
            let count = if shown.get() { 8 } else { 0 };
            gpui::div().children((0..count).map(|index: usize| window.use_keyed_state(("input", index), cx, |window, cx| Input::new(InputSpec::default(), window, cx))))
        });
        let count = |cx: &mut gpui::VisualTestContext| cx.update(|window, cx| within(window, cx, |room| room.inputs.len()));
        assert_eq!(count(cx), Some(8));
        visible.set(false);
        cx.redraw();
        cx.redraw();
        cx.simulate_keystrokes("a");
        assert_eq!(count(cx), Some(0));
    }

    #[test]
    fn a_closed_list_keeps_letters_but_not_shortcuts() {
        let picking = [KeyContext::parse(PICKING).unwrap()];
        let elsewhere = |keys: &str| belongs_elsewhere(&read(keys).unwrap(), &picking, false);
        assert!(elsewhere("K") && elsewhere("Down"));
        assert!(!elsewhere("Ctrl+Z") && !elsewhere("F5"));
    }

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

    const WRITTEN: [&str; 14] = [
        "Ctrl+Alt+Y",
        "Control+Alt+Y",
        "Ctrl+Shift+W",
        "Ctrl+Alt+Cmd+Space",
        "Shift+Win+V",
        "Alt+Shift+J",
        "Ctrl+Shift+Tab",
        "Ctrl+Alt+Left",
        "Ctrl+Enter",
        "Ctrl+Backspace",
        "Ctrl+Delete",
        "Ctrl+PageUp",
        "F5",
        "PrintScreen",
    ];

    #[test]
    fn what_is_drawn_can_be_read_back_as_the_very_same_keys() {
        for text in WRITTEN {
            for keys in [Keys::system_wide(text), Keys::in_window(text)] {
                let again = Keys::in_window(&keys.shown());
                assert_eq!(again, keys, "{text}");
                assert_eq!(again.caps(), keys.caps(), "{text}");
                assert_eq!(keys.keystroke(), read(&keys.shown()), "{text}");
            }
        }
    }

    #[test]
    fn what_is_registered_is_written_the_way_it_always_was() {
        let written = |text: &str| Keys::system_wide(text).accelerator();
        for text in ["Ctrl+Alt+Y", "Ctrl+Shift+1", "Ctrl+Alt+Win+Space", "Shift+Win+V", "F5", "K"] {
            assert_eq!(written(text).as_deref(), Some(text));
        }
        assert_eq!(written("cmd + shift + v").as_deref(), Some("Shift+Win+v"));
        for text in ["", "Ctrl", "Ctrl+A+B", "Ctrl+Hyper+A"] {
            assert_eq!(written(text), None, "{text}");
        }
    }

    #[test]
    fn the_same_words_mean_other_keys_in_a_window_and_everywhere() {
        let drawn = |text: &str| [Keys::system_wide(text).shown(), Keys::in_window(text).shown()];
        #[cfg(target_os = "macos")]
        {
            assert_eq!(drawn("Ctrl+Alt+Y"), ["⌃⌥Y", "⌥⌘Y"]);
            assert_eq!(drawn("Control+Shift+W"), ["⌃⇧W", "⌃⇧W"]);
            assert_eq!(drawn("Cmd+Shift+Enter"), ["⇧⌘↩", "⇧⌘↩"]);
            assert_eq!(drawn("Win+V"), ["⌘V", "⌘V"]);
            assert_eq!(drawn("Ctrl+Alt+Cmd+Space"), ["⌃⌥⌘Space", "⌥⌘Space"]);
            assert_eq!(drawn("Delete"), ["⌦", "⌦"]);
        }
        #[cfg(not(target_os = "macos"))]
        for text in ["Ctrl+Alt+Y", "Shift+Ctrl+W", "Ctrl+Shift+Enter", "Win+V", "Escape", "Delete", "Ctrl+0", "Alt+Left"] {
            assert_eq!(drawn(text), [text, text]);
        }
        assert_eq!(drawn(""), ["", ""]);
    }

    #[gpui::test]
    fn a_sign_above_a_digit_is_that_digit_with_shift(cx: &mut gpui::TestAppContext) {
        let with_digit = |pressed: &Keystroke| cx.update(|cx| with_digit(pressed, cx));
        let press = |key: &str, modifiers| Keystroke { modifiers, key: key.to_owned(), ..Keystroke::default() };
        for (digit, sign) in ABOVE_DIGITS.iter().enumerate() {
            for held in [Modifiers::control(), Modifiers::alt(), Modifiers::command()] {
                let shifted = Modifiers { shift: true, ..held };
                assert_eq!(with_digit(&press(sign, held)), press(&digit.to_string(), shifted), "{sign}");
            }
        }
        for other in ["ctrl-3", "ctrl-shift-3", "ctrl-shift-k", "ctrl-[", "ctrl-;", "ctrl-tab", "alt-pageup", "f5"] {
            let pressed = Keystroke::parse(other).expect("keys");
            assert_eq!(with_digit(&pressed), pressed, "{other}");
        }
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn the_digit_row_is_that_of_the_layout() {
        let row = |alone: [&str; 10], above: [&str; 10]| std::array::from_fn(|at| (alone[at].to_owned(), above[at].to_owned()));
        let digits = ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9"];
        let german = row(digits, ["=", "!", "\"", "§", "$", "%", "&", "/", "(", ")"]);
        let french = row(["à", "&", "é", "\"", "'", "(", "-", "è", "_", "ç"], digits);
        let read = |row: &[(String, String); 10], key: &str| {
            let pressed = Keystroke { key: key.to_owned(), modifiers: Modifiers::control(), ..Keystroke::default() };
            digit_of_row(&pressed, row).map(|keys| (keys.key, keys.modifiers.shift))
        };
        assert_eq!([read(&german, "&"), read(&german, "/"), read(&german, "3")], [("6", true), ("7", true), ("3", false)].map(|(key, shift)| Some((key.to_owned(), shift))));
        assert_eq!([read(&french, "&"), read(&french, "1"), read(&french, "é")], [("1", false), ("1", true), ("2", false)].map(|(key, shift)| Some((key.to_owned(), shift))));
        assert_eq!([read(&german, "#"), read(&french, "§")], [None, None]);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn the_signs_above_the_digits_are_those_of_the_layout() {
        let german = ["=", "!", "\"", "§", "$", "%", "&", "/", "(", ")"];
        let put_back = |sign: &str| {
            let pressed = Keystroke { key: sign.to_owned(), modifiers: Modifiers::control(), ..Keystroke::default() };
            digit_put_back(&pressed, &german).map(|keys| (keys.key, keys.modifiers))
        };
        let held = Modifiers { shift: true, ..Modifiers::control() };
        assert_eq!(put_back("&"), Some(("6".to_owned(), held)));
        assert_eq!(put_back("§"), Some(("3".to_owned(), held)));
        assert_eq!(put_back("#"), None);
    }

    #[test]
    fn a_sign_alone_and_nonsense_are_drawn_as_they_are() {
        assert_eq!(Keys::in_window("A+B").shown(), "A+B");
        assert_eq!(Keys::in_window("Ctrl").shown(), if MAC { "⌘" } else { "Ctrl" });
        assert_eq!(Keys::system_wide("Ctrl").shown(), if MAC { "⌃" } else { "Ctrl" });
        assert_ne!(Keys::system_wide("Ctrl+A"), Keys::system_wide("Ctrl+B"));
        assert_eq!(Keys::system_wide("Shift+Ctrl+A"), Keys::system_wide("Control+Shift+a"));
    }
}
