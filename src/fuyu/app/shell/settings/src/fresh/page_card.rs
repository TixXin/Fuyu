use app_kit::{
    Lang, Size, Tone,
    button::{Button, ButtonStyle},
    stack::{Fill, Stack},
    text::Text,
};
use gpui::{AnyElement, AppContext, Context, IntoElement, ParentElement, SharedString, Styled, div};

use super::{FreshSettings, plugins::views::say, toolbar::MEGABYTE};
use crate::{NodeFailure, PageFiles};

#[derive(Default)]
pub(super) struct PagePanel {
    files: Option<PageFiles>,
    busy: bool,
    failure: Option<NodeFailure>,
}

fn kept_by(files: &PageFiles, lang: Lang) -> Option<SharedString> {
    if files.is_running {
        return Some(say(lang, ("有插件的页面正开着，关掉才能删", "A plugin's page is open. Close it before removing this")));
    }
    (files.users > 0).then(|| match lang {
        Lang::Zh => format!("{} 个插件在用。关掉它们的「用原生页面」或停用它们，才能删", files.users).into(),
        _ => format!("Used by {} plugins. Turn off their native page or the plugins before removing this", files.users).into(),
    })
}

fn why_not(why: NodeFailure, lang: Lang) -> SharedString {
    say(lang, match why {
        NodeFailure::Busy => ("正在用着，没有删", "It is in use and was not removed"),
        _ => ("没删掉，稍后再试", "It was not removed. Try again later"),
    })
}

impl FreshSettings {
    pub(super) fn read_page_files(&self, cx: &mut Context<Self>) {
        let Some(program) = self.source.page_program() else { return };
        cx.spawn(async move |this, cx| {
            let files = cx.background_spawn(async move { program.files().await }).await;
            let _ = this.update(cx, |this, cx| {
                this.page.files = files.ok().filter(|files| files.bytes > 0);
                cx.notify();
            });
        }).detach();
    }

    fn remove_page_files(&mut self, cx: &mut Context<Self>) {
        let Some(program) = self.source.page_program().filter(|_| !self.page.busy) else { return };
        self.page.busy = true;
        self.page.failure = None;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let removed = cx.background_spawn(async move { program.remove().await }).await;
            let _ = this.update(cx, |this, cx| {
                this.page.busy = false;
                this.page.failure = removed.err();
                this.read_page_files(cx);
                cx.notify();
            });
        }).detach();
    }

    pub(super) fn page_card(&self, lang: Lang, cx: &Context<Self>) -> Option<AnyElement> {
        let files = self.page.files.as_ref()?;
        let kept = kept_by(files, lang);
        let size = files.bytes as f64 / MEGABYTE;
        let version = files.version.as_deref().map(|version| format!("{version} · ")).unwrap_or_default();
        let this = cx.weak_entity();
        let remove = Button::new("page-remove", say(lang, ("删除", "Remove")))
            .style(ButtonStyle::Ghost)
            .size(Size::S)
            .confirm(say(lang, ("再点一次删除", "Press again to remove")))
            .busy(self.page.busy)
            .disabled(kept.is_some())
            .on_press(move |_, cx| {
                let _ = this.update(cx, |this, cx| this.remove_page_files(cx));
            });
        let help = say(lang, ("画插件原生页面的小程序。删掉后，再打开这种页面时会重新下载", "Draws the native pages of plugins. After removing it, opening such a page downloads it again"));
        Some(
            Stack::new("page-program")
                .fill(Fill::Card)
                .padded(Size::L)
                .gap(Size::M)
                .child(Text::plain("page-title", say(lang, ("原生页面程序", "Native page program"))).bold(true))
                .child(Text::plain("page-size", format!("{version}{size:.1} MB")).size(Size::S).paint(Tone::Dim))
                .child(Text::plain("page-help", help).size(Size::Xs).paint(Tone::Dim).lines(3))
                .children(kept.map(|why| Text::plain("page-kept", why).size(Size::Xs).paint(Tone::Dim).lines(3)))
                .children(self.page.failure.map(|why| Text::plain("page-failure", why_not(why, lang)).size(Size::Xs).paint(Tone::Warn).lines(2)))
                .child(div().flex().child(remove))
                .into_any_element(),
        )
    }
}
