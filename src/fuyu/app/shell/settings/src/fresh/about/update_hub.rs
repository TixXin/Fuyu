use std::sync::Arc;

use app_kit::{Lang, Radius, Size, Theme, Tone, badge::Badge, button::{Button, ButtonStyle}, text::Text, unit};
use gpui::{AnyElement, Context, InteractiveElement, IntoElement, ParentElement, SharedString, Styled, div, relative};

use crate::{Last, News, Stage, Word, fresh::{FreshSettings, update_words::UpdateWord}};

fn reason(detail: &str, lang: Lang) -> SharedString {
    if detail == "the network is not up" {
        return UpdateWord::ReasonOffline.shared(lang);
    }
    match detail.strip_prefix("the server answered ") {
        Some("404") => UpdateWord::ReasonMissing.shared(lang),
        Some(code) => UpdateWord::ReasonAnswer.text(lang).replace("{}", code).into(),
        None => detail.to_owned().into(),
    }
}

fn state(news: Option<&News>, dismissed_undone: Option<&str>, lang: Lang) -> (SharedString, SharedString, Tone, Option<String>) {
    let filled = |word: Word, version: &str| word.text(lang).replace("{}", version).into();
    let Some(news) = news else {
        return (Word::AboutFixed.shared(lang), UpdateWord::FixedSub.shared(lang), Tone::Dim, None);
    };
    let active_undone = news.undone.as_ref().filter(|undone| dismissed_undone != Some(undone.version.as_str()));
    match &news.stage {
        Stage::Idle => match &news.last {
            Last::NotChecked(detail) => (UpdateWord::NotChecked.shared(lang), reason(detail, lang), Tone::Warn, None),
            Last::NotDownloaded(detail) => (UpdateWord::NotDownloaded.shared(lang), reason(detail, lang), Tone::Warn, None),
            Last::NotStarted(detail) => (UpdateWord::NotStarted.shared(lang), reason(detail, lang), Tone::Warn, None),
            _ if let Some(undone) = active_undone => {
                let headline = UpdateWord::DialogFailed.text(lang).replace("{}", &undone.version).into();
                (headline, UpdateWord::DialogRollback.shared(lang), Tone::Warn, Some(undone.version.clone()))
            }
            Last::Current => (
                Word::AboutLatest.shared(lang),
                format!("v{}", env!("CARGO_PKG_VERSION")).into(),
                Tone::Good,
                None,
            ),
            _ => (Word::AboutIdle.shared(lang), SharedString::default(), Tone::Dim, None),
        },
        Stage::Checking => (Word::AboutChecking.shared(lang), SharedString::default(), Tone::Dim, None),
        Stage::Downloading(version) => (
            filled(Word::AboutDownloading, version),
            format!("v{} → v{version}", env!("CARGO_PKG_VERSION")).into(),
            Tone::Info,
            None,
        ),
        Stage::Ready(version) => {
            let skipped = news.skipped.as_deref() == Some(version.as_str());
            let sub = if skipped {
                UpdateWord::SkippedHint.text(lang).replace("{}", version).into()
            } else {
                Word::AboutReady.text(lang).replace("{}", version).into()
            };
            (UpdateWord::DialogReady.shared(lang), sub, Tone::Accent, None)
        }
        Stage::Portable(version) => (
            UpdateWord::DialogPortable.text(lang).replace("{}", version).into(),
            filled(Word::AboutPortable, version),
            Tone::Accent,
            None,
        ),
        Stage::Installing(version) => (
            filled(Word::AboutInstalling, version),
            format!("v{} → v{version}", env!("CARGO_PKG_VERSION")).into(),
            Tone::Info,
            None,
        ),
    }
}

impl FreshSettings {
    pub(super) fn about_update_hub(&self, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let lang = theme.lang;
        let news = self.known.facts.updates.as_ref();
        let (headline, sub, tone, undone_version) = state(news, self.helping.dismissed_undone(), lang);
        let (label, is_busy, stands_out): (Option<SharedString>, bool, bool) = match news.map(|news| &news.stage) {
            None => (None, false, false),
            Some(Stage::Idle) => (Some(Word::AboutCheck.shared(lang)), false, false),
            Some(Stage::Checking) => (Some(Word::AboutChecking.shared(lang)), true, false),
            Some(Stage::Downloading(version)) => (Some(Word::AboutDownloading.text(lang).replace("{}", version).into()), true, false),
            Some(Stage::Installing(version)) => (Some(Word::AboutInstalling.text(lang).replace("{}", version).into()), true, false),
            Some(Stage::Ready(_)) => (Some(Word::AboutUpdate.shared(lang)), false, true),
            Some(Stage::Portable(_)) => (Some(Word::AboutDownload.shared(lang)), false, true),
        };
        let dismiss = undone_version.map(|version| {
            let this = cx.weak_entity();
            Button::new("dismiss-undone", UpdateWord::Done.shared(lang))
                .size(Size::S)
                .style(ButtonStyle::Ghost)
                .on_press(move |_, cx| {
                    let _ = this.update(cx, |this, cx| {
                        this.helping.dismiss_undone(version.clone());
                        cx.notify();
                    });
                })
        });
        let action = if let Some(label) = label {
            let this = cx.weak_entity();
            Some(
                Button::new("check", label)
                    .size(Size::M)
                    .busy(is_busy)
                    .style(if stands_out { ButtonStyle::Primary } else { ButtonStyle::Plain })
                    .on_press(move |window, cx| {
                        let _ = this.update(cx, |this, cx| this.pick_update(window, cx));
                    }),
            )
        } else {
            let open_source = Arc::clone(&self.source);
            Some(
                Button::new("open-notes-fixed", UpdateWord::ViewReleases.shared(lang))
                    .size(Size::S)
                    .on_press(move |_, _| open_source.open_update_dialog()),
            )
        };
        let status_dot = div()
            .mt(unit(2.0))
            .size(unit(16.0))
            .rounded_full()
            .flex_none()
            .bg(theme.wash(tone))
            .flex()
            .items_center()
            .justify_center()
            .child(div().size(unit(8.0)).rounded_full().bg(theme.tone(tone)));
        let top = div()
            .w_full()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(theme.space(Size::M))
            .child(
                div()
                    .flex_1()
                    .min_w(unit(200.0))
                    .flex()
                    .items_start()
                    .gap(unit(10.0))
                    .child(status_dot)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(unit(3.0))
                            .child(Text::plain("state-head", headline).size(Size::M).bold(true))
                            .children((!sub.is_empty()).then(|| Text::plain("state-sub", sub).size(Size::Xs).paint(Tone::Dim).lines(2))),
                    ),
            )
            .child(div().flex_none().flex().items_center().gap(theme.space(Size::S)).children(dismiss).children(action));
        let progress = news.and_then(|news| match &news.stage {
            Stage::Downloading(_) | Stage::Installing(_) => Some(news.progress.unwrap_or(50)),
            _ => None,
        }).map(|percent| {
            let share = (f32::from(percent.min(100)) / 100.0).clamp(0.05, 1.0);
            div()
                .w_full()
                .h(unit(6.0))
                .rounded_full()
                .bg(theme.colors.track)
                .overflow_hidden()
                .child(div().h_full().w(relative(share)).rounded_full().bg(theme.colors.accent))
        });
        let strip = news.and_then(|news| match &news.stage {
            Stage::Ready(version) | Stage::Portable(version) => {
                let summary = news.changelog.summary_line(lang);
                let skipped = news.skipped.as_deref() == Some(version.as_str());
                let skip_source = Arc::clone(&self.source);
                let skip_ver = (!skipped).then(|| version.clone());
                let this = cx.weak_entity();
                let skip_btn = Button::new("about-skip", if skipped { UpdateWord::Unskip.shared(lang) } else { UpdateWord::Skip.shared(lang) })
                    .size(Size::Xs)
                    .style(ButtonStyle::Ghost)
                    .on_press(move |_, cx| {
                        let _ = skip_source.skip_update(skip_ver.clone());
                        let _ = this.update(cx, |page, cx| page.reload(cx));
                    });
                let open_source = Arc::clone(&self.source);
                let notes_btn = Button::new("about-notes", UpdateWord::ViewNotes.shared(lang))
                    .size(Size::Xs)
                    .on_press(move |_, _| open_source.open_update_dialog());
                Some(
                    div()
                        .w_full()
                        .px(unit(14.0))
                        .py(unit(10.0))
                        .rounded(theme.radius(Radius::Medium))
                        .bg(theme.wash(Tone::Accent))
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .gap(theme.space(Size::S))
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap(theme.space(Size::S))
                                .child(Badge::text(format!("v{version}")).paint(Tone::Accent))
                                .children((!summary.is_empty()).then(|| Text::plain("summary", summary).size(Size::Xs))),
                        )
                        .child(div().flex().items_center().gap(unit(6.0)).child(skip_btn).child(notes_btn)),
                )
            }
            _ => None,
        });
        div()
            .id("about-hub")
            .w_full()
            .px(unit(20.0))
            .py(unit(16.0))
            .rounded(theme.radius(Radius::Large))
            .bg(theme.colors.card)
            .flex()
            .flex_col()
            .gap(unit(12.0))
            .child(top)
            .children(progress)
            .children(strip)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_check_is_told_in_the_readers_language() {
        assert_eq!(reason("the server answered 404", Lang::Zh), UpdateWord::ReasonMissing.shared(Lang::Zh));
        assert_eq!(reason("the server answered 503", Lang::Zh).as_ref(), "更新服务器没有正常回应（503），请稍后再试。");
        assert_eq!(reason("the network is not up", Lang::En), UpdateWord::ReasonOffline.shared(Lang::En));
        assert_eq!(reason("disk full", Lang::Zh).as_ref(), "disk full");
    }
}
