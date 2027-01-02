use std::{rc::Rc, time::Duration};

use app_kit::{Radius, Theme};
use app_shell_core::{
    place::Rect,
    popup::{Anchor, EdgeOwner, LOOK_AGAIN_MS, ViewSize, WindowStyle, logical, view_frame},
};
use app_shell_native::{Outline, Panel, Reason, keeps_out_of_pictures, shift_down};
use futures::channel::oneshot;
use gpui::{Context, SharedString, size};

use super::{Popup, PopupDeed, look::spot};

impl Popup {
    pub fn managed(mut self, style: WindowStyle, needs_panel: bool) -> Self {
        self.style = Some(style);
        self.needs_panel = needs_panel;
        self
    }

    pub fn hide_from_capture(&mut self, on: bool) -> bool {
        let done = match &self.panel {
            Some(panel) if panel.alive() => panel.keep_out_of_pictures(on),
            _ => !on || keeps_out_of_pictures(),
        };
        if done {
            self.private = on;
        }
        done
    }

    pub fn title(&mut self, title: SharedString, cx: &mut Context<Self>) {
        self.spec.name = title.clone();
        if let Some(window) = self.window {
            cx.defer(move |cx| {
                drop(window.update(cx, |sheet, window, cx| {
                    window.set_window_title(&title);
                    sheet.rename(title, cx);
                }));
            });
        }
    }

    pub fn bounds(&self) -> Option<Rect> {
        if self.auto_hides() {
            return self.edge_bounds();
        }
        let scale = self.panel.as_ref().map_or(1.0, Panel::scale);
        self.frame().filter(|frame| frame.is_usable()).map(|frame| logical(frame, scale))
    }

    pub fn move_resize(&mut self, bounds: Rect, cx: &mut Context<Self>) {
        if self.is_edge() {
            return;
        }
        let had_parent = self.parent.take().is_some();
        let origin = (bounds.left, bounds.top);
        let next = size(bounds.width as f32, bounds.height as f32);
        let resized = self.spec.size != next;
        self.spec.size = next;
        self.spec.anchor = Anchor::At(origin);
        self.aim(self.spec.anchor, None);
        if !had_parent && self.lasts() && (!self.is_open() || self.is_pinned()) {
            let target = self.at.map_or(origin, |at| (at.left, at.top));
            if self.spec.pinned != Some(target) {
                self.spec.pinned = Some(target);
                if self.is_open() {
                    self.tell(PopupDeed::Pinned(Some(target)), cx);
                }
            }
        }
        if self.is_open() {
            self.put(cx);
            if resized {
                self.apply_outline(cx);
            }
            self.moved(cx);
        }
    }

    pub fn beside(&mut self, parent: Rect, cx: &mut Context<Self>) {
        self.parent = Some(parent);
        self.aim(self.spec.anchor, None);
        if self.is_open() {
            self.put(cx);
            self.moved(cx);
        }
    }

    pub fn frame_on_screen(&self) -> Option<Rect> {
        if self.edge_tucked() {
            return self.at;
        }
        self.frame().filter(|frame| frame.is_usable()).or(self.at)
    }

    pub(super) fn preview(&self, parent: Rect) -> Option<Rect> {
        let screen = spot(Anchor::At((parent.left, parent.top)), None)?;
        let wanted = ViewSize::Custom {
            width: self.spec.size.width as u32,
            height: self.spec.size.height as u32,
        };
        Some(view_frame(wanted, parent, screen.work, screen.scale).0)
    }

    pub fn topmost(&mut self, on: bool) -> bool {
        let Some(style) = &mut self.style else { return false };
        if self.panel.as_ref().is_some_and(|panel| !panel.topmost(on)) {
            return false;
        }
        style.topmost = on;
        true
    }

    pub fn click_through(&mut self, through: bool, cx: &mut Context<Self>) {
        let Some(style) = &mut self.style else { return };
        style.click_through = through;
        if let Some(panel) = &self.panel {
            panel.pass_through(through);
            if through && panel.in_front() {
                panel.give_back_keyboard(Reason::Asked);
            }
        }
        self.recovering = None;
        if through && self.is_open() {
            self.watch_shift(cx);
        }
    }

    fn watch_shift(&mut self, cx: &mut Context<Self>) {
        let interval = Duration::from_secs_f64(LOOK_AGAIN_MS / 1000.0);
        self.recovering = Some(cx.spawn(async move |popup, cx| {
            loop {
                cx.background_executor().timer(interval).await;
                if shift_down() {
                    drop(popup.update(cx, |popup, cx| {
                        popup.click_through(false, cx);
                        popup.report(cx);
                    }));
                    break;
                }
            }
        }));
    }

    pub(super) fn through(&self) -> bool {
        self.style.is_some_and(|style| style.click_through)
    }

    pub(crate) fn show_skipped(
        canceled: bool,
        owner: Option<&dyn Fn(bool) -> EdgeOwner>,
    ) -> bool {
        canceled || owner.is_some_and(|owner| owner(true) == EdgeOwner::Replaced)
    }

    pub(super) fn show_managed(&mut self, style: WindowStyle, cx: &mut Context<Self>) {
        let Some(panel) = &self.panel else {
            self.shown(cx);
            return;
        };
        let (send, done) = oneshot::channel();
        let owner = self.edge_owner();
        let private = self.private;
        panel.soon(move |panel| {
            if Self::show_skipped(send.is_canceled(), owner.as_deref()) {
                return;
            }
            let supported = panel.topmost(style.topmost) && (!private || panel.keep_out_of_pictures(true));
            if supported {
                if style.click_through {
                    panel.pass_through(true);
                }
                panel.show(true);
            }
            _ = send.send(supported && panel.visible());
        });
        self.showing = Some(cx.spawn(async move |popup, cx| {
            let success = done.await.unwrap_or(false);
            drop(popup.update(cx, |popup, cx| {
                if !success {
                    popup.failed(cx);
                } else if popup.is_open() {
                    if popup.through() {
                        popup.watch_shift(cx);
                    }
                    popup.shown(cx);
                }
            }));
        }));
    }

    fn apply_outline(&self, cx: &mut Context<Self>) {
        if !self.is_edge()
            && let (Some(panel), Some(window)) = (&self.panel, self.window)
            && self.style.is_some_and(|style| !style.normal)
        {
            let panel = panel.clone();
            let room = self.spec.size;
            cx.defer(move |cx| {
                drop(window.update(cx, |_, window, cx| {
                    let radius = Theme::of(cx).radius(Radius::Large).to_pixels(window.rem_size());
                    let shape = Outline {
                        width: room.width,
                        height: room.height,
                        radii: [radius.into(); 4],
                        ..Outline::default()
                    };
                    panel.soon(move |panel| panel.outline(&[shape]));
                }));
            });
        }
    }

    pub(super) fn report(&mut self, cx: &mut Context<Self>) {
        if self.style.is_none() || !self.is_open() {
            return;
        }
        let Some(bounds) = self.bounds() else { return };
        if !self.auto_hides() {
            self.at = self.frame();
        }
        self.spec.size = size(bounds.width as f32, bounds.height as f32);
        self.apply_outline(cx);
        let (host, through) = (Rc::clone(&self.host), self.through());
        cx.defer(move |cx| host.changed(bounds, through, cx));
    }

    pub(super) fn remember(&mut self, cx: &mut Context<Self>) {
        if !self.is_open() {
            return;
        }
        if self.is_edge() {
            self.settle_edge(cx);
            return;
        }
        self.report(cx);
        let now = self.frame().filter(|frame| frame.is_usable()).map(|frame| (frame.left, frame.top));
        if self.lasts() && self.parent.is_none() && now.is_some() && now != self.spec.pinned {
            self.spec.pinned = now;
            self.tell(PopupDeed::Pinned(now), cx);
        }
    }

    #[cfg(test)]
    pub(crate) fn is_beside(&self) -> bool {
        self.parent.is_some()
    }

    #[cfg(test)]
    pub(crate) fn pinned_at(&self) -> Option<(i32, i32)> {
        self.spec.pinned
    }
}
