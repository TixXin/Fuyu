use std::{rc::Rc, sync::Arc};

use app_kit::{Ground, Radius, Size, Theme, stage};
use app_shell_settings::{Desk, Source, Word, quit_prompt, worn_ground};
use gpui::{
    App, AppContext, Bounds, Context, InteractiveElement, IntoElement, KeyDownEvent, ParentElement,
    Render, Role, StatefulInteractiveElement, Styled, Window, WindowBackgroundAppearance, WindowBounds, WindowHandle, WindowOptions,
    div, px, size,
};

use super::{Fresh, Settings, to_the_front};

#[derive(Default)]
pub(super) enum Prompt {
    #[default]
    Closed,
    Opening,
    Open(WindowHandle<Quit>),
}

pub(super) struct Quit {
    desk: Arc<Desk>,
    ground: Ground,
}

impl Render for Quit {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Rc::new(Theme::of(cx).on(self.ground));
        let desk = self.desk.clone();
        let content = quit_prompt(&theme, move |confirmed, window, _| {
            if confirmed && !desk.request_quit() {
                log::warn!("the tray could not request shutdown");
            }
            window.remove_window();
        });
        let panel = div()
            .id("tray-quit")
            .role(Role::Dialog)
            .aria_label(Word::QuitAsk.shared(theme.lang))
            .size_full()
            .flex()
            .flex_col()
            .justify_center()
            .bg(theme.colors.popup)
            .border_1()
            .border_color(theme.colors.line_strong)
            .rounded(theme.radius(Radius::Large))
            .p(theme.space(Size::L))
            .child(content);
        div().size_full()
            .on_key_down(|event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    cx.stop_propagation();
                    window.remove_window();
                }
            })
            .child(stage(theme, panel))
    }
}

impl Settings {
    pub fn ask_quit(&self, cx: &mut App) {
        let current = match *self.quit.borrow() {
            Prompt::Opening => return,
            Prompt::Open(window) => Some(window),
            Prompt::Closed => None,
        };
        if current.is_some_and(|window| to_the_front(window, |_, _, _| {}, cx)) {
            return;
        }
        if let Fresh::Opening(opening) = &mut *self.fresh.borrow_mut() {
            opening.quit = true;
            return;
        }
        if let Some(window) = self.fresh_window()
            && to_the_front(window, |view, _, cx| view.ask_quit(cx), cx)
        {
            return;
        }
        self.quit.replace(Prompt::Opening);
        let scale = Theme::of(cx).font_scale.max(1.0);
        let bounds = Bounds::centered(None, size(px(320.0 * scale), px(112.0 * scale)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: None,
            is_resizable: false,
            is_minimizable: false,
            window_background: WindowBackgroundAppearance::Transparent,
            ..WindowOptions::default()
        };
        let (desk, ground) = (self.desk(), worn_ground(&self.kept));
        let opening = cx.open_window(options, move |window, cx| cx.new(|cx| {
            cx.observe_window_activation(window, |_, window, _| {
                if !window.is_window_active() {
                    window.remove_window();
                }
            }).detach();
            Quit { desk, ground }
        }));
        let slot = self.quit.clone();
        cx.spawn(async move |cx| match opening.await {
            Ok(window) => {
                let shown = cx.update(|cx| {
                    if window.update(cx, |_, _, _| ()).is_err() {
                        slot.replace(Prompt::Closed);
                        return false;
                    }
                    slot.replace(Prompt::Open(window));
                    if !to_the_front(window, |_, _, _| {}, cx) {
                        slot.replace(Prompt::Closed);
                        return false;
                    }
                    true
                });
                if !shown {
                    log::warn!("could not show quit confirmation: window closed while opening");
                }
            }
            Err(error) => {
                slot.replace(Prompt::Closed);
                log::error!("could not show quit confirmation: {error:#}");
            }
        }).detach();
    }
}
