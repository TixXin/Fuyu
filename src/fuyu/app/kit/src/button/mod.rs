mod escape;

pub use escape::ConfirmEscape;

use std::{rc::Rc, time::Duration};

use gpui::{App, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, RenderOnce, Role, SharedString, StatefulInteractiveElement, Styled, Task, WeakEntity, Window, accesskit::Live, div, prelude::FluentBuilder, relative};

use crate::{badge::{Badge, BadgeKind}, control::{Cut, Edged, FADED, Lettered, Press, Ring, Tip, clock}, icon::{Icon, IconSource}, reach::Reached, shortcut::{self, Shortcut}, theme::{circles, glassy, lively, Radius, Size, Theme, Tone, unit}, words::Word};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ButtonStyle {
    #[default]
    Plain,
    Primary,
    Ghost,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ShortcutMode {
    Window,
    Hint,
    Unseen,
}

#[derive(Clone, PartialEq, Eq)]
struct ButtonShortcut {
    text: SharedString,
    mode: ShortcutMode,
}

#[derive(IntoElement)]
pub struct Button {
    id: gpui::ElementId,
    label: SharedString,
    icon: Option<IconSource>,
    icon_only: bool,
    style: ButtonStyle,
    tone: Tone,
    size: Size,
    busy: bool,
    disabled: bool,
    wide: bool,
    shortcut: Option<ButtonShortcut>,
    confirm: Option<SharedString>,
    confirm_name: Option<SharedString>,
    on_confirm_escape: Option<escape::Callback>,
    delay: Duration,
    name: SharedString,
    tooltip: bool,
    more: SharedString,
    repeats: bool,
    settles: bool,
    expanded: Option<bool>,
    focus: Option<gpui::FocusHandle>,
    on_press: Option<Press>,
}

#[derive(PartialEq)]
struct Question {
    label: SharedString,
    name: SharedString,
    prompt: SharedString,
    confirm_name: Option<SharedString>,
    shortcut: Option<ButtonShortcut>,
}

#[derive(Default)]
pub(crate) struct Pressing {
    pub shortcut: Option<Shortcut>,
    pub shortcut_layer: Option<gpui::EntityId>,
    pub press: Option<Press>,
    question: Option<Question>,
    asking: Option<Task<()>>,
    escape: Option<Box<escape::Target>>,
    ready: bool,
    waiting: Option<Task<()>>,
    last: Option<Duration>,
    born: Option<Duration>,
    pub keys_from: Duration,
}

impl Pressing {
    pub(crate) fn asking(&self) -> bool {
        self.asking.is_some()
    }

    pub(crate) fn cancel(&mut self, cx: &mut Context<Self>) {
        self.asking = None;
        self.last = None;
        cx.notify();
    }
}

impl Button {
    pub fn undo(id: impl Into<gpui::ElementId>, label: impl Into<SharedString>, keys: impl Into<SharedString>) -> Self {
        Self::new(id, label).icon("undo-2").style(ButtonStyle::Ghost).size(Size::S).shortcut(keys)
    }

    pub fn new(id: impl Into<gpui::ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            icon: None,
            icon_only: false,
            style: ButtonStyle::Plain,
            tone: Tone::Plain,
            size: Size::M,
            busy: false,
            disabled: false,
            wide: false,
            shortcut: None,
            confirm: None,
            confirm_name: None,
            on_confirm_escape: None,
            delay: Duration::ZERO,
            name: SharedString::default(),
            tooltip: true,
            more: SharedString::default(),
            repeats: false,
            settles: false,
            expanded: None,
            focus: None,
            on_press: None,
        }
    }

    pub fn icon_only(id: impl Into<gpui::ElementId>, icon: impl Into<IconSource>, name: impl Into<SharedString>) -> Self {
        let name = name.into();
        Self { icon: Some(icon.into()), icon_only: true, style: ButtonStyle::Ghost, name: name.clone(), ..Self::new(id, name) }
    }

    pub fn icon(mut self, icon: impl Into<IconSource>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    pub fn style(mut self, style: ButtonStyle) -> Self {
        self.style = style;
        self
    }

    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }

    pub fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }

    pub fn busy(mut self, busy: bool) -> Self {
        self.busy = busy;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn wide(mut self, wide: bool) -> Self {
        self.wide = wide;
        self
    }

    fn with_shortcut(mut self, text: SharedString, mode: ShortcutMode) -> Self {
        self.shortcut = (!text.trim().is_empty()).then_some(ButtonShortcut { text, mode });
        self
    }

    pub fn shortcut(self, shortcut: impl Into<SharedString>) -> Self {
        self.with_shortcut(shortcut.into(), ShortcutMode::Window)
    }

    pub fn shortcut_hint(self, shortcut: impl Into<SharedString>) -> Self {
        self.with_shortcut(shortcut.into(), ShortcutMode::Hint)
    }

    pub(crate) fn unseen_shortcut(self, shortcut: impl Into<SharedString>) -> Self {
        self.with_shortcut(shortcut.into(), ShortcutMode::Unseen)
    }

    pub fn confirm(mut self, label: impl Into<SharedString>) -> Self {
        self.confirm = Some(label.into());
        self
    }

    pub fn confirm_name(mut self, name: impl Into<SharedString>) -> Self {
        let name = name.into();
        self.confirm_name = (!name.trim().is_empty()).then_some(name);
        self
    }

    pub fn delay(mut self, delay: Duration) -> Self {
        self.delay = delay;
        self
    }

    pub fn name(mut self, name: impl Into<SharedString>) -> Self {
        self.name = name.into();
        self
    }

    pub fn explain(mut self, more: impl Into<SharedString>) -> Self {
        self.more = more.into();
        self
    }

    pub fn without_tooltip(mut self) -> Self {
        self.tooltip = false;
        self
    }

    pub fn repeats(mut self) -> Self {
        self.repeats = true;
        self
    }

    pub fn expanded(mut self, expanded: bool) -> Self {
        self.expanded = Some(expanded);
        self
    }

    pub(crate) fn track_focus(mut self, focus: gpui::FocusHandle) -> Self {
        self.focus = Some(focus);
        self
    }

    pub fn shortcut_settles(mut self, settles: bool) -> Self {
        self.settles = settles;
        self
    }

    pub fn on_press(mut self, press: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_press = Some(Rc::new(press));
        self
    }

    fn pressed(&self, state: WeakEntity<Pressing>, theme: &Theme) -> Press {
        let gap = theme.motion.press_gap;
        let patience = theme.motion.confirm;
        let (repeats, press) = (self.repeats, self.on_press.clone());
        Rc::new(move |window, cx| {
            let now = clock(cx);
            let act = state.update(cx, |state, cx| {
                if !repeats && state.last.is_some_and(|last| now.saturating_sub(last) < gap) {
                    return false;
                }
                state.last = Some(now);
                if state.question.is_some() && !state.asking() {
                    if let Some(target) = &mut state.escape {
                        target.cancelled = None;
                    }
                    state.asking = Some(cx.spawn(async move |state, cx| {
                        cx.background_executor().timer(patience).await;
                        let _ = state.update(cx, Pressing::cancel);
                    }));
                    shortcut::asked(cx.weak_entity(), window, cx);
                    cx.notify();
                    return false;
                }
                if state.asking.take().is_some() {
                    cx.notify();
                }
                true
            });
            if act.unwrap_or(false) && let Some(press) = &press {
                press(window, cx);
            }
        })
    }

    fn bind(&self, theme: &Theme, window: &mut Window, cx: &mut App) -> (bool, bool, Option<Press>, Option<gpui::FocusHandle>) {
        let state = window.use_keyed_state((self.id.clone(), "press"), cx, |_, _| Pressing::default());
        let now = clock(cx);
        let delay = self.delay;
        let pressed = self.pressed(state.downgrade(), theme);
        let fresh = state.update(cx, |state, cx| {
            let born = *state.born.get_or_insert(now);
            let left = (born + delay).saturating_sub(now);
            state.ready = left.is_zero();
            if !state.ready && state.waiting.is_none() {
                state.waiting = Some(cx.spawn(async move |state, cx| {
                    cx.background_executor().timer(left).await;
                    let _ = state.update(cx, |state, cx| {
                        state.waiting = None;
                        cx.notify();
                    });
                }));
            }
            let live = state.ready && !self.disabled && !self.busy;
            let question = self.confirm.as_ref().map(|prompt| Question {
                label: self.label.clone(),
                name: self.name.clone(),
                prompt: prompt.clone(),
                confirm_name: self.confirm_name.clone(),
                shortcut: self.shortcut.clone(),
            });
            if state.asking() && (!live || state.question != question) {
                state.asking = None;
                state.last = None;
            }
            state.bind_escape(self, live, question.as_ref(), cx);
            state.question = question;
            let local = self.shortcut.as_ref()
                .filter(|keys| keys.mode != ShortcutMode::Hint)
                .map(|keys| &keys.text);
            let fresh = state.shortcut.is_none();
            if state.shortcut.as_ref().map(|(words, _)| words) != local {
                state.shortcut = local.and_then(|words| shortcut::read(words).map(|keys| (words.clone(), keys)));
            }
            state.shortcut_layer = local.and_then(|_| crate::theme::Scope::current_shortcut_layer(cx));
            state.press = live.then_some(pressed);
            state.keys_from = if self.settles { born + theme.motion.press_gap } else { born };
            fresh && state.shortcut.is_some()
        });
        if fresh {
            shortcut::button(state.downgrade(), window, cx);
        }
        let state = state.read(cx);
        let focus = state.escape.as_ref().map(|target| &target.focus).or(self.focus.as_ref());
        (state.asking(), state.ready, state.press.clone(), focus.cloned())
    }
}

impl RenderOnce for Button {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Theme::of(cx);
        let interactive = lively(cx) && !shortcut::is_measuring(window, cx);
        let (asking, ready, pressed, focus) = if interactive {
            self.bind(&theme, window, cx)
        } else {
            (false, self.delay.is_zero(), None, None)
        };
        let off = self.disabled || !ready;
        let holds = interactive && pressed.is_none() && self.on_press.is_some();
        let bare = self.icon_only && !asking;
        let circle = bare && circles(cx);
        let style = if circle && self.style == ButtonStyle::Ghost { ButtonStyle::Plain } else { self.style };

        let colors = theme.colors;
        let tone = if asking { Tone::Danger } else { self.tone };
        let toned = tone != Tone::Plain;
        let filled = style == ButtonStyle::Primary || asking;
        let (back, front) = if filled {
            let back = theme.fill(tone);
            (back, if tone == Tone::Danger { colors.on_danger } else if toned { crate::theme::best_on(back) } else { colors.on_accent })
        } else {
            let front = if toned { theme.tone(tone) } else if style == ButtonStyle::Ghost { colors.dim } else { colors.text };
            let back = if style == ButtonStyle::Ghost { gpui::transparent_black() } else if toned { theme.wash(tone) } else { colors.hover };
            (back, front)
        };
        let over = if filled { theme.thin(back, 0.88) } else if toned { theme.wash_more(tone, 0.24) } else { colors.press };
        let down = if filled { theme.thin(back, 0.76) } else if toned { theme.wash_more(tone, 0.32) } else { colors.press };
        let rest = if filled || style == ButtonStyle::Ghost { gpui::transparent_black() } else { colors.edge };
        let (rim, held) = if filled { (theme.rim(front), theme.rim(front)) } else { (colors.edge_over, colors.edge_on) };

        let glass = glassy(cx) && !theme.contrast && (filled || style != ButtonStyle::Ghost);
        let tint = |plain: gpui::Hsla, strength: f32| {
            if !glass {
                plain.into()
            } else if filled {
                crate::glass::fill(plain.opacity(0.74))
            } else if toned {
                crate::glass::fill(plain)
            } else {
                let pane = crate::glass::pane(&theme);
                crate::glass::fill(pane.opacity((pane.a * strength).min(1.0)))
            }
        };
        let (back, over, down): (gpui::Background, gpui::Background, gpui::Background) = (tint(back, 1.0), tint(over, 1.7), tint(down, 2.2));
        let gloss = if glass { crate::glass::gloss(&theme) } else { Vec::new() };

        let label = if asking {
            self.confirm.clone().filter(|label| !label.is_empty()).unwrap_or_else(|| Word::Confirm.shared(theme.lang))
        } else {
            self.label.clone()
        };
        let name = if self.name.is_empty() { &self.label } else { &self.name };
        let said = if asking { self.confirm_name.as_ref().unwrap_or(&label) } else { name };
        let height = theme.control_height(if circle { Size::M } else { self.size });
        let letters = match self.size {
            Size::Xs | Size::S => Size::S,
            Size::Xl => Size::L,
            _ => Size::M,
        };
        let picture = if self.busy {
            Some(Icon::new("loader-circle").spin(true))
        } else {
            self.icon.clone().map(Icon::new)
        }
        .map(|icon| icon.size(match self.size {
            Size::Xs => Size::Xs,
            Size::S | Size::None | Size::M => Size::S,
            Size::L => Size::M,
            Size::Xl => Size::L,
        }));
        let tip = if bare { name.clone() } else if self.name != self.label { self.name.clone() } else { SharedString::default() };
        let tip = match (tip.is_empty(), self.more.is_empty()) {
            (_, true) => tip,
            (true, false) => self.more.clone(),
            (false, false) => format!("{tip}\n{}", self.more).into(),
        };

        div()
            .id(self.id)
            .when(interactive, |made| made.role(Role::Button).aria_label(said.clone()))
            .when(asking, |made| made.a11y_synthetic_children(|tree| tree.parent_node().set_live(Live::Polite)))
            .aria_disabled(off)
            .when(self.busy, |made| made.aria_description(Word::Busy.shared(theme.lang)))
            .when_some(self.shortcut.as_ref(), |made, keys| made.aria_keyshortcuts(keys.text.clone()))
            .when_some(self.expanded, |made, expanded| made.aria_expanded(expanded))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .gap(unit(5.0))
            .h(height)
            .max_w(relative(1.0))
            .map(|made| if bare { made.w(height) } else { made.px(unit(if self.size == Size::Xs { 6.0 } else { 10.0 })) })
            .when(self.wide, |made| made.w_full())
            .rounded(theme.radius(if circle { Radius::Pill } else { Radius::Medium }))
            .ring(&theme)
            .map(|made| if glass { made.shadow(gloss.clone()) } else { made.edged(rest) })
            .bg(back)
            .text_color(front)
            .sized(&theme, letters)
            .font_weight(if style == ButtonStyle::Ghost { FontWeight::NORMAL } else { FontWeight::MEDIUM })
            .children(picture)
            .when(!bare, |made| made.child(div().min_w_0().cut().child(label)))
            .when_some(self.shortcut.filter(|keys| !bare && keys.mode != ShortcutMode::Unseen), |made, keys| {
                let badge = Badge::new(BadgeKind::Key(keys.text));
                let paint = if tone == Tone::Plain { Tone::Accent } else { tone };
                made.child(if filled { badge.paint(paint).solid() } else { badge })
            })
            .when(!self.more.is_empty(), |made| made.aria_description(self.more.clone()))
            .when(interactive && self.tooltip, |made| made.tip(tip, &theme))
            .when(off, |made| made.opacity(FADED))
            .when(interactive && !off, |made| made.focusable().tab_stop(true))
            .when_some(focus.as_ref(), |made, focus| made.track_focus(focus))
            .when(holds, |made| made.on_click(|_, _, cx| cx.stop_propagation()))
            .when_some(pressed, |made, pressed| {
                let read = Rc::clone(&pressed);
                made.reached(move |window, cx| read(window, cx))
                    .cursor_pointer()
                    .hover(move |style| if glass { style.bg(over).shadow(gloss) } else { style.bg(over).edged(rim) })
                    .active(move |style| style.bg(down).lined(3.0, held))
                    .on_click(move |_, window, cx| {
                        cx.stop_propagation();
                        pressed(window, cx);
                    })
            })
    }
}

#[cfg(test)]
mod tests;
