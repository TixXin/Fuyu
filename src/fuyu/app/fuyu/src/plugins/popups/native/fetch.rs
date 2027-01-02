use std::rc::Rc;

use app_kit::{
    Amount, Lang, Size, Theme, Tone,
    button::{Button, ButtonStyle},
    empty::{Empty, EmptyKind},
    progress::Progress,
    stack::{Align, Stack},
    text::Text,
};
use app_shell_settings::NodeFailure;
use fuyu_api::Failure;
use gpui::{AnyElement, App, IntoElement, ParentElement, Styled, Task, div, px};

use super::{Bridge, Inside, Trouble};
use crate::page_program::Fetched;

const MEGABYTE: f64 = 1_048_576.0;
const WIDE: f32 = 260.0;

pub(in super::super) enum Getting {
    Now { seq: u64, at: Option<(u64, u64)>, _work: Task<()> },
    Opening,
    Stopped,
    Failed(NodeFailure),
}

impl Bridge {
    pub(super) fn waits_for_program(&self, host: &Rc<Inside>, cx: &mut App) {
        self.gets_program(host, cx);
        self.draws_itself(host, Some(Trouble::NoProgram), cx);
    }

    pub(in super::super) fn gets_program(&self, host: &Rc<Inside>, cx: &mut App) {
        if matches!(&*host.getting.borrow(), Some(Getting::Now { .. })) {
            return;
        }
        let Some(program) = self.places.page_program.borrow().get().cloned() else { return };
        let seq = host.getting_seq.get().wrapping_add(1);
        host.getting_seq.set(seq);
        let (mut told, me, weak) = (program.fetch(), self.me.clone(), host.me.clone());
        let work = cx.spawn(async move |cx| {
            while let Some(news) = told.recv().await {
                let (Some(bridge), Some(host)) = (me.upgrade(), weak.upgrade()) else { return };
                cx.update(|cx| bridge.hears_of_program(&host, seq, news, cx));
            }
        });
        let was = host.getting.replace(Some(Getting::Now { seq, at: None, _work: work }));
        cx.defer(move |_| drop(was));
        Self::refresh_waiting(host, cx);
    }

    fn hears_of_program(&self, host: &Rc<Inside>, seq: u64, news: Fetched, cx: &mut App) {
        if host.page_callback(cx).is_none() || host.trouble.get() != Some(Trouble::NoProgram) {
            return;
        }
        if !matches!(&*host.getting.borrow(), Some(Getting::Now { seq: now, .. }) if *now == seq) {
            return;
        }
        match news {
            Fetched::At { have, all } => {
                if let Some(Getting::Now { at, .. }) = &mut *host.getting.borrow_mut() {
                    *at = Some((have, all));
                }
                Self::refresh_waiting(host, cx);
            }
            Fetched::Done(result) => {
                let failed = result.err();
                let was = host.getting.replace(Some(failed.map_or(Getting::Opening, Getting::Failed)));
                cx.defer(move |_| drop(was));
                if let Some(why) = failed {
                    host.answered(Err(Failure::new(Failure::NOT_READY, format!("the page program download failed: {why:?}"))));
                    return Self::refresh_waiting(host, cx);
                }
                let _ = self.tries_page(host, cx);
            }
        }
    }

    fn refresh_waiting(host: &Inside, cx: &mut App) {
        if let Some(window) = host.window.get() {
            cx.defer(move |cx| drop(window.update(cx, |_, window, _| window.refresh())));
        }
    }

    pub(in super::super) fn drop_getting(host: &Inside, cx: &mut App) {
        let was = host.getting.take();
        if was.is_some() {
            cx.defer(move |_| drop(was));
        }
    }

    pub(in super::super) fn stops_getting(&self, host: &Rc<Inside>, cx: &mut App) {
        let _ = self;
        let was = host.getting.replace(Some(Getting::Stopped));
        cx.defer(move |_| drop(was));
        host.answered(Err(Failure::new(Failure::CANCELLED, "the page program download was cancelled")));
        Self::refresh_waiting(host, cx);
    }
}

fn why_not(why: NodeFailure, lang: Lang) -> &'static str {
    let (zh, en) = match why {
        NodeFailure::Network => ("连不上下载的地方，检查网络后再试", "Could not reach the download. Check your connection and try again"),
        NodeFailure::Archive | NodeFailure::Program => ("下到的文件不对，已经丢掉，再试会重新下", "What came was not right and was thrown away. Try again to download it anew"),
        NodeFailure::DiskFull => ("磁盘空间不够，腾出一些再试", "The disk is full. Free some space and try again"),
        NodeFailure::Disk => ("写不进浮屿的数据文件夹，检查后再试", "Could not write to the folder Fuyu keeps its data in. Check it and try again"),
        NodeFailure::Busy => ("它正在用着，关掉别的插件页面再试", "It is in use. Close the pages of other plugins and try again"),
        _ => ("过一会儿再试", "Try again in a while"),
    };
    if lang == Lang::Zh { zh } else { en }
}

impl Inside {
    fn program_button(
        &self,
        id: &'static str,
        word: &'static str,
        style: ButtonStyle,
        press: fn(&Bridge, &Rc<Self>, &mut App),
    ) -> Button {
        let me = self.me.clone();
        Button::new(id, word).style(style).on_press(move |_, cx| {
            let me = me.clone();
            cx.defer(move |cx| {
                let Some(host) = me.upgrade() else { return };
                if let Some(bridge) = host.page_callback(cx) {
                    press(&bridge, &host, cx);
                }
            });
        })
    }

    pub(super) fn regular_view_button(&self, lang: Lang) -> Option<Button> {
        self.bridge()?.has_regular_view(&self.at).then(|| {
            let word = if lang == Lang::Zh { "改用普通界面" } else { "Use regular view" };
            let me = self.me.clone();
            Button::new("regular-view", word).style(ButtonStyle::Plain).on_press(move |_, cx| {
                let me = me.clone();
                cx.defer(move |cx| {
                    let Some(host) = me.upgrade() else { return };
                    if host.trouble.get().is_some()
                        && let Some(bridge) = host.page_callback(cx)
                    {
                        bridge.use_regular_view(&host, cx);
                    }
                });
            })
        })
    }

    pub(super) fn tells_of_program(&self, cx: &App) -> AnyElement {
        let theme = Theme::of(cx);
        let say = |zh: &'static str, en: &'static str| if theme.lang == Lang::Zh { zh } else { en };
        let Some(bridge) = self.bridge() else { return div().into_any_element() };
        let size = bridge.places.page_program.borrow().get().map_or(0, |program| program.bytes()) as f64 / MEGABYTE;
        let once = match theme.lang {
            Lang::Zh => format!("插件的页面要用一个 {size:.0} MB 的小程序，只下载这一次"),
            _ => format!("The plugin's page needs a small program of {size:.0} MB. It is downloaded only once"),
        };
        let inside = match &*self.getting.borrow() {
            Some(Getting::Now { at, .. }) => {
                let title = say("正在准备页面", "Getting the page ready");
                let done = at.map(|(have, all)| (have as f64 / all.max(1) as f64, format!("{:.1} / {:.1} MB", have as f64 / MEGABYTE, all as f64 / MEGABYTE)));
                let bar = done.map(|(share, text)| {
                    Stack::new("how-far").gap(Size::Xs).align(Align::Center)
                        .child(div().w(px(WIDE)).child(Progress::new("bar", title, Amount::Value(share)).size(Size::S)))
                        .child(Text::plain("mb", text).size(Size::S).paint(Tone::Dim))
                });
                Stack::new("getting").gap(Size::M).align(Align::Center)
                    .child(Empty::new("page", EmptyKind::Nothing, title).icon("download").hint(once))
                    .children(bar)
                    .child(self.program_button("stop", say("取消", "Cancel"), ButtonStyle::Plain, Bridge::stops_getting))
                    .into_any_element()
            }
            Some(Getting::Opening) => Empty::new("page", EmptyKind::Loading, say("正在打开页面", "Opening the page"))
                .hint(say("第一次打开要多等几秒", "The first time takes a few seconds"))
                .into_any_element(),
            Some(Getting::Failed(why)) => {
                let empty = Empty::new("page", EmptyKind::Failed, say("没下载成", "The download did not finish"))
                    .hint(why_not(*why, theme.lang))
                    .action(self.program_button("again", say("再试一次", "Try again"), ButtonStyle::Primary, Bridge::gets_program));
                match self.regular_view_button(theme.lang) {
                    Some(fallback) => Stack::new("getting-failed").gap(Size::S).align(Align::Center).child(empty).child(fallback).into_any_element(),
                    None => empty.into_any_element(),
                }
            }
            Some(Getting::Stopped) | None => {
                let empty = Empty::new("page", EmptyKind::Nothing, say("还差一个小程序", "One small program is missing"))
                    .icon("download")
                    .hint(once)
                    .action(self.program_button("get", say("下载", "Download"), ButtonStyle::Primary, Bridge::gets_program));
                match self.regular_view_button(theme.lang) {
                    Some(fallback) => Stack::new("getting-stopped").gap(Size::S).align(Align::Center).child(empty).child(fallback).into_any_element(),
                    None => empty.into_any_element(),
                }
            }
        };
        div().size_full().flex().items_center().justify_center().bg(theme.colors.base).child(inside).into_any_element()
    }
}
