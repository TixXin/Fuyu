use std::sync::Arc;

use app_kit::image_annotate::{Annotated, Framed, ImageAnnotate, Setup, Tool};
use gpui::{AppContext, Context, Entity, Focusable, Subscription, Task, Window, px, size};

use super::{Pin, PinDeed, Room, rules};

pub(super) const BAR: (f32, f32) = (560.0, 140.0);

const TOOLS: [Tool; 12] = [
    Tool::Rect,
    Tool::Ellipse,
    Tool::Line,
    Tool::Arrow,
    Tool::Pen,
    Tool::Highlighter,
    Tool::Text,
    Tool::Mosaic,
    Tool::Blur,
    Tool::Spotlight,
    Tool::Magnify,
    Tool::Number,
];

#[derive(Default)]
pub(super) enum Ink {
    #[default]
    Off,
    Reading(#[allow(dead_code)] Task<()>),
    On(Entity<ImageAnnotate>, #[allow(dead_code)] Subscription),
}

impl Pin {
    pub fn annotating(&self) -> bool {
        !matches!(self.ink, Ink::Off)
    }

    pub(super) fn inking(&self) -> Option<Entity<ImageAnnotate>> {
        match &self.ink {
            Ink::On(view, _) => Some(view.clone()),
            Ink::Off | Ink::Reading(_) => None,
        }
    }

    pub fn annotate(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.hidden || self.through {
            return false;
        }
        if self.annotating() {
            return true;
        }
        self.shut_menu(window, cx);
        (self.drag, self.pressed, self.said) = (None, None, None);
        if std::mem::take(&mut self.folded) {
            self.reach();
            self.apply(window, cx);
            self.load(window, cx);
            self.settle(window, cx);
        }
        let (source, natural) = (Arc::clone(&self.source), self.natural);
        let decoding = cx
            .background_executor()
            .spawn(async move { source.decode(natural.0, natural.1) });
        self.ink = Ink::Reading(cx.spawn_in(window, async move |pin, cx| {
            let picture = decoding.await;
            drop(pin.update_in(cx, |pin, window, cx| {
                let Some(picture) = picture else {
                    log::warn!("the picture of a pin could not be read for marking up");
                    pin.ink = Ink::Off;
                    return;
                };
                pin.ink_on(picture, window, cx);
            }));
        }));
        true
    }

    fn ink_on(
        &mut self,
        picture: app_kit::image_annotate::Picture,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let shown = self.shown();
        let bar = (
            rules::whole(BAR.0 * self.unit),
            rules::whole(BAR.1 * self.unit),
        );
        let around = rules::around(shown, bar, self.margin(), &(self.eyes.screens)());
        self.room = Some(Room::Bar(around));
        self.apply(window, cx);
        let per = self.per(window);
        let logical = size(
            px(shown.width() as f32 / per),
            px(shown.height() as f32 / per),
        );
        let scale = picture.width() as f32 / (shown.width() as f32 / self.unit).max(1.0);
        let framed = Framed {
            picture: logical,
            above: around.above,
            leftward: around.leftward,
        };
        let view = cx.new(|cx| {
            let setup = Setup {
                tools: TOOLS.to_vec(),
                scale,
                ..Setup::default()
            };
            let mut view = ImageAnnotate::new(picture, setup, window, cx);
            view.show_at(framed, cx);
            view
        });
        let heard =
            cx.subscribe_in(
                &view,
                window,
                |pin, view, event: &Annotated, window, cx| match event {
                    Annotated::Done => {
                        let made = view.read(cx).dirty().then(|| view.read(cx).export(cx));
                        pin.leave(window, cx);
                        if let Some(made) = made {
                            pin.ink = Ink::Reading(cx.spawn(async move |pin, cx| {
                                let picture = made.await;
                                drop(pin.update(cx, |pin, cx| {
                                    pin.ink = Ink::Off;
                                    if let Some(picture) = picture {
                                        cx.emit(PinDeed::Annotated(picture));
                                    }
                                    cx.notify();
                                }));
                            }));
                        }
                    }
                    Annotated::Left => pin.leave(window, cx),
                    Annotated::Changed | Annotated::Button(_) => {}
                },
            );
        let keys = view.focus_handle(cx);
        self.take_keys(window, cx);
        window.focus(&keys, cx);
        self.ink = Ink::On(view, heard);
        cx.notify();
    }

    pub(super) fn reframe_ink(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !matches!(self.room, Some(Room::Bar(_))) {
            return;
        }
        let shown = self.shown();
        let bar = (
            rules::whole(BAR.0 * self.unit),
            rules::whole(BAR.1 * self.unit),
        );
        let around = rules::around(shown, bar, self.margin(), &(self.eyes.screens)());
        self.room = Some(Room::Bar(around));
        if let Some(view) = self.inking() {
            let per = self.per(window);
            let framed = Framed {
                picture: size(
                    px(shown.width() as f32 / per),
                    px(shown.height() as f32 / per),
                ),
                above: around.above,
                leftward: around.leftward,
            };
            view.update(cx, |view, cx| view.show_at(framed, cx));
        }
    }

    pub(super) fn leave(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let was = std::mem::take(&mut self.ink);
        if matches!(was, Ink::On(..)) {
            self.room = None;
            window.focus(&self.focus, cx);
            self.apply(window, cx);
        }
    }
}
