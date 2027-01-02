pub(crate) mod picking;

use std::{cell::{Cell, RefCell}, collections::HashMap, rc::Rc, time::Duration};

use gpui_base::input::{InputBaseState, InputModeKind};
use gpui::{App, Context, Entity, EntityId, FocusHandle, Focusable, Global, KeyContext, KeyDownEvent, Keystroke, Modifiers, SharedString, Subscription, WeakEntity, Window, WindowId};

use crate::{button::Pressing, control::clock};

pub(crate) const TYPING: &str = "Typing";
pub(crate) const PICKING: &str = "Picking";
const EDITING: [&str; 13] = ["a", "c", "v", "x", "y", "z", "left", "right", "up", "down", "home", "end", "backspace"];
const MOVING: [&str; 10] = ["enter", "space", "tab", "escape", "left", "right", "up", "down", "home", "end"];
const MISSING_KEY_UP: Duration = Duration::from_millis(1200);

type Editing = Box<dyn Fn(&Window, &App) -> Option<(EditorFocus, bool)>>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditorFocus {
    Floor,
    Control,
    Empty,
    Filled,
    Arrows,
    Composing,
}

pub type Catch = Rc<dyn Fn(&Keystroke, &mut Window, &mut App) -> bool>;
pub(crate) type Shortcut = (SharedString, Keystroke);

#[derive(Default)]
struct Room {
    floor: Option<FocusHandle>,
    layer: Option<EntityId>,
    buttons: Vec<WeakEntity<Pressing>>,
    asking: Vec<WeakEntity<Pressing>>,
    escape_held: bool,
    inputs: HashMap<EntityId, Editing>,
    held: HashMap<String, Duration>,
    pending: Option<(Keystroke, WeakEntity<Pressing>)>,
    catch: Option<(EntityId, Catch)>,
    measuring: bool,
    picking: Rc<picking::History>,
}

impl Room {
    fn repeated(&mut self, key: String, now: Duration) -> bool {
        self.held.retain(|_, at| now.saturating_sub(*at) < MISSING_KEY_UP);
        self.held.insert(key, now).is_some()
    }

    fn target(&mut self, pressed: &Keystroke, digit: &Keystroke, cx: &App) -> Option<Entity<Pressing>> {
        self.buttons.retain(|kept| kept.upgrade().is_some());
        let mut meant = self.buttons.iter().filter_map(WeakEntity::upgrade).filter(|state| {
            let button = state.read(cx);
            button.shortcut_layer == self.layer && button.shortcut.as_ref().is_some_and(|(_, keys)| same(keys, pressed) || same(keys, digit))
        });
        let one = meant.next()?;
        meant.next().is_none().then_some(one)
    }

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
    within(window, cx, |room| {
        room.floor = Some(handle.clone());
        room.layer = None;
        room.pending = None;
    });
}

pub(crate) fn show_layer(id: EntityId, window: &Window, cx: &App) {
    within(window, cx, |room| room.layer = Some(id));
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

pub fn on_escape_after_confirmation(cx: &App, back: crate::Press) -> impl Fn(&KeyDownEvent, &mut Window, &mut App) + use<> {
    let popups = crate::theme::popups(cx);
    move |event, window, cx| {
        if !popups.as_ref().is_some_and(|stack| stack.is_open()) {
            handle_escape(event, window, cx, Some(&back));
        }
    }
}

pub(crate) fn cancel_confirmation(event: &KeyDownEvent, window: &mut Window, cx: &mut App) {
    handle_escape(event, window, cx, None);
}

fn cancel_latest(button: Entity<Pressing>, window: &mut Window, cx: &mut App) {
    within(window, cx, |room| {
        room.asking.pop();
        room.escape_held = true;
    });
    if let Some((callback, mut event)) = button.update(cx, Pressing::escape) {
        event.focused_question = within(window, cx, |room| {
            room.asking.iter().filter_map(WeakEntity::upgrade)
                .find_map(|other| other.read(cx).focused_question(window))
        }).flatten();
        callback(event, window, cx);
    }
    cx.stop_propagation();
}

pub fn cancel_latest_confirmation(window: &mut Window, cx: &mut App) -> bool {
    let Some(button) = within(window, cx, |room| room.latest(cx)).flatten() else {
        return false;
    };
    within(window, cx, |room| room.asking.pop());
    button.update(cx, Pressing::cancel);
    true
}

pub(crate) fn try_cancel_confirmation(event: &KeyDownEvent, window: &mut Window, cx: &mut App) -> bool {
    if !bare_escape(&event.keystroke) || window.default_prevented() || cx.has_active_drag() || crate::DragOut::is_on(cx) {
        return false;
    }
    let Some((held, latest)) = within(window, cx, |room| (room.escape_held, room.latest(cx))) else {
        return false;
    };
    if held || event.is_held && latest.is_some() {
        cx.stop_propagation();
        return true;
    }
    if let Some(button) = latest && editor_focus(window, cx) != EditorFocus::Composing {
        cancel_latest(button, window, cx);
        return true;
    }
    false
}

pub(crate) fn has_active_confirmation(window: &Window, cx: &App) -> bool {
    within(window, cx, |room| room.escape_held || room.latest(cx).is_some()) == Some(true)
}

fn handle_escape(event: &KeyDownEvent, window: &mut Window, cx: &mut App, back: Option<&crate::Press>) {
    if !bare_escape(&event.keystroke) || window.default_prevented() || cx.has_active_drag() || crate::DragOut::is_on(cx) {
        return;
    }
    if back.is_some() && editor_focus(window, cx) != EditorFocus::Control {
        return;
    }
    let Some((held, latest)) = within(window, cx, |room| (room.escape_held, room.latest(cx))) else {
        return;
    };
    if held || event.is_held && (latest.is_some() || back.is_some()) {
        cx.stop_propagation();
    } else if let Some(button) = latest && editor_focus(window, cx) != EditorFocus::Composing {
        cancel_latest(button, window, cx);
    } else if let Some(back) = back {
        within(window, cx, |room| room.escape_held = true);
        back(window, cx);
        cx.stop_propagation();
    }
}

pub(crate) fn release_keys(window: &Window, cx: &App) {
    within(window, cx, |room| {
        room.escape_held = false;
        room.held.clear();
        room.pending = None;
    });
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
    register_input(state, arrows, None, window, cx);
}

pub(crate) fn input_with_history<M: InputModeKind>(
    state: &InputBaseState<M>, arrows: bool, edited: Rc<Cell<bool>>, window: &Window, cx: &mut Context<InputBaseState<M>>,
) {
    register_input(state, arrows, Some(edited), window, cx);
}

fn register_input<M: InputModeKind>(
    state: &InputBaseState<M>, arrows: bool, edited: Option<Rc<Cell<bool>>>, window: &Window, cx: &mut Context<InputBaseState<M>>,
) {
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
        let focus = if state.is_composing() {
            EditorFocus::Composing
        } else if arrows {
            EditorFocus::Arrows
        } else if state.text().len() == 0 {
            EditorFocus::Empty
        } else {
            EditorFocus::Filled
        };
        let dirty = focus == EditorFocus::Empty && edited.as_ref().is_some_and(|flag| flag.get());
        Some((focus, dirty))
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

fn editor_state(window: &Window, cx: &App) -> (EditorFocus, bool) {
    if on_floor(window, cx) {
        return (EditorFocus::Floor, false);
    }
    if let Some(state) = within(window, cx, |room| room.inputs.values().find_map(|read| read(window, cx))).flatten() {
        return state;
    }
    if window.context_stack().iter().any(|context| context.contains(TYPING) || context.contains(PICKING) || context.contains("Input")) {
        (EditorFocus::Arrows, false)
    } else {
        (EditorFocus::Control, false)
    }
}

pub fn editor_focus(window: &Window, cx: &App) -> EditorFocus {
    editor_state(window, cx).0
}

pub fn undo_passes_to_page(window: &Window, cx: &App) -> bool {
    matches!(editor_state(window, cx), (EditorFocus::Floor | EditorFocus::Control, _) | (EditorFocus::Empty, false))
}

pub fn catch(owner: EntityId, catch: Option<Catch>, window: &Window, cx: &App) {
    within(window, cx, |room| match catch {
        Some(catch) => room.catch = Some((owner, catch)),
        None if room.catch.as_ref().is_some_and(|(holder, _)| *holder == owner) => room.catch = None,
        None => {}
    });
}

pub(crate) fn lifted(key: &Keystroke, window: &Window, cx: &App) {
    within(window, cx, |room| {
        room.pending = None;
        if !room.held.is_empty() {
            room.held.remove(&with_digit(key, cx).key);
        }
        if key.key == "escape" {
            room.escape_held = false;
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
        let mut rest = keys.trim();
        while !rest.is_empty() {
            if let Some(after) = rest.strip_prefix('+') {
                parts.push(Part::Key("+".to_owned()));
                rest = after.trim_start();
                if let Some(next) = rest.strip_prefix('+') {
                    rest = next.trim_start();
                }
                continue;
            }
            let (word, next) = match rest.find('+') {
                Some(at) => (&rest[..at], Some(rest[at + 1..].trim_start())),
                None => (rest, None),
            };
            let word = word.trim();
            let (held, word) = if reach == Reach::Window { signs(word) } else { (Vec::new(), word) };
            let had_signs = !held.is_empty();
            parts.extend(held);
            if !word.is_empty() {
                parts.push(Held::read(&word.to_ascii_lowercase(), reach).map_or_else(|| Part::Key(word.to_owned()), Part::Held));
            }
            match next {
                Some("") if had_signs && word.is_empty() => {
                    parts.push(Part::Key("+".to_owned()));
                    break;
                }
                Some(next) => rest = next,
                None => break,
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

fn belongs_elsewhere(pressed: &Keystroke, contexts: &[KeyContext], on_floor: bool, pass_undo: bool) -> bool {
    let typing = contexts.iter().any(|context| context.contains("Input") || context.contains(TYPING));
    let bare = !(pressed.modifiers.control || pressed.modifiers.alt || pressed.modifiers.platform);
    let key = pressed.key.as_str();
    let function = key.len() > 1 && key.starts_with('f') && key[1..].chars().all(|digit| digit.is_ascii_digit());
    let command = if MAC { pressed.modifiers.platform } else { pressed.modifiers.control };
    let is_undo = command && pressed.modifiers.number_of_modifiers() == 1 && key.eq_ignore_ascii_case("z");
    if typing {
        return if bare { !function } else { EDITING.contains(&key) && !(is_undo && pass_undo) };
    }
    if contexts.iter().any(|context| context.contains(PICKING)) {
        return bare && !function;
    }
    bare && !on_floor && MOVING.contains(&key)
}

fn hear(pressed: &Keystroke, contexts: &[KeyContext], window: &mut Window, cx: &mut App) -> bool {
    let catch = within(window, cx, |room| {
        room.pending = None;
        room.catch.clone()
    }).flatten();
    if let Some((_, catch)) = catch
        && editor_focus(window, cx) != EditorFocus::Composing && catch(pressed, window, cx)
    {
        return true;
    }
    if bare_escape(pressed) && within(window, cx, |room| room.escape_held || room.latest(cx).is_some()) == Some(true) {
        return false;
    }
    let digit = with_digit(pressed, cx);
    let Some((floor, layer, target)) = within(window, cx, |room| {
        (room.floor.clone(), room.layer, room.target(pressed, &digit, cx))
    }) else {
        return false;
    };
    let target = target.filter(|_| {
        let on_floor = floor.is_none_or(|floor| floor.is_focused(window)) || window.focused(cx).is_none();
        let pass_undo = undo_passes_to_page(window, cx);
        !belongs_elsewhere(pressed, contexts, on_floor, pass_undo) && editor_focus(window, cx) != EditorFocus::Composing
    });
    if pressed.is_modifier_key() || (target.is_none() && layer.is_none()) {
        return false;
    }
    let Some(repeated) = within(window, cx, |room| {
        let repeated = room.repeated(digit.key, clock(cx));
        if !repeated && let Some(button) = &target {
            room.pending = Some((pressed.clone(), button.downgrade()));
        }
        repeated
    }) else {
        return false;
    };
    if target.is_none() {
        return false;
    }
    if repeated {
        return true;
    }
    let held_back = window.has_pending_keystrokes() || {
        let (bindings, pending) = cx.key_bindings().borrow().bindings_for_input(std::slice::from_ref(pressed), contexts);
        pending || bindings.iter().any(|binding| window.is_action_available(binding.action(), cx))
    };
    if held_back {
        window.defer(cx, fire_pending);
    }
    held_back
}

fn fire_pending(window: &mut Window, cx: &mut App) {
    if let Some((_, button)) = within(window, cx, |room| room.pending.take()).flatten() {
        fire(&button, window, cx);
    }
}

fn fire(button: &WeakEntity<Pressing>, window: &mut Window, cx: &mut App) {
    if let Some(button) = button.upgrade() && clock(cx) >= button.read(cx).keys_from && let Some(press) = button.read(cx).press.clone() {
        press(window, cx);
    }
}

pub(crate) fn key_down(event: &KeyDownEvent, window: &mut Window, cx: &mut App) {
    let Some((key, button)) = within(window, cx, |room| room.pending.take()).flatten() else {
        return;
    };
    if key != event.keystroke {
        return;
    }
    cx.stop_propagation();
    if !event.is_held {
        fire(&button, window, cx);
    }
}

#[cfg(test)]
#[path = "shortcut_tests.rs"]
mod tests;
