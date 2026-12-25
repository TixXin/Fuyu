mod over;

use std::{collections::VecDeque, time::Duration};

use gpui::{AnimationExt, Context, Div, EventEmitter, InteractiveElement, IntoElement, ParentElement, Render, Role, SharedString, Stateful, StatefulInteractiveElement, Styled, Task, Window, div, prelude::FluentBuilder};

use crate::{button::Button, control::clock, icon::{Icon, IconSource}, popup::sheet, text::Text, theme::{Radius, Size, Theme, Tone, unit}, words::Word};

pub(crate) use over::over;

const TOGETHER: usize = 3;
const USUAL: Duration = Duration::from_secs(4);
const WAITING: usize = 20;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Toast {
    pub id: SharedString,
    pub words: SharedString,
    pub undo: bool,
    pub action: SharedString,
    pub stay: Option<Duration>,
    pub tone: Tone,
    pub icon: Option<IconSource>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ToastEvent {
    Undo(SharedString),
    Gone(SharedString),
}

struct Up {
    toast: Toast,
    left: Duration,
}

pub struct Toasts {
    up: Vec<Up>,
    queue: VecDeque<Toast>,
    seen: Duration,
    still: bool,
    wake: Option<Task<()>>,
}

impl EventEmitter<ToastEvent> for Toasts {}

impl Toast {
    pub fn new(id: impl Into<SharedString>, words: impl Into<SharedString>) -> Self {
        Self { id: id.into(), words: words.into(), ..Self::default() }
    }

    pub fn undo(mut self) -> Self {
        self.undo = true;
        self
    }

    pub fn stay(mut self, stay: Duration) -> Self {
        self.stay = Some(stay);
        self
    }

    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }

    pub fn icon(mut self, icon: impl Into<IconSource>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    pub fn time(&self) -> Duration {
        self.stay.unwrap_or(USUAL)
    }

    fn written_on(&self, paper: Div, theme: &Theme) -> Stateful<Div> {
        paper
            .id(SharedString::from(format!("toast-{}", self.id)))
            .role(if self.tone == Tone::Danger { Role::Alert } else { Role::Status })
            .aria_label(self.words.clone())
            .max_w_full()
            .flex()
            .items_center()
            .gap(theme.space(Size::S))
            .pl(theme.space(Size::L))
            .py(theme.space(Size::S))
            .rounded(theme.radius(Radius::Large))
            .children(self.icon.clone().map(|icon| Icon::new(icon).size(Size::S).paint(self.tone)))
            .child(div().min_w_0().child(Text::plain("words", self.words.clone()).lines(2)))
    }
}

impl Toasts {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self { up: Vec::new(), queue: VecDeque::new(), seen: clock(cx), still: false, wake: None }
    }

    pub fn is_empty(&self) -> bool {
        self.up.is_empty()
    }

    pub fn push(&mut self, toast: Toast, cx: &mut Context<Self>) {
        self.pass(cx);
        if let Some(up) = self.up.iter_mut().find(|up| up.toast.id == toast.id) {
            up.left = toast.time();
            up.toast = toast;
        } else if let Some(waiting) = self.queue.iter_mut().find(|waiting| waiting.id == toast.id) {
            *waiting = toast;
        } else {
            self.queue.push_back(toast);
            if self.queue.len() > WAITING
                && let Some(lost) = self.queue.pop_front()
            {
                cx.emit(ToastEvent::Gone(lost.id));
            }
        }
        self.fill(cx);
    }

    pub fn drop_toast(&mut self, id: &SharedString, cx: &mut Context<Self>) {
        self.pass(cx);
        self.up.retain(|up| up.toast.id != *id);
        self.queue.retain(|waiting| waiting.id != *id);
        self.fill(cx);
    }

    fn pass(&mut self, cx: &Context<Self>) {
        let now = clock(cx);
        let gone = now.saturating_sub(std::mem::replace(&mut self.seen, now));
        if !self.still {
            for up in &mut self.up {
                up.left = up.left.saturating_sub(gone);
            }
        }
    }

    fn fill(&mut self, cx: &mut Context<Self>) {
        while self.up.len() < TOGETHER
            && let Some(toast) = self.queue.pop_front()
        {
            self.up.push(Up { left: toast.time(), toast });
        }
        self.wake = None;
        if !self.still
            && let Some(next) = self.up.iter().map(|up| up.left).min()
        {
            self.wake = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(next).await;
                let _ = this.update(cx, |this, cx| this.end(cx));
            }));
        }
        cx.notify();
    }

    fn end(&mut self, cx: &mut Context<Self>) {
        self.pass(cx);
        let (gone, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut self.up).into_iter().partition(|up| up.left.is_zero());
        self.up = kept;
        for up in gone {
            cx.emit(ToastEvent::Gone(up.toast.id));
        }
        self.fill(cx);
    }

    fn rest(&mut self, still: bool, cx: &mut Context<Self>) {
        if self.still != still {
            self.pass(cx);
            self.still = still;
            self.fill(cx);
        }
    }

    fn finish(&mut self, id: &SharedString, undo: bool, cx: &mut Context<Self>) {
        self.drop_toast(id, cx);
        cx.emit(if undo { ToastEvent::Undo(id.clone()) } else { ToastEvent::Gone(id.clone()) });
        if self.up.is_empty() {
            self.still = false;
        }
    }
}

impl Render for Toasts {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.up.is_empty() {
            return div();
        }
        let theme = Theme::of(cx);
        let last = self.up.iter().rposition(|up| up.toast.undo);
        let rows: Vec<_> = self
            .up
            .iter()
            .enumerate()
            .map(|(at, up)| {
                let toast = &up.toast;
                let (undo, close) = (cx.entity().downgrade(), cx.entity().downgrade());
                let (one, two) = (toast.id.clone(), toast.id.clone());
                let label = if toast.action.is_empty() { Word::Undo.shared(theme.lang) } else { toast.action.clone() };
                toast
                    .written_on(sheet(&theme), &theme)
                    .pr(theme.space(Size::S))
                    .when(toast.undo, |made| {
                        made.child(Button::new("undo", label).size(Size::S).tone(Tone::Accent).map(|button| if Some(at) == last { button.unseen_shortcut("Ctrl+Z") } else { button }).on_press(move |_, cx| {
                            let _ = undo.update(cx, |this, cx| this.finish(&one, true, cx));
                        }))
                    })
                    .child(Button::icon_only("close", "x", Word::Close.shared(theme.lang)).size(Size::S).on_press(move |_, cx| {
                        let _ = close.update(cx, |this, cx| this.finish(&two, false, cx));
                    }))
                    .with_animation("enter", theme.motion.enter(), |made, at| made.opacity(at))
            })
            .collect();
        let stack = div()
            .id("toasts")
            .max_w_full()
            .flex()
            .flex_col()
            .items_center()
            .gap(unit(6.0))
            .children(rows.into_iter().map(|row| div().max_w_full().child(row)))
            .on_hover(cx.listener(|this, over: &bool, _, cx| this.rest(*over, cx)));
        div().absolute().left_0().right_0().bottom(theme.space(Size::L)).px(theme.space(Size::L)).flex().justify_center().child(stack)
    }
}

#[cfg(test)]
mod tests;
