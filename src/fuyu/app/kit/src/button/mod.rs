use std::{rc::Rc, time::Duration};

use gpui::{App, FontWeight, InteractiveElement, IntoElement, ParentElement, RenderOnce, Role, SharedString, StatefulInteractiveElement, Styled, Task, WeakEntity, Window, div, prelude::FluentBuilder, relative};

use crate::{badge::{Badge, BadgeKind}, control::{Edged, FADED, Lettered, Press, Ring, Tip, clock, plain_key}, icon::{Icon, IconSource}, shortcut::{self, Shortcut}, theme::{lively, Radius, Size, Theme, Tone, unit}, words::Word};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ButtonStyle {
    #[default]
    Plain,
    Primary,
    Ghost,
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
    shortcut: SharedString,
    unseen: bool,
    confirm: Option<SharedString>,
    delay: Duration,
    name: SharedString,
    repeats: bool,
    expanded: Option<bool>,
    on_press: Option<Press>,
}

#[derive(Default)]
pub(crate) struct Pressing {
    pub shortcut: Option<Shortcut>,
    pub press: Option<Press>,
    asking: Option<Task<()>>,
    ready: bool,
    waiting: Option<Task<()>>,
    last: Option<Duration>,
    born: Option<Duration>,
}

impl Button {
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
            shortcut: SharedString::default(),
            unseen: false,
            confirm: None,
            delay: Duration::ZERO,
            name: SharedString::default(),
            repeats: false,
            expanded: None,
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

    pub fn shortcut(mut self, shortcut: impl Into<SharedString>) -> Self {
        self.shortcut = shortcut.into();
        self
    }

    pub(crate) fn unseen_shortcut(mut self, shortcut: impl Into<SharedString>) -> Self {
        self.unseen = true;
        self.shortcut(shortcut)
    }

    pub fn confirm(mut self, label: impl Into<SharedString>) -> Self {
        self.confirm = Some(label.into());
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

    pub fn repeats(mut self) -> Self {
        self.repeats = true;
        self
    }

    pub fn expanded(mut self, expanded: bool) -> Self {
        self.expanded = Some(expanded);
        self
    }

    pub fn on_press(mut self, press: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_press = Some(Rc::new(press));
        self
    }

    fn pressed(&self, state: WeakEntity<Pressing>, theme: &Theme) -> Press {
        let gap = theme.motion.press_gap;
        let patience = theme.motion.confirm;
        let (confirm, repeats, press) = (self.confirm.is_some(), self.repeats, self.on_press.clone());
        Rc::new(move |window, cx| {
            let now = clock(cx);
            let act = state.update(cx, |state, cx| {
                if !repeats && state.last.is_some_and(|last| now.saturating_sub(last) < gap) {
                    return false;
                }
                state.last = Some(now);
                if confirm && state.asking.is_none() {
                    state.asking = Some(cx.spawn(async move |state, cx| {
                        cx.background_executor().timer(patience).await;
                        let _ = state.update(cx, |state, cx| {
                            state.asking = None;
                            cx.notify();
                        });
                    }));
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
}

impl RenderOnce for Button {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Theme::of(cx);
        let state = window.use_keyed_state((self.id.clone(), "press"), cx, |_, _| Pressing::default());
        let now = clock(cx);
        let interactive = lively(cx);
        let delay = self.delay;
        state.update(cx, |state, cx| {
            let born = *state.born.get_or_insert(now);
            let left = (born + delay).saturating_sub(now);
            state.ready = left.is_zero();
            if interactive && !state.ready && state.waiting.is_none() {
                state.waiting = Some(cx.spawn(async move |state, cx| {
                    cx.background_executor().timer(left).await;
                    let _ = state.update(cx, |state, cx| {
                        state.waiting = None;
                        cx.notify();
                    });
                }));
            }
        });
        let asking = state.read(cx).asking.is_some();
        let ready = state.read(cx).ready;
        let off = self.disabled || !ready;
        let live = interactive && !off && !self.busy;

        let pressed = self.pressed(state.downgrade(), &theme);
        let fresh = state.update(cx, |state, _| {
            if !interactive {
                state.shortcut = None;
                state.press = None;
                return false;
            }
            let fresh = state.shortcut.is_none() && !self.shortcut.is_empty();
            if state.shortcut.as_ref().map_or("", |(words, _)| words.as_ref()) != self.shortcut.as_ref() {
                state.shortcut = shortcut::read(&self.shortcut).map(|keys| (self.shortcut.clone(), keys));
            }
            state.press = live.then(|| Rc::clone(&pressed));
            fresh && state.shortcut.is_some()
        });
        if fresh {
            shortcut::button(state.downgrade(), window, cx);
        }

        let colors = theme.colors;
        let tone = if asking { Tone::Danger } else { self.tone };
        let toned = tone != Tone::Plain;
        let filled = self.style == ButtonStyle::Primary || asking;
        let (back, front) = if filled {
            let back = theme.fill(tone);
            (back, if tone == Tone::Danger { colors.on_danger } else if toned { crate::theme::best_on(back) } else { colors.on_accent })
        } else {
            let front = if toned { theme.tone(tone) } else if self.style == ButtonStyle::Ghost { colors.dim } else { colors.text };
            let back = if self.style == ButtonStyle::Ghost { gpui::transparent_black() } else if toned { theme.wash(tone) } else { colors.hover };
            (back, front)
        };
        let over = if filled { theme.thin(back, 0.88) } else if toned { theme.wash_more(tone, 0.24) } else { colors.press };
        let down = if filled { theme.thin(back, 0.76) } else if toned { theme.wash_more(tone, 0.32) } else { colors.press };
        let rest = if filled || self.style == ButtonStyle::Ghost { gpui::transparent_black() } else { colors.edge };
        let (rim, held) = if filled { (theme.rim(front), theme.rim(front)) } else { (colors.edge_over, colors.edge_on) };

        let label = if asking {
            self.confirm.clone().filter(|label| !label.is_empty()).unwrap_or_else(|| Word::Confirm.shared(theme.lang))
        } else {
            self.label.clone()
        };
        let said = if asking || self.name.is_empty() { label.clone() } else { self.name.clone() };
        let height = theme.control_height(self.size);
        let bare = self.icon_only && !asking;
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
        let tip = if bare { said.clone() } else if self.name != self.label { self.name.clone() } else { SharedString::default() };

        div()
            .id(self.id)
            .when(interactive, |made| made.role(Role::Button).aria_label(said))
            .aria_disabled(off)
            .when(self.busy, |made| made.aria_description(Word::Busy.shared(theme.lang)))
            .when(!self.shortcut.is_empty(), |made| made.aria_keyshortcuts(self.shortcut.clone()))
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
            .rounded(theme.radius(Radius::Medium))
            .ring(&theme)
            .edged(rest)
            .bg(back)
            .text_color(front)
            .sized(&theme, letters)
            .font_weight(if self.style == ButtonStyle::Ghost { FontWeight::NORMAL } else { FontWeight::MEDIUM })
            .children(picture)
            .when(!bare, |made| made.child(div().min_w_0().truncate().child(label)))
            .when(!bare && !self.unseen && !self.shortcut.is_empty(), |made| made.child(Badge::new(BadgeKind::Key(self.shortcut.clone())).map(|keys| if filled { keys.paint(match tone {
                Tone::Plain => Tone::Accent,
                tone => tone,
            }).solid() } else { keys })))
            .when(interactive, |made| made.tip(tip, &theme))
            .when(off, |made| made.opacity(FADED))
            .when(interactive && !off, |made| made.focusable().tab_stop(true))
            .when(live, |made| {
                let calm = state.clone();
                made.cursor_pointer()
                    .hover(move |style| style.bg(over).edged(rim))
                    .active(move |style| style.bg(down).lined(3.0, held))
                    .on_key_down(move |event, _, cx| {
                        if plain_key(event) == Some("escape") && calm.read(cx).asking.is_some() {
                            cx.stop_propagation();
                            calm.update(cx, |state, cx| {
                                state.asking = None;
                                cx.notify();
                            });
                        }
                    })
                    .on_click(move |_, window, cx| {
                        cx.stop_propagation();
                        pressed(window, cx);
                    })
            })
    }
}

#[cfg(test)]
mod tests;
