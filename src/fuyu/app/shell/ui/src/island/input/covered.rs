use std::{cell::{Cell, RefCell}, rc::{Rc, Weak}};

use app_kit::{Theme, input::{EditorFocus, editor_focus}};
use app_shell_core::pages::size::PanelSize;
use gpui::{AnyWindowHandle, App, Context, Entity, KeyDownEvent, SharedString, Window, point, px};

use super::Island;
use crate::{Standing, island::{Face, live::Painted}};

const KEYS: [&str; 4] = ["escape", "pageup", "pagedown", "up"];

pub(in crate::island) struct FrameKeys {
    owner: AnyWindowHandle,
    live: Weak<RefCell<Painted>>,
    panel: Option<(PanelSize, bool)>,
    page: Option<(SharedString, SharedString, Standing)>,
    serial: u64,
    scale: f64,
    theme: Rc<Theme>,
    held: Entity<[Cell<Option<u64>>; KEYS.len()]>,
}

impl FrameKeys {
    fn current(&self, island: &Island, window: &Window, cx: &App) -> bool {
        if self.owner != window.window_handle() || island.window.get() != Some(self.owner)
            || island.relay == Some(self.owner) || island.picture.is_some() || island.is_hidden()
            || !self.live.ptr_eq(&Rc::downgrade(&island.live))
        {
            return false;
        }
        let Some((size, _)) = self.panel else { return !island.is_open() };
        island.face == Face::Panel && island.is_open()
            && island.panel_size() == size && island.panel_scale() == self.scale
            && island.shown.scroll.serial == self.serial && self.theme == Island::theme(cx)
            && island.active_entry().map(|p| (p.plugin.clone(), p.key.clone(), p.standing)) == self.page
            && island.seen.as_ref() == self.page.as_ref().map(|(_, key, _)| key)
    }

    fn covered(&self) -> bool {
        matches!(self.panel, Some((_, false)))
    }

    pub(in crate::island) fn blocks(&self, island: &Island, event: &KeyDownEvent, window: &Window, cx: &App) -> bool {
        let key = event.keystroke.key.as_str();
        let Some(index) = KEYS.iter().position(|&name| name == key) else { return false };
        if event.prefer_character_input || editor_focus(window, cx) == EditorFocus::Composing {
            return false;
        }
        if !self.current(island, window, cx) {
            return true;
        }
        let held = &self.held.read(cx)[index];
        if !event.is_held {
            let started_here = self.covered() && !event.keystroke.modifiers.modified();
            held.set(started_here.then_some(self.serial));
            return false;
        }
        held.get().is_some_and(|serial| key == "escape" || !self.covered() || self.serial != serial)
    }

    pub(in crate::island) fn release(&self, key: &str, cx: &App) {
        if let Some(index) = KEYS.iter().position(|&name| name == key) {
            self.held.read(cx)[index].set(None);
        }
    }

    pub(in crate::island) fn dispatch(
        &self,
        island: &mut Island,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Island>,
    ) {
        if !KEYS.contains(&event.keystroke.key.as_str()) {
            island.key_down(event, window, cx);
        } else if self.current(island, window, cx) {
            island.route_key(event, self.covered(), window, cx);
        }
    }
}

impl Island {
    pub(in crate::island) fn frame_keys(
        &self,
        panel: Option<(PanelSize, bool)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Rc<FrameKeys> {
        let held = window.use_keyed_state(("covered-keys", cx.entity_id()), cx, |_, _| Default::default());
        Rc::new(FrameKeys {
            owner: window.window_handle(),
            live: Rc::downgrade(&self.live),
            panel: panel.filter(|_| self.face == Face::Panel),
            page: self.active_entry().map(|p| (p.plugin.clone(), p.key.clone(), p.standing)),
            serial: self.shown.scroll.serial,
            scale: self.panel_scale(),
            theme: Self::theme(cx),
            held,
        })
    }

    fn can_scroll_card(&self) -> bool {
        !self.popups.is_open() && !self.resize.menu && self.measured_card().is_some()
    }

    pub(super) fn leaf_card(&mut self, key: &str, cx: &mut Context<Self>) {
        if !self.can_scroll_card() {
            return;
        }
        if key == "pagedown" {
            self.page_card(cx);
        } else {
            Self::leaf(&self.shown.scroll.handle, key, cx);
        }
    }

    pub(super) fn card_up(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_scroll_card() {
            return;
        }
        let scroll = &self.shown.scroll.handle;
        let at = scroll.offset();
        if at.y < px(-1.0) {
            scroll.set_offset(point(at.x, px(0.0)));
            cx.notify();
        } else if !self.holds.holds(self.active.as_deref()) {
            self.fold(window, cx);
        }
    }
}
