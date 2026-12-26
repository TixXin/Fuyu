use std::time::Duration;

use app_shell_core::{
    pages::swipe::Swipe,
    place::Rect,
    wing::{View, handle_size, pieces, seat},
};
use app_shell_native::{Fullscreen, Outline, Reason};
use gpui::{AnyWindowHandle, Context};

use super::{Ground, Pane, SideWing, Which, window::pixels};

impl Pane {
    fn hide(&mut self) {
        if std::mem::take(&mut self.shown)
            && let Some(panel) = self.panel()
        {
            panel.soon(|panel| {
                panel.give_back_keyboard(Reason::Asked);
                panel.show(false);
            });
        }
    }

    fn park(&mut self) {
        self.at = None;
        self.positioning = false;
        self.hide();
    }
}

impl SideWing {
    pub(super) fn visible(&self) -> bool {
        self.on && !self.hidden && !(self.settings.hides_in_fullscreen && self.full.here)
    }

    fn current(&self) -> &Pane {
        if self.is_open() {
            &self.drawer
        } else {
            &self.handle
        }
    }

    pub fn look_above(&mut self, never: &[String], at: Duration, cx: &mut Context<Self>) {
        if !self.on {
            return;
        }
        if self.never != never {
            self.never = never.to_vec();
        }
        if self.hidden {
            return;
        }
        let pane = self.current();
        if self.ground.is_none() || pane.made.is_none() && !pane.making {
            self.sync(cx);
        }
        let pane = self.current();
        if pane.positioning || pane.at.is_none() {
            return;
        }
        let Some(panel) = pane.panel() else { return };
        if self.settings.hides_in_fullscreen {
            self.set_fullscreen(panel.fullscreen(&self.never, self.full), cx);
        }
        if self.current().shown {
            panel.soon(move |panel| _ = panel.hold_top(false, false, at));
        }
    }

    pub(super) fn set_fullscreen(&mut self, full: Fullscreen, cx: &mut Context<Self>) {
        let before = self.visible();
        self.full = full;
        if self.visible() != before {
            self.sync(cx);
        }
    }

    pub fn screens_changed(&mut self, cx: &mut Context<Self>) {
        self.handle.at = None;
        self.drawer.at = None;
        self.ground = None;
        self.view.forget_pointer();
        if self.grab.take().is_some_and(|grab| grab.moved) {
            self.change(self.settings.clone(), cx);
        }
        self.sync(cx);
    }

    fn position(&self, ground: Ground, size: (f64, f64)) -> Rect {
        let along = self.settings.side(self.edge).along;
        seat(self.edge, ground.work, ground.scale, size, along)
    }

    pub(super) fn over_handle(&self) -> bool {
        self.ground.zip(self.eyes.pointer()).is_some_and(|(ground, pointer)| {
            self.position(ground, handle_size(&self.settings)).contains(pointer)
        })
    }

    pub(super) fn sync(&mut self, cx: &mut Context<Self>) {
        if self.on && self.ground.is_none() {
            self.ground = self.eyes.ground(self.edge);
        }
        let open = self.on && self.is_open();
        if open {
            self.handle.park();
            if self.settings.side(self.edge).pinned && self.handle.made.is_some() {
                self.drop_pane(Which::Handle, cx);
            }
            self.leaving = None;
        } else {
            self.drawer.park();
            if self.on && self.drawer.made.is_some() && self.leaving.is_none() {
                self.leave_later(cx);
            }
        }
        if !open || !self.visible() {
            self.wants_keyboard = false;
        }
        if !self.visible() {
            self.view.forget_pointer();
            self.grab = None;
        }
        if !self.on || self.hidden {
            self.handle.park();
            self.drawer.park();
        } else if let Some(ground) = self.ground {
            let room = (
                f64::from(ground.work.width) / ground.scale,
                f64::from(ground.work.height) / ground.scale,
            );
            let layout = pieces(self.edge, self.count(), &self.settings, room);
            self.pieces = Some(layout);
            let (which, size) = if open {
                (Which::Drawer, layout.window)
            } else {
                (Which::Handle, handle_size(&self.settings))
            };
            self.put(which, self.position(ground, size), size, cx);
        }
        self.report_page(cx);
        if !self.on {
            self.drop_pane(Which::Handle, cx);
            self.drop_pane(Which::Drawer, cx);
            self.ground = None;
            self.pieces = None;
            self.leaving = None;
        }
        if self.wants_keyboard {
            self.take_keyboard();
        }
        self.watch(cx);
        self.wait(cx);
        cx.notify();
    }

    fn put(&mut self, which: Which, at: Rect, size: (f64, f64), cx: &mut Context<Self>) {
        let visible = self.visible();
        let check = self.settings.hides_in_fullscreen;
        let pane = self.pane_mut(which);
        let Some(made) = pane.made.as_ref() else {
            if !pane.making {
                self.make_pane(which, size, cx);
            }
            return;
        };
        let window = made.window;
        let panel = pane.panel();
        let before = pane.at.replace(at);
        let locate = check && panel.is_some() && (before.is_none() || pane.positioning);
        pane.positioning = locate;
        if !visible {
            pane.hide();
        }
        if locate {
            if before != Some(at)
                && let Some(panel) = panel
            {
                let (wing, app) = (cx.weak_entity(), cx.to_async());
                panel.soon(move |panel| {
                    panel.fit(pixels(at));
                    app.spawn(async move |cx| {
                        drop(wing.update(cx, |wing, cx| wing.positioned(which, window, at, cx)));
                    })
                    .detach();
                });
            }
            return;
        }
        if !visible {
            return;
        }
        let turned_on = !std::mem::replace(&mut pane.shown, true);
        if turned_on && which == Which::Drawer {
            self.openings += 1;
            self.swipe = Swipe::default();
        }
        if let Some(panel) = panel {
            let outlines = self.outlines(which);
            panel.soon(move |panel| {
                if before != Some(at) || panel.inside() != pixels(at) {
                    panel.fit(pixels(at));
                }
                if !outlines.is_empty() {
                    panel.outline(&outlines);
                }
                if !panel.visible() {
                    panel.show(true);
                }
            });
        }
    }

    fn positioned(&mut self, which: Which, window: AnyWindowHandle, at: Rect, cx: &mut Context<Self>) {
        let pane = self.pane_mut(which);
        if !pane.positioning
            || pane.at != Some(at)
            || pane.made.as_ref().map(|made| made.window) != Some(window)
        {
            return;
        }
        pane.positioning = false;
        if let Some(panel) = pane.panel() {
            self.full = panel.fullscreen(&self.never, self.full);
        }
        self.sync(cx);
    }

    fn outlines(&self, which: Which) -> Vec<Outline> {
        let Some(pieces) = self.pieces.filter(|_| which == Which::Drawer) else {
            return Vec::new();
        };
        let radius = self.settings.radius as f32;
        let drawer = (self.view.view() == View::Drawer).then_some(pieces.drawer);
        let both = pieces.strip.into_iter().chain(drawer);
        both.map(|at| Outline {
            left: at.left as f32,
            top: at.top as f32,
            width: at.width as f32,
            height: at.height as f32,
            top_radius: radius,
            bottom_radius: radius,
            shoulder: 0.0,
        })
        .collect()
    }
}
