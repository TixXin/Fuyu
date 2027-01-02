mod pasted;

use std::rc::Rc;

use gpui::{App, AppContext, Context, Entity, EventEmitter, ExternalPaths, FocusHandle, Focusable, InteractiveElement, IntoElement, ParentElement, Render, Role, SharedString, StatefulInteractiveElement, Styled, Subscription, Task, Window, div, prelude::FluentBuilder, transparent_black};
use gpui_base::input::{Enter, Escape, InputAccessibility, InputEvent, MoveDown, MoveUp, Paste, Textarea as Editor, TextareaState};

use crate::{button::Button, control::{Draw, Edged, FADED, Lettered, ring_width}, icon::Icon, image::{Image, Source, Trouble}, input::{Autofocus, Past, SendWhen, keeps_arrows, looks, shut}, paste_hold::InTurn, shortcut, theme::{Radius, Size, Theme, Tone, unit}, words::Word};

pub use pasted::{KeepPicture, Pasted, keep_pictures};

const SIDE: f32 = 48.0;

#[derive(Clone)]
pub struct TextareaSpec {
    pub name: SharedString,
    pub value: SharedString,
    pub placeholder: SharedString,
    pub send: SendWhen,
    pub enter_submits: bool,
    pub fewest: usize,
    pub most: usize,
    pub pictures: usize,
    pub giving: Option<KeepPicture>,
    pub history: bool,
    pub autofocus: bool,
    pub max_chars: usize,
    pub disabled: bool,
    pub after: Option<Draw>,
}

impl Default for TextareaSpec {
    fn default() -> Self {
        Self {
            name: SharedString::default(),
            value: SharedString::default(),
            placeholder: SharedString::default(),
            send: SendWhen::Pause,
            enter_submits: false,
            fewest: 2,
            most: 8,
            pictures: 0,
            giving: None,
            history: false,
            autofocus: false,
            max_chars: 0,
            disabled: false,
            after: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum TextareaSent {
    Text(SharedString),
    Pictures(Vec<SharedString>),
    Given(Vec<SharedString>),
    Entered { text: SharedString, pictures: Vec<SharedString> },
}

enum Kept {
    Coming { _work: Task<()> },
    Here(SharedString),
    Failed(Trouble),
}

struct Held {
    number: usize,
    kept: Kept,
}

pub struct Textarea {
    spec: TextareaSpec,
    autofocus: Option<Autofocus>,
    state: Entity<TextareaState>,
    past: Past,
    sent: SharedString,
    waiting: Option<Task<()>>,
    pictures: Vec<Held>,
    count: usize,
    eager: bool,
    full: bool,
    applied: (bool, bool, usize, usize),
    good: (SharedString, usize),
    offered: Option<SharedString>,
    focused_dirty: bool,
    setting: bool,
    tail: String,
    _heard: Vec<Subscription>,
}

impl EventEmitter<TextareaSent> for Textarea {}

impl Focusable for Textarea {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.state.focus_handle(cx)
    }
}

impl TextareaSpec {
    fn enters(&self) -> bool {
        self.enter_submits || self.send == SendWhen::Enter
    }

    fn applied(&self) -> (bool, bool, usize, usize) {
        let fewest = self.fewest.max(1);
        (self.disabled, self.enters(), fewest, self.most.max(fewest))
    }
}

impl Textarea {
    pub fn new(spec: TextareaSpec, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let applied = spec.applied();
        let (off, enters, fewest, tallest) = applied;
        let state = cx.new(|cx| {
            let mut state = TextareaState::new(window, cx)
                .placeholder(spec.placeholder.clone())
                .default_value(spec.value.clone())
                .auto_grow(fewest, tallest)
                .submit_on_enter(enters);
            state.set_disabled(off, cx);
            state
        });
        let heard = vec![
            cx.subscribe_in(&state, window, |this, _, event: &InputEvent, window, cx| this.hear(event, window, cx)),
            cx.observe(&state, |_, _, cx| cx.notify()),
        ];
        let sent = spec.value.clone();
        let good = (spec.value.clone(), spec.value.len());
        Self { spec, autofocus: None, state, past: Past::default(), sent, waiting: None, pictures: Vec::new(), count: 0, eager: false, full: false, applied, good, offered: None, focused_dirty: false, setting: false, tail: String::new(), _heard: heard }
    }

    pub fn text(&self, cx: &App) -> SharedString {
        self.state.read(cx).value()
    }

    pub(crate) fn sent(&self) -> &SharedString {
        &self.sent
    }

    pub(crate) fn tidied(&self, cx: &App) -> Option<SharedString> {
        if self.spec.disabled || self.spec.send == SendWhen::Enter {
            return None;
        }
        self.settled(cx)
    }

    pub(crate) fn unsent(&self, cx: &App) -> Option<SharedString> {
        self.tidied(cx).filter(|text| *text != self.sent)
    }

    pub fn pictures(&self) -> Vec<SharedString> {
        self.pictures.iter().filter_map(|held| if let Kept::Here(key) = &held.kept { Some(key.clone()) } else { None }).collect()
    }

    pub fn set_text(&mut self, text: impl Into<SharedString>, window: &mut Window, cx: &mut Context<Self>) {
        let text = text.into();
        self.waiting = None;
        self.sent = text.clone();
        self.good = (text.clone(), text.len());
        self.offered = None;
        self.tail.clear();
        self.setting = true;
        self.focused_dirty = false;
        self.state.update(cx, |state, cx| state.set_value(text, window, cx));
        self.setting = false;
        self.focused_dirty = false;
        cx.notify();
    }

    pub fn set_pictures(&mut self, keys: impl IntoIterator<Item = SharedString>, cx: &mut Context<Self>) {
        self.eager = false;
        self.full = false;
        self.pictures = keys.into_iter().map(|key| Held { number: self.next(), kept: Kept::Here(key) }).collect();
        cx.notify();
    }

    pub fn clear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.set_text("", window, cx);
        self.set_pictures([], cx);
    }

    pub fn insert(&mut self, text: impl Into<SharedString>, window: &mut Window, cx: &mut Context<Self>) {
        let text = text.into();
        self.state.update(cx, |state, cx| state.insert(text, window, cx));
    }

    pub fn append(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.tail.push_str(text);
        if self.state.read(cx).is_composing() {
            return;
        }
        let tail = std::mem::take(&mut self.tail);
        self.state.update(cx, |state, cx| {
            let (chosen, end) = (state.selected_range(), state.value().len());
            state.set_selected_range(end..end, cx);
            state.insert(tail, window, cx);
            state.set_selected_range(chosen, cx);
        });
    }

    pub fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(request) = &self.autofocus {
            request.cancel(window);
        }
        self.state.update(cx, |state, cx| state.focus(window, cx));
    }

    pub fn respec(&mut self, spec: TextareaSpec, window: &mut Window, cx: &mut Context<Self>) {
        if spec.disabled || self.spec.send != spec.send {
            self.waiting = None;
            self.eager = false;
        }
        if spec.placeholder != self.spec.placeholder {
            let placeholder = spec.placeholder.clone();
            self.state.update(cx, |state, cx| state.set_placeholder(placeholder, window, cx));
        }
        let now = spec.applied();
        let before = std::mem::replace(&mut self.applied, now);
        if before != now {
            let (off, enters, fewest, most) = now;
            self.state.update(cx, |state, cx| {
                state.set_disabled(off, cx);
                state.set_submit_on_enter(enters, cx);
                state.set_auto_grow(fewest, most, cx);
            });
        }
        self.spec = TextareaSpec { value: self.spec.value.clone(), ..spec };
        cx.notify();
    }

    pub fn settled(&self, cx: &App) -> Option<SharedString> {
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
            if !self.focused_dirty && !self.state.read(cx).is_composing() {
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

    fn next(&mut self) -> usize {
        self.count += 1;
        self.count
    }

    fn hear(&mut self, event: &InputEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            InputEvent::Change => {
                if !self.setting {
                    self.focused_dirty = true;
                }
                if let Some(request) = &self.autofocus && self.state.focus_handle(cx).is_focused(window) {
                    request.cancel(window);
                }
                self.hold_back(window, cx);
                self.past.stay();
                self.changed(window, cx);
            }
            InputEvent::PressEnter { secondary, shift } => {
                if *secondary || (self.spec.enters() && !shift) {
                    self.enter(cx);
                }
            }
            InputEvent::Blur if self.spec.disabled || self.state.read(cx).is_composing() => {}
            InputEvent::Blur => {
                self.focused_dirty = false;
                if self.spec.send != SendWhen::Enter {
                    self.hand_over(cx);
                }
                self.accept(window, cx);
            }
            InputEvent::Focus => {
                self.focused_dirty = false;
                cx.notify();
            }
        }
    }

    fn hold_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let state = self.state.read(cx);
        if state.is_composing() {
            return;
        }
        let (text, cursor) = (state.value(), state.cursor());
        if self.spec.max_chars == 0 || text.chars().count() <= self.spec.max_chars.max(self.good.0.chars().count()) {
            self.good = (text, cursor);
            return;
        }
        let (text, cursor) = self.good.clone();
        self.state.update(cx, |state, cx| {
            state.set_value(text, window, cx);
            state.set_selected_range(cursor..cursor, cx);
        });
    }

    fn changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.eager = false;
        self.offered = None;
        if self.spec.disabled || self.state.read(cx).is_composing() {
            return;
        }
        if !self.tail.is_empty() {
            self.append("", window, cx);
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
        let text = self.text(cx);
        if self.sent != text {
            self.sent = text.clone();
            cx.emit(TextareaSent::Text(text));
        }
    }

    pub fn enter(&mut self, cx: &mut Context<Self>) {
        if self.spec.disabled || self.state.read(cx).is_composing() {
            return;
        }
        self.waiting = None;
        self.eager = self.pictures.iter().any(|held| matches!(held.kept, Kept::Coming { .. }));
        cx.notify();
        if self.eager {
            return;
        }
        let (text, pictures) = (self.text(cx), self.pictures());
        if self.spec.history {
            self.past.add(&text);
        }
        self.sent = text.clone();
        cx.emit(TextareaSent::Entered { text, pictures });
    }

    fn walk(&mut self, up: bool, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let state = self.state.read(cx);
        if !self.spec.history || self.spec.disabled || state.is_composing() {
            return false;
        }
        let (now, line) = (state.value(), state.cursor_position().line as usize);
        let last = now.matches('\n').count();
        let found = match up {
            true if line == 0 && (now.is_empty() || self.past.walking()) => self.past.older(&now),
            false if line == last && self.past.walking() => self.past.newer(),
            _ => return false,
        };
        if let Some(text) = found {
            self.state.update(cx, |state, cx| {
                let end = text.len();
                state.set_value(text, window, cx);
                state.set_selected_range(end..end, cx);
            });
            self.changed(window, cx);
        }
        true
    }

    fn paste(&mut self, cx: &mut Context<Self>) -> bool {
        if self.spec.pictures == 0 || self.spec.disabled {
            return false;
        }
        let found = cx.read_from_clipboard().map(|item| pasted::pictures(&item)).unwrap_or_default();
        self.add(found, cx)
    }

    fn add(&mut self, found: Vec<Pasted>, cx: &mut Context<Self>) -> bool {
        if found.is_empty() || self.spec.disabled {
            return false;
        }
        self.pictures.retain(|held| !matches!(held.kept, Kept::Failed(_)));
        let room = self.spec.pictures.saturating_sub(self.pictures.len());
        self.full = found.len() > room;
        for one in found.into_iter().take(room) {
            let number = self.next();
            let coming = pasted::keep(self.spec.giving.as_ref(), one, cx);
            let work = cx.spawn(async move |this, cx| {
                let done = coming.await;
                let _ = this.update(cx, |this, cx| this.kept(number, done, cx));
            });
            self.pictures.push(Held { number, kept: Kept::Coming { _work: work } });
        }
        cx.notify();
        true
    }

    fn kept(&mut self, number: usize, done: Result<SharedString, Trouble>, cx: &mut Context<Self>) {
        let Some(held) = self.pictures.iter_mut().find(|held| held.number == number) else {
            return;
        };
        let good = done.is_ok();
        held.kept = match done {
            Ok(key) => Kept::Here(key),
            Err(trouble) => Kept::Failed(trouble),
        };
        cx.notify();
        self.eager &= good;
        if self.spec.giving.is_some() {
            self.give(cx);
        } else if good {
            cx.emit(TextareaSent::Pictures(self.pictures()));
        }
        if self.eager {
            self.enter(cx);
        }
    }

    fn give(&mut self, cx: &mut Context<Self>) {
        let mut given = Vec::new();
        let mut waits = false;
        self.pictures.retain(|held| match &held.kept {
            Kept::Here(key) if !waits => {
                given.push(key.clone());
                false
            }
            kept => {
                waits |= matches!(kept, Kept::Coming { .. });
                true
            }
        });
        if !given.is_empty() {
            cx.emit(TextareaSent::Given(given));
        }
    }

    fn drop_picture(&mut self, number: usize, cx: &mut Context<Self>) {
        self.full = false;
        let gone = self.pictures.iter().position(|held| held.number == number).map(|at| self.pictures.remove(at));
        if self.spec.giving.is_some() {
            self.give(cx);
        } else if gone.is_some_and(|held| matches!(held.kept, Kept::Here(_))) {
            cx.emit(TextareaSent::Pictures(self.pictures()));
        }
        if self.eager {
            self.enter(cx);
        }
        cx.notify();
    }

    fn strip(&self, theme: &Rc<Theme>, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let shown: Vec<_> = self.pictures.iter().enumerate().map(|(at, held)| {
            let number = held.number;
            let name: SharedString = format!("{} {}", Word::Picture.text(theme.lang), at + 1).into();
            let this = cx.entity().downgrade();
            let remove = Button::icon_only("remove", "x", format!("{} {name}", Word::Remove.text(theme.lang))).size(Size::Xs).disabled(self.spec.disabled).on_press(move |_, cx| {
                let _ = this.update(cx, |this, cx| this.drop_picture(number, cx));
            });
            let empty = |icon: Icon, said: Word| div().id("state").role(Role::Image).aria_label(name.clone()).aria_description(said.shared(theme.lang)).size(unit(SIDE)).rounded(theme.radius(Radius::Small)).bg(theme.colors.hover).flex().items_center().justify_center().child(icon.size(Size::M)).into_any_element();
            let inner = match &held.kept {
                Kept::Here(key) if self.spec.giving.is_none() => Image::new("picture", Source::Key(key.clone()), name.clone()).width(SIDE).height(SIDE).radius(Radius::Small).into_any_element(),
                Kept::Here(_) | Kept::Coming { .. } => empty(Icon::new("loader-circle").spin(true).paint(Tone::Dim), Word::Loading),
                Kept::Failed(_) => empty(Icon::new("image-off").paint(Tone::Danger), Word::NotKept),
            };
            div().id(("held", number)).relative().flex_none().child(inner).child(div().absolute().top_0().right_0().rounded(theme.radius(Radius::Small)).bg(theme.thin(theme.colors.popup, 0.85)).child(remove))
        }).collect();
        div().flex().flex_wrap().gap(theme.space(Size::S)).pb(theme.space(Size::S)).children(shown)
    }
}

impl Render for Textarea {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::of(cx);
        let colors = theme.colors;
        if !crate::theme::lively(cx) {
            let text = self.text(cx);
            let empty = text.is_empty();
            let shown = if empty { self.spec.placeholder.clone() } else { text };
            let (_, _, fewest, most) = self.spec.applied();
            let line = theme.line_height(Size::M).to_pixels(window.rem_size());
            return div()
                .w_full().min_w_0().flex().flex_col()
                .rounded(theme.radius(Radius::Medium)).bg(colors.sunken).p(theme.space(Size::M))
                .when(self.spec.disabled, |made| made.opacity(FADED))
                .when(!self.pictures.is_empty(), |made| made.child(self.strip(&theme, cx)))
                .child(div().min_h(line * fewest as f32).max_h(line * most as f32).overflow_hidden().when(empty, |made| made.text_color(colors.faint)).child(shown))
                .when_some(self.spec.after.clone(), |made, after| made.child(after(window, cx)))
                .into_any_element();
        }
        let (accessibility, style) = looks(&theme, Role::MultilineTextInput, &self.spec.name, &self.spec.placeholder);
        self.state.update(cx, |state, cx| {
            shortcut::input(state, false, window, cx);
            state.set_accessibility(accessibility);
            state.set_editor_style(style);
        });
        let off = self.spec.disabled;
        let shut = off.then(|| {
            self.state.update(cx, |state, _| state.set_accessibility(InputAccessibility::new(None)));
            shut(Role::MultilineTextInput, &self.spec.name, &self.spec.placeholder, self.state.read(cx).value())
        });
        let takes = self.spec.pictures > 0 && !off;
        let focused = self.state.focus_handle(cx).is_focused(window);
        let edge = if focused { colors.focus } else { transparent_black() };
        let failed = self.pictures.iter().find_map(|held| if let Kept::Failed(trouble) = held.kept { Some(trouble) } else { None });
        let words = failed
            .map(|trouble| SharedString::from(format!("{} · {}", Word::NotKept.text(theme.lang), trouble.word().text(theme.lang))))
            .or_else(|| self.full.then(|| Word::PicturesFull.shared(theme.lang)));
        let after = self.spec.after.clone();
        div()
            .id(("textarea", cx.entity_id()))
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
                }
            }))
            .capture_action(cx.listener(|this, _: &Paste, _, cx| {
                if this.paste(cx) {
                    cx.stop_propagation();
                }
            }))
            .on_key_down(cx.listener(|this, event, _, cx| {
                if keeps_arrows(event, this.text(cx).is_empty()) {
                    cx.stop_propagation();
                }
            }))
            .on_action(|_: &Enter, _, _| ())
            .child(
                div()
                    .id("field")
                    .w_full()
                    .flex()
                    .flex_col()
                    .p(theme.space(Size::M))
                    .rounded(theme.radius(Radius::Medium))
                    .border(ring_width(&theme))
                    .border_color(edge)
                    .when(!focused, |made| made.edged(colors.edge))
                    .bg(colors.sunken)
                    .when(off, |made| made.opacity(FADED))
                    .when(takes, |made| {
                        let over = colors.accent;
                        made.can_drop(|dragged, _, _| dragged.downcast_ref::<ExternalPaths>().is_some_and(|paths| !pasted::files(paths).is_empty()))
                            .drag_over::<ExternalPaths>(move |style, _, _, _| style.border_color(over))
                            .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                                this.add(pasted::files(paths), cx);
                            }))
                    })
                    .when(!self.pictures.is_empty(), |made| made.child(self.strip(&theme, cx)))
                    .child(match shut {
                        Some(shut) => shut.w_full().child(Editor::new(&self.state)).into_any_element(),
                        None => div().w_full().child(Editor::new(&self.state)).into_any_element(),
                    })
                    .when_some(after, |made, after| made.child(div().pt(theme.space(Size::S)).child(after(window, cx)))),
            )
            .when_some(words, |made, words| {
                made.child(div().id("problem").role(Role::Alert).aria_label(words.clone()).px(theme.space(Size::M)).sized(&theme, Size::Xs).text_color(colors.danger).child(words))
            })
            .into_any_element()
    }
}

#[cfg(test)]
mod tests;
