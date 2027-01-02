mod autofocus;
mod words;

use std::{cell::Cell, rc::Rc};

use gpui::{AppContext, Context, Div, Entity, EventEmitter, FocusHandle, Focusable, InteractiveElement, IntoElement, KeyDownEvent, KeyUpEvent, ParentElement, Render, Role, SharedString, Stateful, StatefulInteractiveElement, Styled, Subscription, Task, Window, div, prelude::FluentBuilder, transparent_black};
use gpui_base::input::{Escape, Input as Editor, InputAccessibility, InputEditorStyle, InputEvent, InputState, MoveDown, MoveUp, Undo};

use crate::{button::Button, control::{Cut, Draw, Edged, FADED, Lettered, even_digits, ring_width}, icon::Icon, paste_hold::InTurn, shortcut, theme::{Radius, Size, Theme, Tone, unit}, words::Word};

pub use crate::shortcut::{EditorFocus, editor_focus, undo_passes_to_page};
pub use crate::shortcut::picking::{MenuActivity, MenuSample};
pub use autofocus::Autofocus;
pub use words::{InputKind, Limits, number_text};
pub(crate) use words::Past;

pub(crate) fn keeps_arrows(event: &KeyDownEvent, empty: bool) -> bool {
    let held = event.keystroke.modifiers;
    !empty && !(held.control || held.alt || held.platform) && matches!(event.keystroke.key.as_str(), "left" | "right" | "up")
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SendWhen {
    #[default]
    Pause,
    Every,
    Enter,
    Leave,
}

#[derive(Clone, Default)]
pub struct InputSpec {
    pub name: SharedString,
    pub value: SharedString,
    pub placeholder: SharedString,
    pub kind: InputKind,
    pub limits: Limits,
    pub send: SendWhen,
    pub history: bool,
    pub autofocus: bool,
    pub escape_leaves: bool,
    pub max_chars: usize,
    pub disabled: bool,
    pub sealed: bool,
    pub wipes: bool,
    pub before: Option<Draw>,
    pub after: Option<Draw>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum InputSent {
    Text(SharedString),
    Entered(SharedString),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Told {
    SpaceUp,
    Reset,
}

pub struct Input {
    spec: InputSpec,
    autofocus: Option<Autofocus>,
    state: Entity<InputState>,
    past: Past,
    sent: SharedString,
    offered: Option<SharedString>,
    waiting: Option<Task<()>>,
    problem: Option<Word>,
    shown: bool,
    applied: (bool, bool),
    edited: Rc<Cell<bool>>,
    focused_dirty: bool,
    setting: bool,
    most: Rc<Cell<usize>>,
    _heard: Vec<Subscription>,
}

impl EventEmitter<InputSent> for Input {}

impl EventEmitter<Told> for Input {}

impl Focusable for Input {
    fn focus_handle(&self, cx: &gpui::App) -> FocusHandle {
        self.state.focus_handle(cx)
    }
}

pub(crate) fn looks(theme: &Theme, role: Role, name: &SharedString, placeholder: &SharedString) -> (InputAccessibility, InputEditorStyle) {
    let colors = theme.colors;
    let accessibility = InputAccessibility::new(Some(role)).with_label(Some(name.clone())).with_placeholder(Some(placeholder.clone())).with_value_exposed(role != Role::PasswordInput);
    (accessibility, InputEditorStyle { foreground: colors.text, muted_foreground: colors.faint, selection: colors.selection, caret: colors.accent, ..InputEditorStyle::default() })
}

pub(crate) fn search_state(window: &mut Window, cx: &mut Context<InputState>) -> InputState {
    let state = InputState::new(window, cx);
    shortcut::input(&state, true, window, cx);
    state
}

pub(crate) fn dress(state: &Entity<InputState>, theme: &Theme, name: &SharedString, placeholder: &SharedString, secret: bool, cx: &mut gpui::App) {
    let (accessibility, style) = looks(theme, if secret { Role::PasswordInput } else { Role::TextInput }, name, placeholder);
    state.update(cx, |state, _| {
        state.set_accessibility(accessibility);
        state.set_editor_style(style);
    });
}

pub(crate) fn shut(role: Role, name: &SharedString, placeholder: &SharedString, value: SharedString) -> Stateful<Div> {
    div()
        .id("shut")
        .role(role)
        .aria_label(name.clone())
        .aria_placeholder(placeholder.clone())
        .aria_disabled(true)
        .when(role != Role::PasswordInput, |made| made.aria_value(value))
}

impl Input {
    pub fn new(spec: InputSpec, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let most = Rc::new(Cell::new(spec.max_chars));
        let limit = Rc::clone(&most);
        let long = Rc::new(Cell::new(spec.value.chars().count()));
        let before = Rc::clone(&long);
        let state = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(spec.placeholder.clone())
                .default_value(spec.value.clone())
                .masked(spec.kind == InputKind::Password)
                .validate(move |text, _| limit.get() == 0 || text.chars().count() <= limit.get().max(before.get()))
        });
        let heard = vec![
            cx.subscribe_in(&state, window, |this, _, event: &InputEvent, window, cx| this.hear(event, window, cx)),
            cx.observe(&state, move |_, state, cx| {
                long.set(state.read(cx).value().chars().count());
                cx.notify();
            }),
        ];
        let (sent, applied) = (spec.value.clone(), (false, spec.kind == InputKind::Password));
        Self { spec, autofocus: None, state, past: Past::default(), sent, offered: None, waiting: None, problem: None, shown: false, applied, edited: Rc::new(Cell::new(false)), focused_dirty: false, setting: false, most, _heard: heard }
    }

    pub fn text(&self, cx: &gpui::App) -> SharedString {
        self.state.read(cx).value()
    }

    pub(crate) fn sent(&self) -> &SharedString {
        &self.sent
    }

    pub(crate) fn tidied(&self, cx: &gpui::App) -> Option<String> {
        if self.spec.disabled || matches!(self.spec.send, SendWhen::Enter | SendWhen::Leave) {
            return None;
        }
        let text = self.settled(cx)?;
        self.spec.kind.tidy(&text, &self.spec.limits).ok()
    }

    pub(crate) fn unsent(&self, cx: &gpui::App) -> Option<SharedString> {
        self.tidied(cx).filter(|text| *text != self.sent.as_ref()).map(Into::into)
    }

    pub(crate) fn held(&self, cx: &gpui::App) -> Option<SharedString> {
        let text = self.settled(cx)?;
        (!self.spec.disabled && !text.is_empty() && text != self.sent).then_some(text)
    }

    pub fn set_text(&mut self, text: impl Into<SharedString>, window: &mut Window, cx: &mut Context<Self>) {
        let text = text.into();
        self.waiting = None;
        self.problem = None;
        self.sent = text.clone();
        self.offered = None;
        self.setting = true;
        self.edited.set(false);
        self.focused_dirty = false;
        self.state.update(cx, |state, cx| state.set_value(text, window, cx));
        self.setting = false;
        self.edited.set(false);
        self.focused_dirty = false;
        cx.emit(Told::Reset);
        cx.notify();
    }

    pub fn insert(&mut self, text: impl Into<SharedString>, window: &mut Window, cx: &mut Context<Self>) {
        let text = text.into();
        self.state.update(cx, |state, cx| state.insert(text, window, cx));
    }

    pub fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(request) = &self.autofocus {
            request.cancel(window);
        }
        self.state.update(cx, |state, cx| state.focus(window, cx));
    }

    pub fn is_focused(&self, window: &Window, cx: &gpui::App) -> bool {
        self.state.focus_handle(cx).is_focused(window)
    }

    pub(crate) fn take_all(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.focus(window, cx);
        self.state.update(cx, |state, cx| state.select_all(window, cx));
    }

    pub fn respec(&mut self, spec: InputSpec, window: &mut Window, cx: &mut Context<Self>) {
        if spec.disabled || self.spec.send != spec.send {
            self.waiting = None;
        }
        if spec.placeholder != self.spec.placeholder {
            let placeholder = spec.placeholder.clone();
            self.state.update(cx, |state, cx| state.set_placeholder(placeholder, window, cx));
        }
        self.most.set(spec.max_chars);
        self.spec = InputSpec { value: self.spec.value.clone(), ..spec };
        cx.notify();
    }

    pub fn settled(&self, cx: &gpui::App) -> Option<SharedString> {
        (!self.state.read(cx).is_composing()).then(|| self.text(cx))
    }

    #[cfg(test)]
    pub(crate) fn mark_composing(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        use gpui::EntityInputHandler;
        self.state.update(cx, |state, cx| state.replace_and_mark_text_in_range(None, text, None, window, cx));
    }

    pub fn with_autofocus(mut self, request: Autofocus) -> Self {
        self.autofocus = Some(request);
        self
    }

    pub fn wants_focus(&self) -> bool {
        self.spec.autofocus && !self.spec.disabled
    }

    pub(crate) fn offer(&mut self, text: SharedString, window: &mut Window, cx: &mut Context<Self>) {
        let now = self.text(cx);
        if now == self.sent && now != text {
            if !self.focused_dirty && !self.state.read(cx).is_composing() && self.problem.is_none() {
                self.set_text(text, window, cx);
            } else {
                self.offered = Some(text);
            }
        } else {
            self.offered = None;
        }
    }

    fn accept(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = self.offered.take() {
            self.set_text(text, window, cx);
        }
    }

    pub(crate) fn composing(&self, window: &Window, cx: &gpui::App) -> bool {
        let state = self.state.read(cx);
        state.is_composing() && state.focus_handle(cx).is_focused(window)
    }

    pub fn problem(&self) -> Option<Word> {
        self.problem
    }

    fn hear(&mut self, event: &InputEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            InputEvent::Change => {
                if !self.setting {
                    self.edited.set(true);
                    self.focused_dirty = true;
                }
                if let Some(request) = &self.autofocus && self.state.focus_handle(cx).is_focused(window) {
                    request.cancel(window);
                }
                self.past.stay();
                self.changed(window, cx);
            }
            InputEvent::PressEnter { .. } => self.enter(window, cx),
            InputEvent::Blur if self.spec.disabled || self.state.read(cx).is_composing() => {}
            InputEvent::Blur => {
                self.focused_dirty = false;
                if self.spec.send != SendWhen::Enter {
                    self.hand_over(cx);
                }
                self.tidy(window, cx);
                self.accept(window, cx);
            }
            InputEvent::Focus => {
                self.focused_dirty = false;
                cx.notify();
            }
        }
    }

    fn changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.problem = None;
        self.offered = None;
        if self.spec.disabled || self.state.read(cx).is_composing() {
            return;
        }
        self.waiting = None;
        match self.spec.send {
            SendWhen::Every => self.hand_over(cx),
            SendWhen::Pause => {
                let pause = Theme::of(cx).motion.typing;
                self.waiting = Some(cx.spawn_in(window, async move |this, cx| {
                    loop {
                        cx.background_executor().timer(pause).await;
                        let waits = this.update(cx, |this, cx| {
                            if this.spec.disabled || this.spec.send != SendWhen::Pause {
                                return false;
                            }
                            let composing = this.state.read(cx).is_composing();
                            if !composing {
                                this.hand_over(cx);
                            }
                            composing
                        });
                        if !waits.unwrap_or(false) {
                            break;
                        }
                    }
                }));
            }
            SendWhen::Enter | SendWhen::Leave => {}
        }
        cx.notify();
    }

    fn hand_over(&mut self, cx: &mut Context<Self>) {
        if self.spec.disabled || self.spec.send == SendWhen::Enter || self.state.read(cx).is_composing() {
            return;
        }
        self.waiting = None;
        match self.spec.kind.tidy(&self.text(cx), &self.spec.limits) {
            Ok(text) => {
                self.problem = None;
                if self.sent != text.as_str() {
                    self.sent = text.into();
                    cx.emit(InputSent::Text(self.sent.clone()));
                }
            }
            Err(problem) => self.problem = Some(problem),
        }
        cx.notify();
    }

    fn enter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.spec.disabled || self.state.read(cx).is_composing() {
            return;
        }
        self.waiting = None;
        match self.spec.kind.tidy(&self.text(cx), &self.spec.limits) {
            Ok(text) => {
                if self.spec.history && self.spec.kind != InputKind::Password {
                    self.past.add(&text);
                }
                self.sent = text.clone().into();
                cx.emit(InputSent::Entered(text.into()));
                self.tidy(window, cx);
            }
            Err(problem) => self.problem = Some(problem),
        }
        cx.notify();
    }

    fn tidy(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let now = self.text(cx);
        if let Ok(text) = self.spec.kind.tidy(&now, &self.spec.limits)
            && text != now.as_str()
        {
            self.put(text, window, cx);
        }
    }

    fn put(&self, text: String, window: &mut Window, cx: &mut Context<Self>) {
        self.state.update(cx, |state, cx| state.set_value(text, window, cx));
    }

    fn walk(&mut self, up: bool, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.spec.disabled || self.state.read(cx).is_composing() {
            return false;
        }
        self.accept(window, cx);
        let now = self.text(cx);
        if let Some(text) = self.spec.kind.stepped(&now, &self.spec.limits, if up { 1.0 } else { -1.0 }) {
            self.put(text, window, cx);
            self.changed(window, cx);
            return true;
        }
        if !self.spec.history {
            return false;
        }
        let found = if up { self.past.older(&now) } else { self.past.newer() };
        if let Some(text) = found {
            self.put(text, window, cx);
            self.changed(window, cx);
        }
        true
    }

    fn clear(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.spec.send != SendWhen::Every || self.spec.escape_leaves || self.spec.disabled || self.state.read(cx).is_composing() || self.text(cx).is_empty() {
            return false;
        }
        self.put(String::new(), window, cx);
        self.changed(window, cx);
        true
    }

    fn steppers(&self, theme: &Theme, cx: &mut Context<Self>) -> gpui::Div {
        let this = cx.entity().downgrade();
        let one = move |id: &'static str, icon: &'static str, word: Word, up: bool| {
            let this = this.clone();
            let name: SharedString = format!("{} {}", word.text(theme.lang), self.spec.name).into();
            Button::icon_only(id, icon, name).size(Size::Xs).repeats().disabled(self.spec.disabled).on_press(move |window, cx| {
                let _ = this.update(cx, |this, cx| this.walk(up, window, cx));
            })
        };
        div().flex().flex_none().child(one("less", "minus", Word::Decrease, false)).child(one("more", "plus", Word::Increase, true))
    }
}

impl Render for Input {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::of(cx);
        let colors = theme.colors;
        if !crate::theme::lively(cx) {
            let text = self.text(cx);
            let empty = text.is_empty();
            let secret = self.spec.kind == InputKind::Password;
            let shown = if empty { self.spec.placeholder.clone() } else if secret { "•".repeat(text.chars().count()).into() } else { text };
            return div()
                .w_full().min_w_0().flex().items_center().gap(theme.space(Size::S))
                .rounded(theme.radius(Radius::Medium)).bg(colors.sunken).px(theme.space(Size::M)).h(theme.control_height(Size::M))
                .when(self.spec.disabled, |made| made.opacity(FADED))
                .when_some(self.spec.before.clone(), |made, before| made.child(before(window, cx)))
                .child(div().flex_1().min_w_0().cut().when(empty, |made| made.text_color(colors.faint)).child(shown))
                .when(secret && !self.spec.sealed, |made| made.child(Icon::new("eye").size(Size::Xs)))
                .when(self.spec.kind == InputKind::Number, |made| made.child(self.steppers(&theme, cx)))
                .when_some(self.spec.after.clone(), |made, after| made.child(after(window, cx)))
                .into_any_element();
        }
        let edited = Rc::clone(&self.edited);
        self.state.update(cx, |state, cx| shortcut::input_with_history(state, false, edited, window, cx));
        let secret = self.spec.kind == InputKind::Password;
        dress(&self.state, &theme, &self.spec.name, &self.spec.placeholder, secret, cx);
        let off = self.spec.disabled;
        let masked = secret && (!self.shown || self.spec.sealed);
        if std::mem::replace(&mut self.applied, (off, masked)) != (off, masked) {
            self.state.update(cx, |state, cx| {
                state.set_disabled(off, cx);
                state.set_masked(masked, window, cx);
            });
        }
        let focused = self.state.focus_handle(cx).is_focused(window);
        let bad = self.problem.is_some();
        let edge = if bad { colors.danger } else if focused { colors.focus } else { transparent_black() };
        let caps = secret && focused && window.capslock().on;
        let words = self.problem.map(|word| word.shared(theme.lang)).or_else(|| caps.then(|| Word::CapsLock.shared(theme.lang)));
        let shut = off.then(|| {
            self.state.update(cx, |state, _| state.set_accessibility(InputAccessibility::new(None)));
            shut(if secret { Role::PasswordInput } else { Role::TextInput }, &self.spec.name, &self.spec.placeholder, self.state.read(cx).value())
        });
        let numeric = matches!(self.spec.kind, InputKind::Number | InputKind::Time);
        let (before, after) = (self.spec.before.clone(), self.spec.after.clone());
        let wipe = (self.spec.wipes && !off && !self.text(cx).is_empty()).then(|| {
            let this = cx.entity().downgrade();
            Button::icon_only("wipe", "x", format!("{} {}", Word::Clear.text(theme.lang), self.spec.name)).size(Size::Xs).on_press(move |window, cx| {
                let _ = this.update(cx, |this, cx| {
                    this.set_text("", window, cx);
                    this.focus(window, cx);
                    cx.emit(InputSent::Text(SharedString::default()));
                });
            })
        });
        let eye = (secret && !self.spec.sealed).then(|| {
            let this = cx.entity().downgrade();
            let (icon, word) = if self.shown { ("eye-off", Word::HidePassword) } else { ("eye", Word::ShowPassword) };
            Button::icon_only("eye", icon, word.shared(theme.lang)).size(Size::Xs).disabled(off).on_press(move |_, cx| {
                let _ = this.update(cx, |this, cx| {
                    this.shown = !this.shown;
                    cx.notify();
                });
            })
        });

        div()
            .id(("input", cx.entity_id()))
            .relative()
            .map(|made| {
                let wants = self.wants_focus();
                if wants {
                    self.autofocus.get_or_insert_default();
                }
                made.when_some(self.autofocus.as_ref(), |made, request| request.track(made, &self.state, wants, window, cx))
            })
            .w_full()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(unit(3.0))
            .pasted_in_turn()
            .capture_action(cx.listener(|this, _: &MoveUp, window, cx| {
                if this.walk(true, window, cx) {
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(|this, _: &MoveDown, window, cx| {
                if this.walk(false, window, cx) {
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(|this, _: &Escape, window, cx| {
                if this.state.read(cx).is_composing() {
                    this.state.update(cx, |state, cx| {
                        use gpui::EntityInputHandler;
                        state.unmark_text(window, cx);
                    });
                    cx.stop_propagation();
                    return;
                }
                if this.clear(window, cx) {
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(|this, _: &Undo, _, cx| {
                let state = this.state.read(cx);
                if !this.edited.get() && !state.is_composing() && state.value().is_empty() {
                    cx.stop_propagation();
                }
            }))
            .on_key_up(cx.listener(|_, event: &KeyUpEvent, _, cx| {
                if event.keystroke.key == "space" {
                    cx.emit(Told::SpaceUp);
                }
            }))
            .on_key_down(cx.listener(|this, event, _, cx| {
                if keeps_arrows(event, this.text(cx).is_empty()) {
                    cx.stop_propagation();
                }
            }))
            .child(
                div()
                    .w_full()
                    .h(theme.control_height(Size::M))
                    .flex()
                    .items_center()
                    .gap(theme.space(Size::S))
                    .px(theme.space(Size::M))
                    .rounded(theme.radius(Radius::Medium))
                    .border(ring_width(&theme))
                    .border_color(edge)
                    .when(!bad && !focused, |made| made.edged(colors.edge))
                    .bg(colors.sunken)
                    .when(off, |made| made.opacity(FADED))
                    .when_some(before, |made, before| made.child(div().flex_none().child(before(window, cx))))
                    .child(div().flex_1().min_w_0().when(numeric, |made| made.font_features(even_digits())).child(match shut {
                        Some(shut) => shut.w_full().child(Editor::new(&self.state)).into_any_element(),
                        None => Editor::new(&self.state).into_any_element(),
                    }))
                    .when(caps, |made| made.child(Icon::new("arrow-big-up").size(Size::S).paint(Tone::Warn)))
                    .children(wipe)
                    .children(eye)
                    .when(self.spec.kind == InputKind::Number, |made| made.child(self.steppers(&theme, cx)))
                    .when_some(after, |made, after| made.child(div().flex_none().child(after(window, cx)))),
            )
            .when_some(words, |made, words| {
                made.child(
                    div()
                        .id("problem")
                        .role(if bad { Role::Alert } else { Role::Status })
                        .aria_label(words.clone())
                        .px(theme.space(Size::M))
                        .sized(&theme, Size::Xs)
                        .text_color(if bad { colors.danger } else { colors.warn })
                        .child(words),
                )
            })
            .into_any_element()
    }
}

pub fn draw(made: impl Fn(&mut Window, &mut gpui::App) -> gpui::AnyElement + 'static) -> Draw {
    Rc::new(made)
}

#[cfg(test)]
mod tests;
