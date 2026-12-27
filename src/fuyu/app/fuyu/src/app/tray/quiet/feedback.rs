#[cfg(test)]
mod tests;

use std::{
    cell::{OnceCell, RefCell},
    rc::{Rc, Weak},
    sync::{Arc, atomic::{AtomicBool, Ordering}},
};

use app_kit::{Theme, Tone, scope, toast::Toast};
use app_shell_core::arbiter::{banner::Banner, outlet::Errand};
use app_shell_native::{Kind, Panel, Pixels, Spot, cursor, nearest, screens};
use app_shell_settings::BehaviorError;
use futures::{channel::oneshot, future::{Either, select}};
use gpui::{
    AppContext, AsyncApp, Bounds, Context, IntoElement, ParentElement, Render, Styled, Window,
    WindowBackgroundAppearance, WindowBounds, WindowKind, WindowOptions, div, point, px, size,
};

use super::{Front, Queue};
use crate::{app::SAYS_WHO, ring::FUYU, toasts::Slips, words::Lang};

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

pub(super) struct Current {
    _cancel: oneshot::Sender<()>,
    fallback: OnceCell<Arc<Fallback>>,
}

impl Drop for Current {
    fn drop(&mut self) {
        if let Some(fallback) = self.fallback.get() {
            fallback.withdraw();
        }
    }
}

struct Attempt {
    current: Weak<Current>,
    stop: oneshot::Receiver<()>,
    id: String,
}

impl Queue {
    fn warn(&mut self, on: bool) -> Attempt {
        let (cancel, stop) = oneshot::channel();
        let warning = Rc::new(Current { _cancel: cancel, fallback: OnceCell::new() });
        let current = Rc::downgrade(&warning);
        self.warning_number += 1;
        self.warning = Some((on, warning));
        Attempt { current, stop, id: format!("{ID}-{}", self.warning_number) }
    }
}

struct Fallback {
    slips: Arc<Slips>,
    id: String,
    retired: Arc<AtomicBool>,
    sent: AtomicBool,
}

impl Fallback {
    fn post(&self, text: String, mut stop: oneshot::Receiver<()>) {
        if stop.try_recv().is_err() {
            return;
        }
        let banner = Banner { plugin: FUYU.to_owned(), id: self.id.clone(), title: text, ..Banner::default() };
        self.slips.sounds_by_itself(FUYU, &self.id, true);
        if matches!(stop.try_recv(), Ok(None)) && self.slips.show_fallback(banner, &self.retired) {
            self.sent.store(true, Ordering::Release);
        }
        self.slips.sounds_by_itself(FUYU, &self.id, false);
    }

    fn withdraw(&self) {
        self.retired.store(true, Ordering::Release);
        if self.sent.swap(false, Ordering::AcqRel) {
            self.slips.send(Errand::Close { plugin: FUYU.to_owned(), id: self.id.clone() });
        }
    }
}

impl Attempt {
    fn fallback(self, text: String, slips: Arc<Slips>) -> Option<(impl FnOnce() + Send, impl FnOnce())> {
        let Self { current, stop, id } = self;
        let owner = current.upgrade()?;
        let notice = Fallback { slips, id, retired: Arc::default(), sent: AtomicBool::new(false) };
        let fallback = Arc::clone(owner.fallback.get_or_init(|| Arc::new(notice)));
        let sending = Arc::clone(&fallback);
        let post = move || sending.post(text, stop);
        let returned = move || {
            if current.upgrade().is_none() {
                fallback.withdraw();
            }
        };
        Some((post, returned))
    }

    async fn finish(self, shown: bool, text: String, slips: Arc<Slips>, cx: &AsyncApp) {
        if shown {
            return;
        }
        let Some((post, returned)) = self.fallback(text, slips) else { return };
        cx.background_executor().spawn(async move { post() }).await;
        returned();
    }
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

async fn show(text: String, attempt: &mut Attempt, cx: &mut AsyncApp) -> bool {
    if attempt.current.upgrade().is_none() {
        return false;
    }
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
    if let Some(panel) = &panel && attempt.current.upgrade().is_some() {
        let (send, ready) = oneshot::channel();
        let current = attempt.current.clone();
        panel.soon(move |panel| {
            if !send.is_canceled() && current.upgrade().is_some() {
                panel.pass_through(true);
                panel.fit(at);
                panel.show(true);
                _ = send.send(panel.visible());
            }
        });
        let until = select(&mut attempt.stop, cx.background_executor().timer(SAYS_WHO));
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
        let mut attempt = self.quiet.0.borrow_mut().warn(on);
        let slips = Arc::clone(&self.slips);
        cx.spawn(async move |cx| {
            let shown = show(text.clone(), &mut attempt, cx).await;
            attempt.finish(shown, text, slips, cx).await;
        }).detach();
    }
}
