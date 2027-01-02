use std::{rc::Rc, time::{Duration, Instant}};

use app_kit::{Lang, Size, Theme, button::{Button, ButtonStyle}, empty::{Empty, EmptyKind}, stack::{Align, Stack}};
use app_shell_core::popup::Anchor;
use app_shell_ui::Popup;
use fuyu_api::{Failure, PageMisfit, PointEntry};
use gpui::{AnyElement, App, IntoElement, ParentElement, Styled, div};

use super::{
    NativePage,
    super::{At, Bridge, Inside, Native, anchor, edge, missing, reconcile, web::PageFile},
};

const FALLS: usize = 3;
const FALLS_WITHIN: Duration = Duration::from_secs(60);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in super::super) enum Trouble {
    Fell { was_shown: bool, can_retry: bool },
    NoProgram,
    Misfit(PageMisfit),
}

fn centred(notice: impl IntoElement, theme: &Theme) -> AnyElement {
    div().size_full().flex().items_center().justify_center().bg(theme.colors.base).child(notice).into_any_element()
}

impl Bridge {
    pub(in super::super) fn page_at(&self, at: &At) -> Option<Rc<NativePage>> {
        match &self.popups.borrow().get(at)?.native {
            Native::Page(page) => Some(Rc::clone(page)),
            Native::Popup(_) | Native::Strip(_) => None,
        }
    }

    pub(in super::super) fn runs_page(&self, at: &At) -> bool {
        self.page_at(at).is_some()
    }

    fn may_fall_again(&self, plugin: &str, now: Instant) -> bool {
        let mut falls = self.places.page_falls.borrow_mut();
        let times = falls.entry(plugin.to_owned()).or_default();
        times.retain(|then| now.duration_since(*then) < FALLS_WITHIN);
        times.push_back(now);
        if times.len() > FALLS {
            times.pop_front();
        }
        times.len() < FALLS
    }

    pub(super) fn page_fell(&self, host: &Rc<Inside>, greeted: bool, cx: &mut App) {
        let can_retry = self.may_fall_again(&host.at.plugin, cx.background_executor().now());
        let was_shown = host.info.borrow().visible;
        log::warn!("plugins: the page of {} {}", host.at.plugin, if was_shown { "closed unexpectedly" } else { "did not open" });
        let trouble = Trouble::Fell { was_shown, can_retry };
        self.draws_itself(host, Some(trouble), cx);
        let program = self.places.page_program.borrow().get().cloned();
        if let Some(program) = program.filter(|_| !greeted) {
            let host = host.me.clone();
            cx.spawn(async move |cx| {
                let went_back = program.goes_back().await.is_ok();
                let Some(host) = host.upgrade() else { return };
                cx.update(|cx| {
                    if host.trouble.get() != Some(trouble) {
                        return;
                    }
                    if went_back && let Some(bridge) = host.page_callback(cx) {
                        let _ = bridge.tries_page(&host, cx);
                    } else {
                        host.answered(Err(Failure::new("failed", "the page did not open")));
                    }
                });
            }).detach();
        } else {
            host.answered(Err(Failure::new("failed", "the page did not open")));
        }
    }

    pub(in super::super) fn turn_native(&self, host: &Rc<Inside>, cx: &mut App) {
        if !self.paged.borrow().contains(host.at.plugin.as_ref()) {
            return self.draws_itself(host, None, cx);
        }
        let _ = self.tries_page(host, cx);
    }

    pub(in super::super) fn tries_page(&self, host: &Rc<Inside>, cx: &mut App) -> Result<(), Failure> {
        match self.declared_point(&host.at).and_then(|point| self.page_file(&host.at, &point)) {
            Ok(Some(page)) => self.turns_to_page(host, page, cx),
            Ok(None) => {
                self.draws_itself(host, None, cx);
                if host.info.borrow().visible {
                    host.answered(Ok(()));
                }
                Ok(())
            }
            Err(why) => {
                log::info!("plugins: the window of {} stays as it was drawn: {why}", host.at.plugin);
                host.answered(Err(why.clone()));
                Err(why)
            }
        }
    }

    pub(in super::super) fn has_regular_view(&self, at: &At) -> bool {
        self.declared_point(at).is_ok_and(|point| point.page_by_choice())
    }

    pub(in super::super) fn use_regular_view(&self, host: &Rc<Inside>, cx: &mut App) {
        if !self.has_regular_view(&host.at) {
            return;
        }
        self.draws_itself(host, None, cx);
        if host.info.borrow().visible {
            host.answered(Ok(()));
        }
    }

    fn declared_point(&self, at: &At) -> Result<PointEntry, Failure> {
        let plugins = self.kernel().ok_or_else(missing)?.plugins();
        reconcile::point(plugins.iter().find(|plugin| plugin.id == at.plugin), at).cloned()
    }

    fn put_native(&self, host: &Inside, native: Native) -> Option<Native> {
        self.popups.borrow_mut().get_mut(&host.at).map(|held| std::mem::replace(&mut held.native, native))
    }

    fn turns_to_page(&self, host: &Rc<Inside>, page: PageFile, cx: &mut App) -> Result<(), Failure> {
        let native = Rc::<NativePage>::default();
        let waited = host.trouble.get() == Some(Trouble::NoProgram) && !host.hidden.get();
        let was_visible = host.info.borrow().visible;
        let reset = {
            let mut info = host.info.borrow_mut();
            let changed = info.topmost || info.click_through || info.hide_from_capture;
            info.topmost = false;
            info.click_through = false;
            info.hide_from_capture = false;
            changed
        };
        host.shown(self, false, cx);
        if reset && !was_visible {
            host.publish(self);
        }
        let window = host.window.take();
        if let Some(owner) = &page.owner {
            host.page_owner.replace(Some(owner.clone()));
        }
        host.page.replace(Some(page));
        if !waited {
            host.trouble.take();
            Self::drop_getting(host, cx);
        }
        if let Some(Native::Popup(popup)) = self.put_native(host, Native::Page(Rc::clone(&native))) {
            if waited && popup.read(cx).is_open() {
                if reset {
                    popup.update(cx, |popup, cx| {
                        popup.topmost(false);
                        popup.click_through(false, cx);
                        popup.hide_from_capture(false);
                    });
                }
                native.cover.replace(Some(popup));
                if let Some(window) = window {
                    cx.defer(move |cx| drop(window.update(cx, |_, window, _| window.refresh())));
                }
            } else {
                host.trouble.take();
                Self::drop_getting(host, cx);
                popup.update(cx, Popup::close);
            }
        }
        if !host.hidden.get() && let Err(error) = native.open(host, true, cx) {
            host.reject(self, error.clone(), cx);
            return Err(error);
        }
        Ok(())
    }

    pub(super) fn draws_itself(&self, host: &Rc<Inside>, trouble: Option<Trouble>, cx: &mut App) {
        if trouble != Some(Trouble::NoProgram) {
            Self::drop_getting(host, cx);
        }
        if trouble.is_none() {
            host.page_owner.take();
        }
        if !self.runs_page(&host.at) {
            host.page.take();
            host.trouble.set(trouble);
            return self.draws_again(host, cx);
        }
        let plan = self.declared_point(&host.at).and_then(|point| {
            let kernel = self.kernel().ok_or_else(missing)?;
            edge::Plan::new(&point, None, |stays| anchor(&kernel, &host.at.plugin, &point, stays))
        });
        let was = host.info.borrow().bounds;
        let place = host.ready.get().then_some(Anchor::At((was.x, was.y)));
        host.shown(self, false, cx);
        host.page.take();
        host.trouble.set(trouble);
        let popup = match plan.and_then(|plan| plan.make(self, host, None, cx)) {
            Ok(popup) => popup,
            Err(error) => return host.reject(self, error, cx),
        };
        if let Some(Native::Page(page)) = self.put_native(host, Native::Popup(popup.clone())) {
            page.stop(self, cx);
        }
        if !host.hidden.get() {
            popup.update(cx, |popup, cx| popup.open_at(place, cx));
        }
    }
}

impl Inside {
    pub(in super::super) fn explain(&self, trouble: Trouble, cx: &App) -> AnyElement {
        let theme = Theme::of(cx);
        let say = |zh: &'static str, en: &'static str| if theme.lang == Lang::Zh { zh } else { en };
        let (was_shown, can_retry) = match trouble {
            Trouble::Fell { was_shown, can_retry } => (was_shown, can_retry),
            Trouble::NoProgram => return self.tells_of_program(cx),
            Trouble::Misfit(why) => {
                let (title, hint) = if why == PageMisfit::TooNew {
                    (say("浮屿要更新", "Fuyu needs an update"), say("这个插件的页面是给更新的浮屿做的，更新后再打开", "This plugin's page was made for a newer Fuyu. Update Fuyu and open it again"))
                } else {
                    (say("这个插件要更新", "This plugin needs an update"), say("它的页面是给旧版浮屿做的，现在打不开了", "Its page was made for an older Fuyu and can no longer be opened"))
                };
                return centred(Empty::new("page", EmptyKind::Failed, title).hint(hint), &theme);
            }
        };
        let title = if was_shown { say("页面意外关闭了", "The page closed unexpectedly") } else { say("页面没打开", "The page did not open") };
        let hint = if can_retry {
            say("浮屿和插件都没受影响，没发出去的字可能丢了", "Fuyu and the plugin are fine. What you had not sent may be lost")
        } else {
            say("一分钟里出了三次问题，先关掉窗口。过一会儿还是这样，就告诉插件作者", "It failed three times in a minute. Close the window, and tell the plugin's author if it keeps happening")
        };
        let mut empty = Empty::new("page", EmptyKind::Failed, title).hint(hint);
        if can_retry {
            let me = self.me.clone();
            empty = empty.action(Button::new("again", say("重新打开", "Open again")).style(ButtonStyle::Primary).on_press(move |_, cx| {
                let me = me.clone();
                cx.defer(move |cx| {
                    let Some(host) = me.upgrade() else { return };
                    if host.trouble.get() == Some(trouble)
                        && let Some(bridge) = host.page_callback(cx)
                    {
                        let _ = bridge.tries_page(&host, cx);
                    }
                });
            }));
        }
        if let Some(fallback) = self.regular_view_button(theme.lang) {
            return centred(Stack::new("page-fell").gap(Size::S).align(Align::Center).child(empty).child(fallback), &theme);
        }
        centred(empty, &theme)
    }
}
