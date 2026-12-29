use gpui::{AnyElement, Context, FocusHandle, InteractiveElement, IntoElement, Keystroke, ParentElement, Role, SharedString, StatefulInteractiveElement, Styled, Subscription, Window, div, prelude::FluentBuilder};

use crate::{badge::{Badge, BadgeKind, Keys}, button::{Button, ButtonStyle}, control::{Edged, FADED, Ring}, shortcut, theme::{lively, Radius, Size, Theme, Tone, unit}, words::Word};

use super::{Control, Field, Form, FormListening, Value};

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
    fn listen(&mut self, key: SharedString, window: &mut Window, cx: &mut Context<Self>) {
        self.unlisten(window, cx);
        let focus = cx.focus_handle();
        let left = cx.on_blur(&focus, window, |this, window, cx| this.unlisten(window, cx));
        window.focus(&focus, cx);
        let this = cx.entity().downgrade();
        shortcut::catch(cx.entity_id(), Some(std::rc::Rc::new(move |pressed: &Keystroke, window: &mut Window, cx: &mut gpui::App| this.update(cx, |this, cx| this.hear_keys(pressed, window, cx)).unwrap_or_default())), window, cx);
        self.listening = Some(Listening { key: key.clone(), focus, trouble: None, _left: left });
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

    fn hear_keys(&mut self, pressed: &Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(key) = self.listening.as_ref().filter(|listening| listening.focus.is_focused(window)).map(|listening| listening.key.clone()) else {
            return false;
        };
        let trouble = match caught(pressed, cx) {
            Caught::Keys(keys) => {
                self.unlisten(window, cx);
                self.change(&key, Value::Text(keys.into()), cx);
                return true;
            }
            Caught::Clear => {
                self.unlisten(window, cx);
                self.change(&key, Value::Text(SharedString::default()), cx);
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

    pub(super) fn trouble(&self, field: &Field, theme: &Theme) -> SharedString {
        let mine = self.listening.as_ref().filter(|listening| listening.key == field.key);
        match (mine, &field.control) {
            (Some(listening), _) => listening.trouble.map(|word| naming(word.text(theme.lang))).unwrap_or_default(),
            (None, Control::Shortcut { trouble, .. }) => trouble.clone(),
            _ => field.wrong.clone(),
        }
    }

    pub(super) fn shortcut(&mut self, field: &Field, value: &SharedString, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let colors = theme.colors;
        let off = !field.blocked.is_empty();
        let focus = self.listening.as_ref().filter(|listening| listening.key == field.key).map(|listening| listening.focus.clone());
        let on = focus.is_some();
        let words = if on { Word::PressKeys.shared(theme.lang) } else if value.is_empty() { Word::NotSet.shared(theme.lang) } else { value.clone() };
        let (this, key) = (cx.entity().downgrade(), field.key.clone());
        let clear = (!off && !on && !value.is_empty()).then(|| {
            let (this, key) = (this.clone(), key.clone());
            Button::icon_only("clear", "x", format!("{} {}", Word::Clear.text(theme.lang), field.title)).size(Size::S).style(ButtonStyle::Ghost).on_press(move |_, cx| {
                let _ = this.update(cx, |this, cx| this.change(&key, Value::Text(SharedString::default()), cx));
            })
        });
        let trouble = self.trouble(field, theme);
        let keys = div()
            .id("control")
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
            .when_some(focus, |made, focus| made.track_focus(&focus))
            .when(!off && !on, |made| {
                made.focusable().tab_stop(lively(cx)).cursor_pointer().hover(move |style| style.border_color(colors.line_strong)).on_click(move |_, window, cx| {
                    let _ = this.update(cx, |this, cx| this.listen(key.clone(), window, cx));
                })
            });
        div().flex().items_center().gap(theme.space(Size::Xs)).children(clear).child(keys).into_any_element()
    }
}
