use std::{cell::RefCell, rc::Rc, sync::Arc};

use app_kit::{Theme, Tone, scope, toast::Toast};
use app_shell_core::arbiter::{banner::Banner, outlet::Errand};
use app_shell_native::{Kind, Panel, Pixels, Spot, cursor, nearest, screens};
use app_shell_settings::BehaviorError;
use futures::{channel::oneshot, future::{Either, select}};
use gpui::{
    AppContext, AsyncApp, Bounds, Context, IntoElement, ParentElement, Render, Styled, Window,
    WindowBackgroundAppearance, WindowBounds, WindowKind, WindowOptions, div, point, px, size,
};

use super::Front;
use crate::{app::SAYS_WHO, ring::FUYU, words::Lang};

const ID: &str = "tray-quiet-unsaved";
const WIDTH: f32 = 440.0;
const HEIGHT: f32 = 108.0;

pub(super) fn message(lang: Lang, on: bool, error: BehaviorError) -> String {
    let reason = match (lang, error) {
        (Lang::Zh, BehaviorError::InvalidData) => "游戏勿扰设置有误，未保存。当前",
        (Lang::Zh, BehaviorError::Conflict) => "游戏勿扰已在别处更改，本次未保存。当前",
        (Lang::Zh, _) => "游戏勿扰未保存。当前",
        (Lang::En, BehaviorError::InvalidData) => "Invalid game mode setting. Not saved. Currently ",
        (Lang::En, BehaviorError::Conflict) => "Game mode changed elsewhere. Not saved. Currently ",
        (Lang::En, _) => "Game mode was not saved. Currently ",
    };
    let state = match (lang, on) {
        (Lang::Zh, true) => "开启",
        (Lang::Zh, false) => "关闭",
        (Lang::En, true) => "on.",
        (Lang::En, false) => "off.",
    };
    format!("{reason}{state}")
}

struct Warning(Toast);

impl Render for Warning {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::of(cx);
        let toast = self.0.laid_over(&theme);
        scope(theme, div().size_full().relative().child(toast))
    }
}

fn placement() -> Option<Pixels> {
    let displays = screens();
    let screen = cursor().and_then(|at| nearest(&displays, Spot::At(at)))
        .or_else(|| displays.iter().find(|screen| screen.primary))?;
    let work = screen.work;
    let width = work.width().min((WIDTH * screen.scale).round() as i32);
    let height = work.height().min((HEIGHT * screen.scale).round() as i32);
    let area = Pixels::new(work.left + (work.width() - width) / 2, work.bottom - height, width, height);
    (!area.is_empty()).then_some(area)
}

async fn show(text: String, stop: &mut oneshot::Receiver<()>, cx: &mut AsyncApp) -> bool {
    let Some(at) = placement() else { return false };
    let bounds = Bounds::new(point(px(0.0), px(0.0)), size(px(WIDTH), px(HEIGHT)));
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        focus: false,
        show: false,
        titlebar: None,
        kind: WindowKind::PopUp,
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        window_background: WindowBackgroundAppearance::Transparent,
        ..WindowOptions::default()
    };
    let kept = Rc::new(RefCell::new(None));
    let slot = Rc::clone(&kept);
    let opening = cx.update(|cx| cx.open_window(options, move |window: &mut Window, cx| {
        *slot.borrow_mut() = Panel::adopt(window, Kind::Popup, Rc::new(|_| {})).ok();
        cx.new(|_| Warning(Toast::new(ID, text).tone(Tone::Warn).icon("triangle-alert")))
    }));
    let Ok(window) = opening.await else { return false };
    let panel = kept.borrow_mut().take();
    let mut shown = false;
    if let Some(panel) = &panel && stop.try_recv().is_ok() {
        let (send, ready) = oneshot::channel();
        panel.soon(move |panel| {
            if !send.is_canceled() {
                panel.pass_through(true);
                panel.fit(at);
                panel.show(true);
                _ = send.send(panel.visible());
            }
        });
        let until = select(stop, cx.background_executor().timer(SAYS_WHO));
        match select(ready, until).await {
            Either::Left((Ok(true), until)) => {
                shown = true;
                _ = until.await;
            }
            Either::Right((Either::Left(_), _)) => shown = true,
            _ => {}
        }
    }
    drop(window.update(cx, |_, window, _| window.remove_window()));
    shown
}

impl Front {
    pub(super) fn quiet_warning(&self, on: bool, error: BehaviorError, cx: &mut AsyncApp) {
        let text = message(self.lang.get(), on, error);
        let (cancel, mut stop) = oneshot::channel();
        self.quiet.0.borrow_mut().warning = Some((on, cancel));
        let slips = Arc::clone(&self.slips);
        cx.spawn(async move |cx| {
            if show(text.clone(), &mut stop, cx).await {
                return;
            }
            cx.background_executor().spawn(async move {
                if stop.try_recv().is_err() {
                    return;
                }
                slips.sounds_by_itself(FUYU, ID, true);
                slips.send(Errand::Show(Banner {
                    plugin: FUYU.to_owned(),
                    id: ID.to_owned(),
                    title: text,
                    ..Banner::default()
                }));
            }).detach();
        }).detach();
    }
}
