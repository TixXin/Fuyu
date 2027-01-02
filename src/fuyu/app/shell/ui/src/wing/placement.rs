use std::time::Duration;

use app_kit::{DragOut, input::{EditorFocus, editor_focus}};
use app_shell_core::{
    pages::swipe::Swipe,
    place::Rect,
    wing::{View, handle_size, pieces, seat},
};
use app_shell_native::{Fullscreen, Outline, Panel, Reason};
use gpui::{AnyWindowHandle, App, Context};

use super::{Ground, Loan, Pane, SideWing, Which, window::pixels};
use crate::desktop::recovery::deliver;

#[derive(Clone, PartialEq)]
pub(super) enum Placement {
    Locate(Rect, bool),
    Show(Rect, Vec<Outline>),
    Hide,
}

impl Placement {
    fn apply(self, panel: &Panel) -> bool {
        match self {
            Self::Locate(at, hide) => {
                if hide {
                    Self::hide(panel);
                }
                panel.fit(pixels(at));
                panel.alive()
                    && panel.inside().overlap(&pixels(at)).is_some()
                    && (!hide || !panel.visible())
            }
            Self::Show(at, outlines) => {
                if panel.inside() != pixels(at) {
                    panel.fit(pixels(at));
                }
                if !outlines.is_empty() {
                    panel.outline(&outlines);
                }
                if !panel.visible() {
                    panel.show(true);
                }
                panel.alive() && panel.visible() && panel.inside().overlap(&pixels(at)).is_some()
            }
            Self::Hide => {
                Self::hide(panel);
                panel.alive() && !panel.visible()
            }
        }
    }

    fn hide(panel: &Panel) {
        if panel.in_front() {
            panel.give_back_keyboard(Reason::Asked);
        }
        panel.show(false);
    }
}

impl Pane {
    fn positioning(&self) -> bool {
        matches!(self.placing, Some((Placement::Locate(..), _)))
    }

    fn stop_showing(&mut self, cx: &mut Context<SideWing>) {
        if std::mem::take(&mut self.shown)
            && let Some(made) = &self.made
        {
            made.invalidate();
            let (window, current) = (made.window, made.current());
            let panel = self.panel();
            cx.defer(move |cx| {
                if current() {
                    if let Some(panel) = panel.filter(|panel| panel.alive() && panel.in_front()) {
                        panel.give_back_keyboard(Reason::Asked);
                    }
                    drop(window.update(cx, |_, window, cx| window.blur(cx)));
                }
            });
        }
    }
}

impl SideWing {
    pub fn shows_drawer_in(&self, window: AnyWindowHandle) -> bool {
        self.visible()
            && self.drawer.visible()
            && self.view.view() == View::Drawer
            && self.drawer.window() == Some(window)
    }

    pub(super) fn is_typing(&self, cx: &mut App) -> bool {
        let made = self.drawer.made.as_ref().filter(|_| self.has_keyboard());
        made.is_some_and(|made| {
            let stack = made
                .window
                .update(cx, |_, window, _| window.context_stack());
            let writes = |on: &gpui::KeyContext| on.contains("Input") || on.contains("Typing");
            stack.is_ok_and(|stack| stack.iter().any(writes))
        })
    }

    pub(super) fn is_busy(&self, cx: &mut App) -> bool {
        if self.layers.is_open()
            || cx.has_active_drag()
            || DragOut::is_on(cx)
            || self.eyes.button_down()
        {
            return true;
        }
        let Some(made) = self.drawer.made.as_ref().filter(|_| self.drawer.visible()) else {
            return false;
        };
        let focus = made.window.update(cx, |_, window, cx| editor_focus(window, cx));
        match focus.ok() {
            Some(EditorFocus::Composing) => true,
            Some(EditorFocus::Empty | EditorFocus::Filled | EditorFocus::Arrows) => self.has_keyboard(),
            _ => self.is_typing(cx),
        }
    }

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
        if self.ground.is_none() || pane.made.is_none() && pane.making.is_none() && !pane.failed {
            self.sync(cx);
        }
        let pane = self.current();
        let dead = pane
            .made
            .as_ref()
            .and_then(|made| made.panel.as_ref())
            .is_some_and(|panel| !panel.alive() || (pane.shown && !panel.visible()));
        if dead {
            let which = if self.is_open() {
                Which::Drawer
            } else {
                Which::Handle
            };
            self.failed(which, cx);
            return;
        }
        if pane.placing.is_some() || pane.at.is_none() {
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
        self.reset_frame();
        self.retry_failed();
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

    pub(super) fn close_popups(&mut self, cx: &mut Context<Self>) {
        if !self.layers.is_open() {
            return;
        }
        let layers = std::mem::take(&mut self.layers);
        let Some(handle) = self.drawer.window() else {
            return;
        };
        let wing = cx.weak_entity();
        cx.defer(move |cx| {
            drop(handle.update(cx, |_, window, cx| {
                layers.close_all(window, cx);
                let showing = wing
                    .read_with(cx, |wing, _| wing.shows_drawer_in(handle))
                    .unwrap_or(false);
                if showing {
                    window.refresh();
                } else {
                    window.blur(cx);
                    let wing = wing.clone();
                    window.defer(cx, move |window, cx| {
                        let showing = wing
                            .read_with(cx, |wing, _| wing.shows_drawer_in(handle))
                            .unwrap_or(false);
                        if !showing {
                            window.blur(cx);
                        }
                    });
                }
            }));
        });
    }

    pub(super) fn sync(&mut self, cx: &mut Context<Self>) {
        if self.on && self.ground.is_none() {
            self.ground = self.eyes.ground(self.edge);
        }
        let open = self.on && self.is_open();
        if !open || !self.visible() {
            self.fallback = None;
        }
        if open {
            self.park(Which::Handle, cx);
            if self.settings.side(self.edge).pinned && self.handle.made.is_some() {
                self.drop_pane(Which::Handle, cx);
            }
            self.leaving = None;
        } else {
            self.close_popups(cx);
            self.cancel_arrival();
            self.park(Which::Drawer, cx);
            if self.on && self.drawer.made.is_some() && self.leaving.is_none() {
                self.leave_later(cx);
            }
        }
        if !self.visible() {
            self.close_popups(cx);
            self.reset_frame();
            self.view.forget_pointer();
            self.grab = None;
        }
        if !self.on || self.hidden {
            self.park(Which::Handle, cx);
            self.park(Which::Drawer, cx);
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
        } else {
            let which = if open { Which::Drawer } else { Which::Handle };
            if !self.visible() || !self.current().visible() {
                self.park(which, cx);
            } else {
                self.pane_mut(which).placing = None;
            }
        }
        self.report_page(cx);
        if !self.on {
            self.drop_pane(Which::Handle, cx);
            self.drop_pane(Which::Drawer, cx);
            self.ground = None;
            self.pieces = None;
            self.leaving = None;
        }
        self.keyboard_after_placement();
        self.watch(cx);
        self.wait(cx);
        cx.notify();
    }

    fn park(&mut self, which: Which, cx: &mut Context<Self>) {
        let pane = self.pane_mut(which);
        if pane
            .made
            .as_ref()
            .and_then(|made| made.panel.as_ref())
            .is_some_and(|panel| !panel.alive())
        {
            self.drop_pane(which, cx);
            return;
        }
        pane.making = None;
        pane.at = None;
        self.hide(which, cx);
    }

    fn hide(&mut self, which: Which, cx: &mut Context<Self>) {
        let pane = self.pane_mut(which);
        pane.stop_showing(cx);
        if let Some(panel) = pane
            .panel()
            .filter(|panel| panel.visible() || panel.in_front())
        {
            self.send(which, Placement::Hide, &panel, cx);
        } else {
            pane.placing = None;
        }
    }

    fn put(&mut self, which: Which, at: Rect, size: (f64, f64), cx: &mut Context<Self>) {
        let visible = self.visible();
        let check = self.settings.hides_in_fullscreen;
        let pane = self.pane_mut(which);
        let Some(made) = pane.made.as_ref() else {
            if pane.making.is_none() && !pane.failed {
                self.make_pane(which, size, cx);
            }
            return;
        };
        let native = made.panel.is_some();
        let before = pane.at.replace(at);
        if !visible {
            pane.stop_showing(cx);
        }
        let Some(panel) = pane.panel() else {
            if native {
                self.failed(which, cx);
            } else if visible {
                self.mark_shown(which);
            }
            return;
        };
        if check && (before.is_none() || pane.positioning()) {
            self.send(which, Placement::Locate(at, !visible), &panel, cx);
        } else if visible {
            let outlines = self.outlines(which);
            let pane = self.pane_mut(which);
            if pane.placing.is_none()
                && pane.visible()
                && pane.outlines == outlines
                && before == Some(at)
                && panel.inside() == pixels(at)
            {
                return;
            }
            self.send(which, Placement::Show(at, outlines), &panel, cx);
        } else {
            self.hide(which, cx);
        }
    }

    fn send(&mut self, which: Which, work: Placement, panel: &Panel, cx: &mut Context<Self>) {
        if which == Which::Drawer {
            let keep_touch = matches!(self.loan.as_deref(), Some(Loan::Touch))
                && matches!(&work, Placement::Show(at, _) if panel.inside() == pixels(*at));
            if !keep_touch {
                self.loan = None;
            }
        }
        let pane = self.pane_mut(which);
        let Some(window) = pane.window() else { return };
        if pane
            .placing
            .as_ref()
            .is_some_and(|(pending, _)| *pending == work)
        {
            return;
        }
        let request = work.clone();
        let ticket = deliver(
            panel,
            cx,
            move |panel| request.apply(panel),
            move |wing, ok, cx| {
                wing.delivered(which, window, ok, cx);
            },
        );
        pane.placing = Some((work, ticket));
    }

    pub(super) fn delivered(
        &mut self,
        which: Which,
        window: AnyWindowHandle,
        ok: bool,
        cx: &mut Context<Self>,
    ) {
        let pane = self.pane_mut(which);
        if pane.window() != Some(window) {
            return;
        }
        let Some((work, _)) = pane.placing.take() else {
            return;
        };
        let Some(panel) = pane.panel().filter(|_| ok) else {
            self.failed(which, cx);
            return;
        };
        match work {
            Placement::Locate(..) => {
                self.full = panel.fullscreen(&self.never, self.full);
                self.sync(cx);
            }
            Placement::Show(..) if !panel.visible() => self.failed(which, cx),
            Placement::Show(_, outlines) => {
                pane.outlines = outlines;
                self.mark_shown(which);
                self.report_page(cx);
                self.keyboard_after_placement();
                self.watch(cx);
                self.wait(cx);
                cx.notify();
            }
            Placement::Hide => {}
        }
    }

    fn mark_shown(&mut self, which: Which) {
        let pane = self.pane_mut(which);
        if !std::mem::replace(&mut pane.shown, true) {
            if let Some(made) = &pane.made {
                made.invalidate();
            }
            if which == Which::Drawer {
                self.openings += 1;
                self.swipe = Swipe::default();
            }
        }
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
            radii: [radius; 4],
            flush: false,
            shoulder: 0.0,
            exponent: 2.0,
        })
        .collect()
    }
}
