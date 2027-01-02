use app_kit::{Radius, Size, Theme, button::Button, unit};
use app_shell_core::{pages::size::PanelSize, place::resize::panel_presets};
use gpui::{
    AnyElement, AnyWindowHandle, App, Context, FocusHandle, InteractiveElement, IntoElement, KeyDownEvent, MouseButton,
    ParentElement, SharedString, Styled, WeakFocusHandle, Window, div,
};

use super::{Face, Island, Resize};
use crate::{PageEntry, Standing, Word};

#[derive(PartialEq, Eq)]
struct Page {
    key: SharedString,
    plugin: SharedString,
    standing: Standing,
}

impl From<&PageEntry> for Page {
    fn from(page: &PageEntry) -> Self {
        Self { key: page.key.clone(), plugin: page.plugin.clone(), standing: page.standing }
    }
}

pub(super) struct Menu {
    focus: FocusHandle,
    before: Option<WeakFocusHandle>,
    window: AnyWindowHandle,
    page: Option<Page>,
    shared: bool,
    key: String,
    source: Option<Page>,
}

impl Menu {
    fn current(&self, island: &Island) -> bool {
        island.resize.menu
            && island.window.get() == Some(self.window)
            && island.face == Face::Panel
            && island.is_open()
            && !island.is_hidden()
            && island.picture.is_none()
            && self.shared == island.settings.same_size_everywhere
            && self.page == island.active_entry().map(Page::from)
            && self.key == island.size_key()
            && self.source == island.entry(&self.key).map(Page::from)
    }

    pub(super) fn visible_in(&self, window: &Window) -> bool {
        self.window == window.window_handle() && self.focus.is_rendered(window)
    }
}

impl Resize {
    pub(in crate::island) fn close_menu(&mut self) {
        self.menu = false;
        self.owner = None;
    }

    pub(in crate::island) fn plugin_stopped(&mut self, plugin: &str) {
        if let Some(menu) = &self.owner
            && menu.page.iter().chain(&menu.source).any(|page| page.plugin == plugin)
        {
            self.close_menu();
        }
    }
}

impl Island {
    pub(in crate::island) fn size_menu_holds(&mut self, event: &KeyDownEvent, window: &Window, cx: &mut Context<Self>) -> bool {
        let key = event.keystroke.key.as_str();
        let outside = self.resize.menu
            && self.resize.owner.as_ref().is_some_and(|menu| !menu.focus.contains_focused(window, cx));
        if !outside || key == "tab" {
            return false;
        }
        if key == "escape" && !event.is_held {
            self.resize.close_menu();
            cx.notify();
        }
        true
    }

    pub(super) fn open_size_menu(&mut self, window: &Window, cx: &mut Context<Self>) {
        if self.face != Face::Panel || self.painted(window).is_none() {
            return;
        }
        let key = self.size_key();
        self.resize.owner = Some(Menu {
            focus: cx.focus_handle(),
            before: window.focused(cx).map(|focus| focus.downgrade()),
            window: window.window_handle(),
            page: self.active_entry().map(Page::from),
            shared: self.settings.same_size_everywhere,
            source: self.entry(&key).map(Page::from),
            key,
        });
        self.resize.menu = true;
        cx.notify();
    }

    pub(in crate::island) fn check_size_menu(&mut self) {
        if self.resize.owner.as_ref().is_some_and(|menu| !menu.current(self)) {
            self.resize.close_menu();
        }
        if !self.pulls_bar()
            && self.resize.bar_noted.is_some_and(|noted| noted != (self.settings.bar_mode, self.settings.bar_fixed_width))
        {
            self.resize.bar_noted = None;
            self.resize.note = None;
        }
    }

    fn take_size_menu(
        &mut self,
        focus: &FocusHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<String> {
        let menu = self.resize.owner.as_ref()?;
        if menu.focus != *focus || !menu.visible_in(window) || !menu.current(self) {
            return None;
        }
        let menu = self.resize.owner.take()?;
        self.resize.menu = false;
        if focus.contains_focused(window, cx)
            && let Some(before) = menu.before.and_then(|before| before.upgrade())
            && before.is_rendered(window)
        {
            window.focus(&before, cx);
        }
        cx.notify();
        Some(menu.key)
    }

    pub(in crate::island) fn size_menu(&mut self, theme: &Theme, cx: &Context<Self>) -> Option<AnyElement> {
        self.check_size_menu();
        let menu = self.resize.owner.as_ref()?;
        let (w, h) = self.limits(&menu.key);
        let usual = self.settings.panel;
        let [small, normal, large] = panel_presets((usual.width, usual.height), w, h);
        let choices = [
            (Word::CompactSize, Some((small.width, small.height))),
            (Word::NormalSize, Some((normal.width, normal.height))),
            (Word::LargeSize, Some((large.width, large.height))),
            (Word::MaxSize, Some((w.most, h.most))),
            (Word::ResetPosition, None),
        ];
        let buttons = choices.into_iter().enumerate().map(|(index, (label, size))| {
            let island = cx.weak_entity();
            let focus = menu.focus.clone();
            Button::new(("size", index), label.text(theme.lang)).size(Size::S).on_press(move |window, cx| {
                drop(island.update(cx, |island, cx| {
                    let Some(key) = island.take_size_menu(&focus, window, cx) else { return };
                    if let Some((width, height)) = size {
                        let change = island.sized(&key, PanelSize { width, height });
                        island.host.resized(change, cx);
                        island.sit(cx);
                    } else {
                        island.send_home(cx);
                    }
                }));
            })
        });
        let close = cx.weak_entity();
        let focus = menu.focus.clone();
        let dismiss = move |window: &mut Window, cx: &mut App| {
            cx.stop_propagation();
            drop(close.update(cx, |island, cx| island.take_size_menu(&focus, window, cx)));
        };
        let escape = dismiss.clone();
        let layer = div().id(&menu.focus).track_focus(&menu.focus)
            .absolute().top_0().left_0().size_full().occlude()
            .flex().items_center().justify_center()
            .on_key_down(move |event, window, cx| {
                if event.keystroke.key == "escape" && !event.is_held {
                    escape(window, cx);
                }
            })
            .on_mouse_down(MouseButton::Left, move |_, window, cx| dismiss(window, cx))
            .on_mouse_down(MouseButton::Right, cx.listener(|island, event, window, cx| {
                if !island.resize.menu && island.is_open()
                    && island.window.get() == Some(window.window_handle())
                    && island.size_press(event, window, cx)
                {
                    cx.stop_propagation();
                }
            }))
            .child(div().occlude().p(unit(8.0)).bg(theme.colors.popup).rounded(theme.radius(Radius::Medium))
                .flex().flex_col().items_center().gap(unit(4.0))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(Word::AdjustSize.shared(theme.lang))
                .child(div().flex().flex_wrap().gap(unit(4.0)).children(buttons)));
        Some(layer.into_any_element())
    }
}
