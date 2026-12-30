use std::{cell::Cell, rc::Rc};

use app_shell_core::{arbiter::lane::Lane, bar::line::Over};
use gpui::{AnyWindowHandle, App, Bounds, Context, Pixels, SharedString, WeakEntity, Window};

use super::{Face, Island, LineEntry, now};
use crate::Standing;

#[derive(Clone)]
pub(in crate::island) struct DrawnLine {
    pub key: SharedString,
    pub plugin: SharedString,
    pub page: SharedString,
    pub revision: Option<u64>,
}

pub(in crate::island) struct Opening {
    pub window: AnyWindowHandle,
    pub line: DrawnLine,
    owner: SharedString,
    card: Option<u64>,
    island: WeakEntity<Island>,
    body: Cell<Body>,
}

#[derive(Clone, Copy, PartialEq)]
enum Body {
    Missing,
    Clipped,
    Visible,
}

impl DrawnLine {
    fn current(&self, island: &Island) -> bool {
        let Some(revision) = self.revision else { return false };
        island.lines.entries.iter().any(|entry| {
            entry.lane == Lane::NeedsYou
                && entry.key == self.key
                && entry.plugin == self.plugin
                && entry.revision == revision
                && entry.page.as_ref() == Some(&self.page)
        })
    }
}

impl Opening {
    fn current(&self, island: &Island) -> bool {
        island.line_window(self.window)
            && !island.turned
            && island.showing_page().is_some_and(|page| {
                page.key == self.line.page && page.plugin == self.owner && page.standing == Standing::Ready
            })
            && self.card == island.opening_card()
            && self.line.current(island)
    }

    pub(in crate::island) fn confirm_after_paint(
        self: &Rc<Self>,
        expanding: bool,
        window: &Window,
        cx: &mut App,
    ) {
        self.body.set(Body::Missing);
        let pending = Rc::clone(self);
        window.defer(cx, move |window, cx| {
            drop(pending.island.update(cx, |island, cx| {
                let body = pending.body.get();
                if expanding && body == Body::Clipped {
                    return;
                }
                let taken = island.live.borrow_mut().opening.take_if(|known| Rc::ptr_eq(known, &pending));
                if taken.is_none()
                    || body != Body::Visible
                    || !pending.current(island)
                    || island.painted(window).is_none()
                    || island.face != Face::Panel
                {
                    return;
                }
                let line = &pending.line;
                if let Some(revision) = line.revision
                    && island.lines.book.looked_at(&line.plugin, &line.key, revision, now(cx))
                {
                    island.turn_lines(cx);
                }
            }));
        });
    }
}

impl Island {
    fn line_window(&self, window: AnyWindowHandle) -> bool {
        !self.is_hidden()
            && self.picture.is_none()
            && self.window.get() == Some(window)
            && self.relay != Some(window)
            && !self.waiting_for_mount()
            && self.seat().map_or(self.relay.is_none(), |seat| seat.panel.alive())
    }

    fn opening_card(&self) -> Option<u64> {
        self.desk.banners().shown().map(|_| self.shown.scroll.serial)
    }

    pub(super) fn drawn_revision(&self, entry: &LineEntry, page: &SharedString) -> Option<u64> {
        (entry.lane == Lane::NeedsYou
            && !entry.key.starts_with("notice ")
            && matches!(self.face, Face::Bar | Face::Peek)
            && self.line_window(self.window.get()?)
            && self.entry(page)?.standing == Standing::Ready)
            .then_some(entry.revision)
    }

    pub(in crate::island) fn opened_line(&self, window: &Window, cx: &Context<Self>) {
        let here = window.window_handle();
        let bar = self.painted(window).is_some_and(|frame| frame.bar);
        let mut frame = self.live.borrow_mut();
        frame.opening = None;
        let Some(drawn) = &mut frame.line else { return };
        let line = drawn.clone();
        drawn.revision = None;
        let Some(page) = self.active_entry() else { return };
        if !bar || !self.line_window(here) || !line.current(self)
            || page.key != line.page || page.standing != Standing::Ready
        {
            return;
        }
        frame.opening = Some(Rc::new(Opening {
            window: here,
            line,
            owner: page.plugin.clone(),
            card: self.opening_card(),
            island: cx.weak_entity(),
            body: Cell::new(Body::Missing),
        }));
    }

    pub(super) fn forget_opened_plugin(&self, plugin: &str) {
        let mut frame = self.live.borrow_mut();
        if let Some(line) = &mut frame.line
            && self.entry(&line.page).is_some_and(|page| page.plugin == plugin)
        {
            line.revision = None;
        }
        frame.opening.take_if(|opening| opening.owner == plugin);
    }

    pub(super) fn check_opened_line(&self, ended: &[Over]) {
        let mut frame = self.live.borrow_mut();
        if let Some(line) = &mut frame.line && !line.current(self) {
            line.revision = None;
        }
        frame.opening.take_if(|opening| {
            ended.iter().any(|item| item.key == opening.line.key.as_ref())
                || !opening.current(self)
        });
    }

    pub(crate) fn line_body_painted(&self, page: &str, bounds: Bounds<Pixels>, window: &Window) {
        let Some(frame) = self.painted(window) else { return };
        let Some(opening) = &frame.opening else { return };
        let Some(child) = self.scroll.bounds_for_item(0) else { return };
        let body = bounds.intersect(&child);
        if page != opening.line.page.as_ref() || body.is_empty() {
            return;
        }
        let clip = body.intersect(&window.content_mask().bounds);
        let visible = !frame.bar && clip == body;
        opening.body.set(if visible { Body::Visible } else { Body::Clipped });
    }
}
