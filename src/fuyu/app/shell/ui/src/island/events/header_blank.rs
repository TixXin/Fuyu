use std::{
    cell::RefCell,
    rc::{Rc, Weak},
};

use app_kit::Theme;
use app_shell_core::{open::blank::BlankClick, pages::size::PanelSize};
use gpui::{AnyWindowHandle, App, ClickEvent, Context, MouseButton, MouseDownEvent, Subscription, Window};

use super::{
    Face, Island,
    cover::{Page, PanelFrame, page_id},
};
use crate::{banner::AnswerSlot, island::live::Painted};

pub(in crate::island) struct HeaderPress {
    id: &'static str,
    window: AnyWindowHandle,
    live: Weak<RefCell<Painted>>,
    page: Option<Page>,
    size: PanelSize,
    scale: f64,
    theme: Rc<Theme>,
    body: bool,
    locked: bool,
    serial: u64,
    asking: Option<Rc<AnswerSlot>>,
    _watch: [Subscription; 4],
}

impl HeaderPress {
    fn current(&self, island: &Island, cx: &App) -> bool {
        island.header_frame() == Some((self.window, self.body))
            && self.live.ptr_eq(&Rc::downgrade(&island.live))
            && self.page == island.active_entry().map(page_id)
            && self.size == island.panel_size()
            && self.scale == island.panel_scale()
            && self.theme == Island::theme(cx)
            && self.serial == island.shown.scroll.serial
            && self.locked == island.locked
            && match (&self.asking, &island.shown.asking) {
                (None, None) => true,
                (Some(before), Some(now)) => Rc::ptr_eq(before, now),
                _ => false,
            }
    }
}

impl Island {
    fn header_frame(&self) -> Option<(AnyWindowHandle, bool)> {
        if self.face != Face::Panel || self.popups.is_open() || self.resize.menu {
            return None;
        }
        self.current_panel_body()?;
        self.outside.panel.as_ref().map(PanelFrame::target)
    }

    pub(crate) fn check_header_press(&mut self, cx: &App) {
        if self.header_press.as_ref().is_some_and(|press| !press.current(self, cx)) {
            self.header_press = None;
        }
    }

    pub(crate) fn cancel_header_press(&mut self, id: &str) {
        self.header_press.take_if(|press| press.id == id);
    }

    pub(crate) fn header_down(
        &mut self,
        id: &'static str,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.header_press = None;
        let Some((owner, body)) = self.header_frame() else { return };
        if owner != window.window_handle() || window.has_active_prompt() {
            return;
        }
        self.hand_down(event, window, cx);
        self.header_press = Some(HeaderPress {
            id,
            window: owner,
            live: Rc::downgrade(&self.live),
            page: self.active_entry().map(page_id),
            size: self.panel_size(),
            scale: self.panel_scale(),
            theme: Self::theme(cx),
            body,
            locked: self.locked,
            serial: self.shown.scroll.serial,
            asking: self.shown.asking.clone(),
            _watch: [
                cx.observe_self(|island, cx| island.check_header_press(cx)),
                cx.observe_window_activation(window, |island, window, _| {
                    if !window.is_window_active() {
                        island.header_press = None;
                    }
                }),
                cx.observe_window_visibility(window, |island, visibility, _, _| {
                    if !visibility.is_visible() {
                        island.header_press = None;
                    }
                }),
                cx.observe_window_display(window, |island, _, _| island.header_press = None),
            ],
        });
    }

    pub(crate) fn header_clicked(
        &mut self,
        id: &str,
        click: &ClickEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(press) = self.header_press.take() else { return };
        if press.id != id || press.window != window.window_handle() || !press.current(self, cx)
            || self.put.was_dragged() || self.resize.released || window.has_active_prompt()
            || !matches!(click, ClickEvent::Mouse(mouse) if mouse.up.button == MouseButton::Left)
        {
            return;
        }
        let mut presses = std::mem::take(&mut self.presses);
        let click = presses.blank_click(true, || {
            if app_kit::cancel_latest_confirmation(window, cx) {
                true
            } else if press.body {
                self.back_one_layer(window, cx)
            } else {
                self.dismiss_overlay(window, cx)
            }
        });
        self.presses = presses;
        if press.body && click == BlankClick::Collapses && !self.locked && self.collapse_rules().on_blank_click() {
            self.fold(window, cx);
        }
    }
}
