use app_kit::{
    Lang, Size, Theme, Tip, Tone,
    button::{Button, ButtonStyle},
    entry::Entry,
    icon::{Icon, IconSource},
    popover::Popover,
    stack::{Fill, Stack},
    text::Text,
    unit,
};
use gpui::{
    AnyElement, App, Context, InteractiveElement, IntoElement, ParentElement,
    Role, SharedString, StatefulInteractiveElement, Styled, WeakEntity, Window, div,
};

use super::FreshSettings;
use crate::{Last, News, Stage, Word, updates};

const JELLY: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 55"><path fill="currentColor" fill-rule="evenodd" d="M5 30.5C5 16 17 7 32 7S59 16 59 30.5c0 3-2.4 5.5-5.4 5.5H51.88A6.6 6.6 0 0 1 41.35 43.68A6.6 6.6 0 0 1 32 43.63A6.6 6.6 0 0 1 22.65 43.68A6.6 6.6 0 0 1 12.12 36H10.4C7.4 36 5 33.5 5 30.5ZM21.4 25a2.6 4 0 1 0 5.2 0a2.6 4 0 1 0-5.2 0ZM37.4 25a2.6 4 0 1 0 5.2 0a2.6 4 0 1 0-5.2 0Z"/></svg>"#;

const LINKS: [(&str, &str, Word, Word, &str); 4] = [
    ("history", "history", Word::AboutHistory, Word::AboutHistoryHelp, "https://github.com/TixXin/fuyu/releases"),
    ("site", "globe", Word::AboutSite, Word::AboutSiteHelp, "https://fuyu.ing"),
    ("report", "message-circle-warning", Word::AboutReport, Word::AboutReportHelp, "https://github.com/TixXin/fuyu/issues/new"),
    ("source", "code-xml", Word::AboutSource, Word::AboutSourceHelp, "https://github.com/TixXin/fuyu"),
];

fn state(news: Option<&News>, lang: Lang) -> (SharedString, Tone) {
    let filled = |word: Word, version: &str| word.text(lang).replace("{}", version).into();
    let Some(news) = news else { return (Word::AboutFixed.shared(lang), Tone::Dim) };
    match &news.stage {
        Stage::Idle if news.last == Last::Current => (Word::AboutLatest.shared(lang), Tone::Good),
        Stage::Idle => (Word::AboutIdle.shared(lang), Tone::Dim),
        Stage::Checking => (Word::AboutChecking.shared(lang), Tone::Dim),
        Stage::Downloading(version) => (filled(Word::AboutDownloading, version), Tone::Info),
        Stage::Ready(version) => (filled(Word::AboutReady, version), Tone::Accent),
        Stage::Portable(version) => (filled(Word::AboutPortable, version), Tone::Accent),
        Stage::Installing(version) => (filled(Word::AboutInstalling, version), Tone::Info),
    }
}

pub(super) fn quit_button(this: WeakEntity<FreshSettings>, cx: &App) -> impl IntoElement + use<> {
    let theme = Theme::of(cx);
    let (colors, lang) = (theme.colors, theme.lang);
    let name = Word::QuitFuyu.shared(lang);
    div()
        .id("quit-fuyu")
        .role(Role::Button)
        .aria_label(name.clone())
        .focusable()
        .tab_stop(true)
        .size_full()
        .rounded(unit(8.0))
        .flex()
        .items_center()
        .justify_center()
        .text_color(colors.dim)
        .cursor_pointer()
        .focus_visible(move |style| style.border_1().border_color(colors.focus))
        .hover(move |style| style.bg(colors.danger).text_color(colors.on_danger))
        .tip(name, &theme)
        .on_click(move |_, _, cx| {
            cx.stop_propagation();
            let _ = this.update(cx, FreshSettings::ask_quit);
        })
        .child(Icon::new("power").size(Size::S))
}

pub fn quit_prompt(theme: &Theme, answer: impl Fn(bool, &mut Window, &mut App) + Clone + 'static) -> AnyElement {
    let lang = theme.lang;
    let cancel = answer.clone();
    let cancel = Button::new("cancel-quit", Word::QuitCancel.shared(lang))
        .on_press(move |window, cx| cancel(false, window, cx));
    let confirm = Button::new("confirm-quit", Word::QuitConfirm.shared(lang))
        .style(ButtonStyle::Primary)
        .tone(Tone::Danger)
        .on_press(move |window, cx| answer(true, window, cx));
    div().flex().flex_col().gap(theme.space(Size::Xl))
        .child(Text::plain("quit-title", Word::QuitAsk.shared(lang)).size(Size::L).bold(true))
        .child(div().flex().flex_wrap().justify_end().gap(theme.space(Size::S)).child(cancel).child(confirm))
        .into_any_element()
}

impl FreshSettings {
    pub fn ask_quit(&mut self, cx: &mut Context<Self>) {
        self.asking_quit = true;
        cx.notify();
    }

    pub(super) fn quit_dialog(&self, lang: Lang, cx: &Context<Self>) -> Popover {
        let view = cx.weak_entity();
        let dismiss = view.clone();
        Popover::middle("quit-dialog", self.asking_quit, move |_, cx| {
            let view = view.clone();
            quit_prompt(&Theme::of(cx), move |confirmed, _, cx| {
                let _ = view.update(cx, |this, cx| {
                    if !this.asking_quit {
                        return;
                    }
                    this.close_quit_dialog(cx);
                    if confirmed && !this.source.request_quit() {
                        this.say_problem(Word::NotDone, Word::QuitUnavailable.text(lang), cx);
                    }
                });
            })
        })
        .name(Word::QuitAsk.shared(lang))
        .own_shortcuts()
        .on_open(move |open, _, cx| {
            if !open {
                let _ = dismiss.update(cx, |this, cx| this.close_quit_dialog(cx));
            }
        })
    }

    fn close_quit_dialog(&mut self, cx: &mut Context<Self>) {
        self.asking_quit = false;
        cx.notify();
    }

    pub(super) fn about_head(&self, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let lang = theme.lang;
        let news = self.known.facts.updates.as_ref();
        let (words, tone) = state(news, lang);
        let (label, is_busy, stands_out) = match news.map(|news| &news.stage) {
            None => (None, false, false),
            Some(Stage::Idle) => (Some(Word::AboutCheck), false, false),
            Some(Stage::Ready(_)) => (Some(Word::AboutUpdate), false, true),
            Some(Stage::Portable(_)) => (Some(Word::AboutDownload), false, true),
            Some(_) => (Some(Word::AboutCheck), true, false),
        };
        let button = label.map(|label| {
            let this = cx.weak_entity();
            Button::new("check", label.shared(lang)).size(Size::L).busy(is_busy)
                .style(if stands_out { ButtonStyle::Primary } else { ButtonStyle::Plain })
                .on_press(move |window, cx| {
                    let _ = this.update(cx, |this, cx| this.pick_update(window, cx));
                })
        });
        let head = div().w_full().flex().flex_wrap().items_center().gap(unit(18.0))
            .child(div().flex_none().size(unit(64.0)).flex().items_center().justify_center()
                .child(Icon::new(IconSource::Svg(JELLY.into())).size(Size::Xl).scale(2.0).paint(Tone::Accent)))
            .child(div().flex_1().min_w(unit(170.0)).flex().flex_col().gap(theme.space(Size::Xs))
                .child(div().flex().items_baseline().gap(theme.space(Size::M))
                    .child(Text::plain("name", Word::AboutName.shared(lang)).size(Size::Xl).bold(true))
                    .child(Text::plain("version", env!("CARGO_PKG_VERSION")).paint(Tone::Dim).selectable(true)))
                .child(Text::plain("state", words).paint(tone).lines(2)))
            .children(button);
        Stack::new("about").fill(Fill::Card).padded(Size::Xl).child(head).into_any_element()
    }

    pub(super) fn about_links(&self, lang: Lang) -> AnyElement {
        let rows = LINKS.map(|(id, icon, word, help, link)| {
            Entry::new(id, word.shared(lang)).icon(icon).note(help.shared(lang))
                .after(Icon::new("arrow-up-right").size(Size::S).paint(Tone::Dim))
                .on_press(move |_, cx| cx.open_url(link))
                .into_any_element()
        });
        Stack::new("links").fill(Fill::Card).gap(Size::Xs).children(rows).into_any_element()
    }

    pub(super) fn is_in_about_head(key: &str) -> bool {
        key == updates::CHECK || key == "update-version"
    }
}
