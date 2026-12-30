use gpui::{App, Context, EventEmitter, FocusHandle, Window};

use super::icon::SideIcon;
use crate::{input::{EditorFocus, editor_focus}, tween::Tween};

pub(super) const PAGES: &str = "SideShellPages";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SidesChanged {
    pub open: bool,
    pub on_right: bool,
}

pub struct Sides {
    open: bool,
    on_right: bool,
    left: Tween,
    right: Tween,
    hop: Tween,
    bar: Tween,
    drawer: Tween,
    is_drawer_open: bool,
    is_narrow: Option<bool>,
    pub(super) handle: FocusHandle,
}

impl EventEmitter<SidesChanged> for Sides {}

const fn flag(on: bool) -> f32 {
    if on { 1.0 } else { 0.0 }
}

impl Sides {
    pub fn new(open: bool, on_right: bool, cx: &App) -> Self {
        Self {
            open,
            on_right,
            left: Tween::new(flag(open && !on_right)),
            right: Tween::new(flag(open && on_right)),
            hop: Tween::new(flag(on_right)),
            bar: Tween::new(SideIcon::bar(open, false)),
            drawer: Tween::new(0.0),
            is_drawer_open: false,
            is_narrow: None,
            handle: cx.focus_handle(),
        }
    }

    const fn is_narrow(&self) -> bool {
        matches!(self.is_narrow, Some(true))
    }

    pub(super) fn fit(&mut self, is_narrow: bool, window: &Window, cx: &mut Context<Self>) {
        if self.is_narrow == Some(is_narrow) {
            return;
        }
        if self.is_narrow.is_some() && self.is_open() && editor_focus(window, cx) == EditorFocus::Composing
            && window.context_stack().iter().any(|context| context.contains(PAGES))
        {
            window.request_animation_frame();
            return;
        }
        let is_first = self.is_narrow.replace(is_narrow).is_none();
        self.is_drawer_open = false;
        self.drawer = Tween::new(0.0);
        let shown = flag(self.open && !is_narrow);
        let side = if self.on_right { &mut self.right } else { &mut self.left };
        if is_first {
            *side = Tween::new(shown);
            self.bar = Tween::new(SideIcon::bar(self.is_open(), false));
        } else {
            side.aim(shown, cx);
            self.bar.aim(SideIcon::bar(self.is_open(), false), cx);
            cx.notify();
        }
    }

    fn slide(&mut self, open: bool, cx: &mut Context<Self>) {
        self.is_drawer_open = open;
        self.drawer.aim(flag(open), cx);
        self.hover(false, cx);
    }

    pub fn close_drawer(&mut self, cx: &mut Context<Self>) -> bool {
        let was_open = self.is_drawer_open;
        if was_open {
            self.slide(false, cx);
        }
        was_open
    }

    pub const fn is_drawer_open(&self) -> bool {
        self.is_drawer_open
    }

    pub fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.handle, cx);
    }

    pub(super) fn drawer(&self, window: &Window, cx: &App) -> f32 {
        self.drawer.now(window, cx)
    }

    pub const fn is_open(&self) -> bool {
        if self.is_narrow() { self.is_drawer_open } else { self.open }
    }

    pub(super) const fn stays_open(&self) -> bool {
        self.open
    }

    pub const fn is_on_right(&self) -> bool {
        self.on_right
    }

    pub fn toggle(&mut self, cx: &mut Context<Self>) {
        if self.is_narrow() {
            self.slide(!self.is_drawer_open, cx);
            return;
        }
        self.open = !self.open;
        let side = if self.on_right { &mut self.right } else { &mut self.left };
        side.aim(flag(self.open), cx);
        self.changed(cx);
    }

    pub fn put(&mut self, on_right: bool, cx: &mut Context<Self>) {
        if self.on_right == on_right {
            return;
        }
        if self.is_narrow() {
            self.on_right = on_right;
            (self.left, self.right) = (Tween::new(0.0), Tween::new(0.0));
            self.hop.travel(flag(on_right), cx);
            self.drawer = Tween::new(0.0);
            cx.emit(SidesChanged { open: self.open, on_right });
            self.slide(true, cx);
            return;
        }
        let was_open = std::mem::replace(&mut self.open, true);
        self.on_right = on_right;
        for (side, shown) in [(&mut self.left, !on_right), (&mut self.right, on_right)] {
            if was_open {
                side.travel(flag(shown), cx);
            } else {
                side.aim(flag(shown), cx);
            }
        }
        self.hop.travel(flag(on_right), cx);
        self.changed(cx);
    }

    fn changed(&mut self, cx: &mut Context<Self>) {
        cx.emit(SidesChanged { open: self.open, on_right: self.on_right });
        self.hover(false, cx);
    }

    pub(super) fn hover(&mut self, hovered: bool, cx: &mut Context<Self>) {
        self.bar.aim(SideIcon::bar(self.is_open(), hovered), cx);
        cx.notify();
    }

    pub(super) fn shown(&self, window: &Window, cx: &App) -> (f32, f32) {
        let left = self.left.now(window, cx);
        let right = self.right.now(window, cx);
        let total = (left + right).max(1.0);
        (left / total, right / total)
    }

    pub(super) fn button(&self, window: &Window, cx: &App) -> (f32, f32) {
        (self.hop.now(window, cx), self.bar.now(window, cx))
    }
}
