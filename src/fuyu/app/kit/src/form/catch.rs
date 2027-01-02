mod record;

pub(super) use record::release;

use gpui::{AnyElement, Context, FocusHandle, InteractiveElement, IntoElement, Keystroke, ParentElement, Role, SharedString, StatefulInteractiveElement, Styled, Subscription, Window, WindowId, div, prelude::FluentBuilder};

use crate::{reach::Reached, badge::{Badge, BadgeKind, Keys}, button::{Button, ButtonStyle}, control::{Edged, FADED, Ring}, shortcut, theme::{lively, Radius, Size, Theme, Tone, unit}, words::Word};

use super::{Control, Field, Form, FormEvent, FormListening, Value};

const NAMED: [(&str, &str); 14] = [
    ("escape", "Esc"),
    ("tab", "Tab"),
    ("enter", "Enter"),
    ("space", "Space"),
    ("backspace", "Backspace"),
    ("delete", "Delete"),
    ("insert", "Insert"),
    ("home", "Home"),
    ("end", "End"),
    ("pageup", "PageUp"),
    ("pagedown", "PageDown"),
    ("up", "Up"),
    ("down", "Down"),
    ("left", "Left"),
];

pub(super) struct Listening {
    pub key: SharedString,
    window: WindowId,
    registered: Option<bool>,
    focus: FocusHandle,
    trouble: Option<Word>,
    _left: Subscription,
}

#[derive(Debug, PartialEq)]
pub enum Caught {
    Keys(String),
    Clear,
    Leave,
    Wait,
    NeedsMore,
    NotThis,
}

fn named(key: &str) -> Option<String> {
    let mut letters = key.chars();
    if let (Some(letter), None) = (letters.next(), letters.next()) {
        return letter.is_ascii_alphanumeric().then(|| letter.to_ascii_uppercase().to_string());
    }
    if key == "right" {
        return Some("Right".into());
    }
    let function = key.strip_prefix('f').and_then(|rest| rest.parse::<u8>().ok()).filter(|number| (1..=24).contains(number));
    function.map(|number| format!("F{number}")).or_else(|| NAMED.iter().find(|(known, _)| *known == key).map(|(_, name)| (*name).to_owned()))
}

pub fn caught(pressed: &Keystroke, cx: &gpui::App) -> Caught {
    let pressed = shortcut::with_digit(pressed, cx);
    let held = pressed.modifiers;
    let key = pressed.key.to_ascii_lowercase();
    if matches!(key.as_str(), "" | "control" | "ctrl" | "alt" | "shift" | "platform" | "cmd" | "win" | "function" | "fn" | "capslock") {
        return Caught::Wait;
    }
    let strong = held.control || held.alt || held.platform;
    if !strong && !held.shift {
        match key.as_str() {
            "escape" | "tab" => return Caught::Leave,
            "backspace" | "delete" => return Caught::Clear,
            _ => {}
        }
    }
    let Some(name) = named(&key) else {
        return if strong { Caught::NotThis } else { Caught::NeedsMore };
    };
    let alone = name.len() > 1 && name.starts_with('F');
    if !strong && !alone {
        return Caught::NeedsMore;
    }
    let mut keys: Vec<&str> = [(held.control, if cfg!(target_os = "macos") { "Control" } else { "Ctrl" }), (held.alt, "Alt"), (held.shift, "Shift"), (held.platform, if cfg!(target_os = "macos") { "Cmd" } else { "Win" })]
        .into_iter()
        .filter_map(|(on, name)| on.then_some(name))
        .collect();
    keys.push(&name);
    Caught::Keys(keys.join("+"))
}

pub(super) fn drawn(value: &str) -> SharedString {
    Keys::system_wide(value).shown()
}

impl Caught {
    pub const MORE: Word = if cfg!(target_os = "macos") { Word::NeedsMoreOnMac } else { Word::NeedsMore };
}

pub fn naming(words: &str) -> SharedString {
    let named: &[&str] = if cfg!(target_os = "macos") { &["Ctrl", "Alt", "Cmd"] } else { &["Ctrl", "Alt"] };
    named.iter().fold(words.to_owned(), |words, key| words.replace(key, &drawn(key))).into()
}

impl Form {
    pub(super) fn shortcut_target(&self, key: &str) -> Option<(SharedString, Option<Value>)> {
        let field = self.field(key).filter(|field| field.blocked.is_empty())?;
        let Control::Shortcut { value, .. } = &field.control else { return None };
        Some((value.clone(), field.default.clone()))
    }

    fn listen(&mut self, key: SharedString, revision: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.reset_revision != revision || self.shortcut_target(&key).is_none()
            || self.listening.as_ref().is_some_and(|active| active.key == key && active.focus.is_focused(window))
        {
            return;
        }
        self.unlisten(window, cx);
        let focus = cx.focus_handle();
        let leaving = focus.clone();
        let left = cx.on_blur(&focus, window, move |this, window, cx| {
            if this.listening.as_ref().is_some_and(|active| active.focus == leaving) {
                this.unlisten(window, cx);
            }
        });
        let owner = cx.entity_id();
        let release = cx.on_release_in(window, move |this, window, cx| {
            if this.listening.take().is_some() {
                shortcut::catch(owner, None, window, cx);
            }
        });
        let activation = cx.observe_window_activation(window, |this, window, cx| {
            if !window.is_window_active() {
                this.unlisten(window, cx);
            }
        });
        window.focus(&focus, cx);
        let this = cx.weak_entity();
        let session = focus.clone();
        shortcut::catch(owner, Some(std::rc::Rc::new(move |pressed, window, cx| {
            this.update(cx, |this, cx| this.hear_keys(&session, pressed, window, cx)).unwrap_or_default()
        })), window, cx);
        let registered = self.reset_keys.get(&key).copied();
        let active = Listening {
            key: key.clone(),
            window: window.window_handle().window_id(),
            registered,
            focus,
            trouble: None,
            _left: Subscription::join(left, Subscription::join(release, activation)),
        };
        record::follow(&active, window, cx);
        self.listening = Some(active);
        cx.emit(FormListening { key, on: true });
        cx.notify();
    }

    pub(super) fn unlisten(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(listening) = self.listening.take() {
            shortcut::catch(cx.entity_id(), None, window, cx);
            cx.emit(FormListening { key: listening.key, on: false });
            cx.notify();
        }
    }

    pub(super) fn check_listening(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(active) = &self.listening
            && active.window == window.window_handle().window_id()
            && (!active.focus.is_focused(window) || self.reset_keys.get(&active.key).copied() != active.registered)
        {
            self.unlisten(window, cx);
        }
    }

    fn hear_keys(&mut self, session: &FocusHandle, pressed: &Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.listening.as_ref().is_none_or(|active| active.focus != *session || active.window != window.window_handle().window_id()) {
            return false;
        }
        self.check_listening(window, cx);
        if self.listening.is_none() { return false; }
        if record::repeated(pressed, window, cx) { return true; }
        let trouble = match caught(pressed, cx) {
            Caught::Keys(keys) => {
                self.record_shortcut(pressed, keys.into(), window, cx);
                return true;
            }
            Caught::Clear => {
                self.record_shortcut(pressed, SharedString::default(), window, cx);
                return true;
            }
            Caught::Leave => {
                self.unlisten(window, cx);
                return pressed.key != "tab";
            }
            Caught::Wait => return true,
            Caught::NeedsMore => Caught::MORE,
            Caught::NotThis => Word::NotThisKey,
        };
        if let Some(listening) = &mut self.listening {
            listening.trouble = Some(trouble);
        }
        cx.notify();
        true
    }

    fn record_shortcut(&mut self, pressed: &Keystroke, text: SharedString, window: &mut Window, cx: &mut Context<Self>) {
        let Some(active) = &self.listening else { return };
        let key = active.key.clone();
        let value = Value::Text(text);
        record::hold(pressed, active, window, cx);
        if active.registered.is_none() {
            self.unlisten(window, cx);
            self.change(&key, value, cx);
            return;
        }
        if self.value(&key).as_ref() == Some(&value) {
            cx.emit(FormEvent::Change { key, value });
        } else {
            self.change(&key, value, cx);
        }
        self.unlisten(window, cx);
    }

    pub(super) fn trouble(&self, field: &Field, theme: &Theme) -> SharedString {
        let mine = self.listening.as_ref().filter(|listening| listening.key == field.key);
        match (mine, &field.control) {
            (Some(listening), _) => listening.trouble.map(|word| naming(word.text(theme.lang))).unwrap_or_default(),
            (None, Control::Shortcut { trouble, .. }) => trouble.clone(),
            _ => field.wrong.clone(),
        }
    }

    pub(super) fn shortcut(&mut self, field: &Field, value: &SharedString, theme: &Theme, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let colors = theme.colors;
        let off = !field.blocked.is_empty();
        let focus = self.listening.as_ref().filter(|listening| listening.key == field.key && listening.window == window.window_handle().window_id()).map(|listening| listening.focus.clone());
        let on = focus.is_some();
        let focus = focus.or_else(|| record::focus(&field.key, window, cx));
        let revision = self.reset_revision;
        let words = if on { Word::PressKeys.shared(theme.lang) } else if value.is_empty() { Word::NotSet.shared(theme.lang) } else { value.clone() };
        let (this, key) = (cx.entity().downgrade(), field.key.clone());
        let clear = (!off && !on && !value.is_empty()).then(|| {
            let (this, key, shown) = (this.clone(), key.clone(), value.clone());
            Button::icon_only(("clear", revision), "x", format!("{} {}", Word::Clear.text(theme.lang), field.title)).size(Size::S).style(ButtonStyle::Ghost).on_press(move |_, cx| {
                let _ = this.update(cx, |this, cx| {
                    if this.reset_revision == revision && this.shortcut_target(&key).is_some_and(|(value, _)| value == shown) {
                        this.change(&key, Value::Text(SharedString::default()), cx);
                    }
                });
            })
        });
        let trouble = self.trouble(field, theme);
        let keys = div()
            .id(("control", revision))
            .key_context(record::CONTEXT)
            .role(Role::Button)
            .aria_label(format!("{}, {words}", field.title))
            .aria_disabled(off)
            .when(!trouble.is_empty(), |made| made.aria_description(trouble))
            .min_w(unit(96.0))
            .h(theme.control_height(Size::M))
            .px(theme.space(Size::M))
            .flex()
            .items_center()
            .justify_center()
            .rounded(theme.radius(Radius::Medium))
            .border_1()
            .border_color(if on { colors.accent } else { colors.line })
            .bg(colors.sunken)
            .ring(theme)
            .edged(if on { colors.edge_on } else { colors.edge })
            .map(|made| if on || value.is_empty() { made.text_color(if on { colors.accent } else { colors.dim }).child(words) } else { made.child(Badge::new(BadgeKind::Key(drawn(value))).paint(Tone::Dim)) })
            .when(off, |made| made.opacity(FADED))
            .when(!off && !on, |made| {
                made.focusable().tab_stop(lively(cx)).cursor_pointer().hover(move |style| style.border_color(colors.line_strong)).on_activate(move |_, window, cx| {
                    let _ = this.update(cx, |this, cx| this.listen(key.clone(), revision, window, cx));
                })
            })
            .when_some(focus, |made, focus| made.track_focus(&focus));
        div().flex().items_center().gap(theme.space(Size::Xs)).children(clear).child(keys).into_any_element()
    }
}
