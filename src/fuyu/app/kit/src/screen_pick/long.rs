use std::{sync::Arc, time::Duration};

use gpui::{
    Context, EventEmitter, FocusHandle, Focusable, ImageFrame, InteractiveElement, IntoElement, KeyDownEvent, ParentElement, Render, RenderImage, Role, SharedString, StatefulInteractiveElement,
    Styled, Subscription, Window, div, img, px,
};

use super::{chrome, words};
use crate::{
    button::{Button, ButtonStyle},
    icon::IconSource,
    theme::{Radius, Size, Theme, unit},
    words::Word,
};

const WIDTH: f32 = 208.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LongPhase {
    #[default]
    Ready,
    Scrolling,
    Paused,
    End,
    Fast,
    Full,
    Barred,
}

#[derive(Clone, Debug, Default)]
pub struct LongShown {
    pub phase: LongPhase,
    pub length: u32,
    pub frames: u32,
    pub sideways: bool,
    pub paused: bool,
    pub preview: Option<(u32, u32, Vec<u8>)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LongAct {
    Toggle,
    Turn,
    Copy,
    Save,
    Cancel,
}

struct Preview {
    size: (u32, u32),
    image: Arc<RenderImage>,
}

pub struct LongBar {
    shown: LongShown,
    preview: Option<Preview>,
    focus: FocusHandle,
    _released: Subscription,
}

impl EventEmitter<LongAct> for LongBar {}

impl Focusable for LongBar {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

fn uploaded(width: u32, height: u32, mut pixels: Vec<u8>) -> Option<Preview> {
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    let frame = ImageFrame::from_bgra(width, height, pixels, Duration::ZERO).ok()?;
    Some(Preview { size: (width, height), image: Arc::new(RenderImage::from_frames([frame])) })
}

impl LongBar {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let released = cx.on_release(|this, cx| {
            if let Some(preview) = this.preview.take() {
                cx.drop_image(preview.image, None);
            }
        });
        Self { shown: LongShown { frames: 1, paused: true, ..LongShown::default() }, preview: None, focus: cx.focus_handle(), _released: released }
    }

    pub fn shown(&self) -> &LongShown {
        &self.shown
    }

    pub fn show(&mut self, mut shown: LongShown, cx: &mut Context<Self>) {
        if let Some((width, height, pixels)) = shown.preview.take()
            && let Some(new) = uploaded(width, height, pixels)
            && let Some(old) = self.preview.replace(new)
        {
            cx.drop_image(old.image, None);
        }
        self.shown = shown;
        cx.notify();
    }

    fn tell(&mut self, act: LongAct, cx: &mut Context<Self>) {
        if act != LongAct::Turn || self.shown.frames <= 1 {
            cx.emit(act);
        }
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let held = event.keystroke.modifiers;
        if event.is_held || held.alt || held.function {
            return;
        }
        let control = held.control || held.platform;
        let on_bar = self.focus.is_focused(window);
        let act = match (control, event.keystroke.key.as_str()) {
            (false, "escape") => LongAct::Cancel,
            (false, "space") if on_bar => LongAct::Toggle,
            (false, "enter") if on_bar => LongAct::Copy,
            (false, "h") => LongAct::Turn,
            (true, "c") => LongAct::Copy,
            (true, "s") => LongAct::Save,
            _ => return,
        };
        cx.stop_propagation();
        self.tell(act, cx);
    }

    fn button(&self, id: &'static str, icon: &'static str, name: Word, act: LongAct, theme: &Theme, cx: &mut Context<Self>) -> Button {
        let this = cx.weak_entity();
        Button::icon_only(id, IconSource::Name(icon.into()), name.shared(theme.lang)).size(Size::S).on_press(move |_, cx| {
            let _ = this.update(cx, |this, cx| this.tell(act, cx));
        })
    }
}

impl Render for LongBar {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::of(cx);
        let lang = theme.lang;
        let shown = &self.shown;
        let state = match shown.phase {
            LongPhase::Ready => Word::LongReady,
            LongPhase::Scrolling if shown.sideways => Word::LongScrollingRight,
            LongPhase::Scrolling => Word::LongScrolling,
            LongPhase::Paused => Word::LongPaused,
            LongPhase::End => Word::LongEnd,
            LongPhase::Fast => Word::LongFast,
            LongPhase::Full => Word::LongFull,
            LongPhase::Barred => Word::LongBarred,
        };
        let (toggle, mark) = if shown.phase == LongPhase::Ready {
            (Word::LongStart, "play")
        } else if shown.paused {
            (Word::LongResume, "play")
        } else {
            (Word::LongPause, "pause")
        };
        let turn = (shown.frames <= 1).then(|| {
            let (name, mark) = if shown.sideways { (Word::LongDown, "arrow-left-right") } else { (Word::LongSideways, "arrow-down-up") };
            self.button("long-turn", mark, name, LongAct::Turn, &theme, cx)
        });
        let buttons = div()
            .flex()
            .justify_between()
            .gap(theme.space(Size::Xs))
            .child(self.button("long-toggle", mark, toggle, LongAct::Toggle, &theme, cx))
            .children(turn)
            .child(self.button("long-cancel", "x", Word::MarkCancel, LongAct::Cancel, &theme, cx))
            .child(self.button("long-save", "download", Word::LongSave, LongAct::Save, &theme, cx))
            .child(self.button("long-done", "check", Word::MarkDone, LongAct::Copy, &theme, cx).style(ButtonStyle::Primary));
        let preview = self.preview.as_ref().map(|preview| {
            let (width, height) = preview.size;
            img(preview.image.clone()).w(px(width as f32)).h(px(height as f32)).flex_none()
        });
        let words = SharedString::from(state.text(lang));
        div()
            .id("long-bar")
            .role(Role::Group)
            .aria_label(Word::LongTitle.text(lang))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .w(unit(WIDTH))
            .flex()
            .flex_col()
            .gap(theme.space(Size::S))
            .p(theme.space(Size::M))
            .rounded(theme.radius(Radius::Small))
            .bg(theme.colors.popup)
            .border_1()
            .border_color(theme.colors.line)
            .text_color(theme.colors.text)
            .child(div().flex().justify_between().child(Word::LongTitle.shared(lang)).child(div().text_color(theme.colors.dim).child(SharedString::from(words::length(shown.length, shown.sideways, lang)))))
            .child(div().flex().flex_col().items_center().children(preview).child(div().text_color(theme.colors.dim).child(SharedString::from(words::screens(shown.frames, lang)))))
            .child(div().id("long-state").role(Role::Status).aria_label(words.clone()).child(words))
            .child(buttons)
            .child(chrome::label(&theme).whitespace_normal().border_0().text_color(theme.colors.dim).child(Word::LongKeys.shared(lang)))
    }
}
