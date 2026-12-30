use std::rc::Rc;

use gpui::{App, Context, EntityInputHandler, Focusable, Global, KeyBinding, KeyDownEvent, Keystroke, NoAction, ScrollHandle, Window};

use super::{Binding, Menu, Open, Picking};
use crate::shortcut;

pub(super) const SEARCH: &str = "MenuSearch";

pub(super) enum KeyPass {
    BeforeButtons,
    Down { repeated: bool },
}

struct SearchKeys;

impl Global for SearchKeys {}

pub(super) fn bind_search(cx: &mut App) {
    if !cx.has_global::<SearchKeys>() {
        cx.set_global(SearchKeys);
        let alternate = if cfg!(target_os = "macos") { "cmd-enter" } else { "ctrl-enter" };
        cx.bind_keys(["up", "down", "escape", "enter", "shift-enter", alternate].map(|key| {
            KeyBinding::new(key, NoAction, Some("MenuSearch > Input"))
        }));
    }
}

pub(super) fn editing(stroke: &Keystroke) -> bool {
    let held = stroke.modifiers;
    !(held.control || held.alt || held.platform) || matches!(stroke.key.as_str(), "backspace" | "delete")
}

impl Open {
    pub(super) fn reserves(&self, stroke: &Keystroke) -> bool {
        self.reserved.iter().any(|key| shortcut::same(key, stroke))
    }

    pub(super) fn binding(&self, stroke: &Keystroke, cx: &App) -> Binding<'_> {
        let Some((page, _)) = self.spec.page(&self.path) else {
            return Binding::Blocked;
        };
        match self.spec.binding(stroke, cfg!(target_os = "macos"), page) {
            Binding::Miss if self.reserves(stroke) => Binding::Blocked,
            Binding::Hit(item) if item.page_shortcut() && (self.reselect
                || self.search.as_ref().is_some_and(|search| !item.matches_query(&search.read(cx).value()))) => Binding::Blocked,
            binding => binding,
        }
    }
}

impl Menu {
    pub(super) fn begin(window: &mut Window, cx: &mut Context<Self>, heard: &mut Vec<gpui::Subscription>) -> Rc<Picking> {
        let picking = Picking::start(window, cx);
        let current = picking.current();
        heard.push(cx.observe_window_activation(window, move |this, window, cx| {
            if current() && !window.is_window_active() {
                this.close(window, cx);
            }
        }));
        picking
    }

    pub(super) fn reserve_shortcuts(&mut self, window: &Window, cx: &mut Context<Self>) {
        let Some(open) = self.open.as_mut().filter(|open| open.release_keys.is_none() && !open.reserved.is_empty()) else {
            return;
        };
        let owner = cx.entity_id();
        let menu = cx.weak_entity();
        let current = open.picking.current();
        shortcut::catch(owner, Some(Rc::new(move |stroke, window, cx| {
            current() && menu.update(cx, |menu, cx| menu.handle_key(stroke, KeyPass::BeforeButtons, window, cx)).unwrap_or(false)
        })), window, cx);
        open.release_keys = Some(cx.on_release_in(window, move |_, window, cx| shortcut::catch(owner, None, window, cx)));
    }

    pub(super) fn take_open(&mut self, window: &Window, cx: &Context<Self>) -> Option<Open> {
        let open = self.open.take()?;
        if open.release_keys.is_some() {
            shortcut::catch(cx.entity_id(), None, window, cx);
        }
        Some(open)
    }
}

pub(super) fn protect(open: &Open, event: &KeyDownEvent, window: &mut Window, cx: &mut App) -> bool {
    if event.prefer_character_input {
        return false;
    }
    let stroke = &event.keystroke;
    if matches!(stroke.key.as_str(), "delete" | "backspace" | "enter") {
        return true;
    }
    let reserved = stroke.key == "space" || match open.binding(stroke, cx) {
        Binding::Blocked => true,
        Binding::Hit(item) => item.page_shortcut(),
        Binding::Miss => false,
    };
    if !reserved {
        return false;
    }
    if editing(stroke) && let Some(search) = &open.search && search.focus_handle(cx).is_focused(window) {
        if search.read(cx).is_composing() {
            return false;
        }
        if let Some(text) = stroke.key_char.as_deref().filter(|text| !text.chars().any(char::is_control)) {
            search.update(cx, |search, cx| search.replace_text_in_range(None, text, window, cx));
        }
    }
    true
}

pub(super) fn visible(scroll: &ScrollHandle, at: usize) -> bool {
    let Some(row) = scroll.bounds_for_item(at) else {
        return false;
    };
    let viewport = scroll.bounds();
    let y = scroll.offset().y;
    row.top() + y >= viewport.top() && row.bottom() + y <= viewport.bottom()
}
