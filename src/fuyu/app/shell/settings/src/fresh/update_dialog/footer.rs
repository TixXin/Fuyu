use std::sync::Arc;

use app_kit::{Size, Theme, Tone, button::{Button, ButtonStyle}, text::Text};
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, div};

use super::{RELEASES_URL, UpdateDialog};
use crate::{Last, Stage, Word, fresh::update_words::UpdateWord};

impl UpdateDialog {
    pub(super) fn footer(&self, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let lang = theme.lang;
        let news = self.news.as_ref();
        let source = Arc::clone(&self.source);
        let mut left = div().flex().flex_wrap().items_center().gap(theme.space(Size::Xs));
        let mut right = div().flex().flex_wrap().items_center().gap(theme.space(Size::S));
        match news.map(|news| &news.stage) {
            Some(Stage::Ready(version)) => {
                let version = version.clone();
                let skipped = news.and_then(|news| news.skipped.as_deref()) == Some(version.as_str());
                let snooze_source = Arc::clone(&source);
                let snooze_ver = version.clone();
                left = left.child(
                    Button::new("snooze-update", UpdateWord::Snooze.shared(lang))
                        .size(Size::S)
                        .style(ButtonStyle::Ghost)
                        .on_press(move |window, _| {
                            snooze_source.snooze_update(snooze_ver.clone());
                            window.remove_window();
                        }),
                );
                let skip_source = Arc::clone(&source);
                let skip_ver = (!skipped).then(|| version.clone());
                let this = cx.weak_entity();
                left = left.child(
                    Button::new("skip-update", if skipped { UpdateWord::Unskip.shared(lang) } else { UpdateWord::Skip.shared(lang) })
                        .size(Size::S)
                        .style(ButtonStyle::Ghost)
                        .on_press(move |window, cx| {
                            let _ = skip_source.skip_update(skip_ver.clone());
                            if skip_ver.is_some() {
                                window.remove_window();
                            } else {
                                let _ = this.update(cx, UpdateDialog::reload);
                            }
                        }),
                );
                let install_ver = version.clone();
                right = right
                    .child(Text::plain("backup-note", UpdateWord::BackupNote.shared(lang)).size(Size::Xs).paint(Tone::Dim))
                    .child(
                        Button::new("install-update", Word::AboutUpdate.shared(lang))
                            .icon("arrow-up")
                            .style(ButtonStyle::Primary)
                            .on_press(move |window, _| {
                                source.pick_update(Some(install_ver.clone()));
                                window.remove_window();
                            }),
                    );
            }
            Some(Stage::Portable(version)) => {
                let version = version.clone();
                let skipped = news.and_then(|news| news.skipped.as_deref()) == Some(version.as_str());
                let skip_source = Arc::clone(&source);
                let skip_ver = (!skipped).then(|| version.clone());
                let this = cx.weak_entity();
                left = left.child(
                    Button::new("skip-portable", if skipped { UpdateWord::Unskip.shared(lang) } else { UpdateWord::Skip.shared(lang) })
                        .size(Size::S)
                        .style(ButtonStyle::Ghost)
                        .on_press(move |window, cx| {
                            let _ = skip_source.skip_update(skip_ver.clone());
                            if skip_ver.is_some() {
                                window.remove_window();
                            } else {
                                let _ = this.update(cx, UpdateDialog::reload);
                            }
                        }),
                );
                let dl_ver = version.clone();
                right = right.child(
                    Button::new("download-portable", Word::AboutDownload.shared(lang))
                        .icon("arrow-up-right")
                        .style(ButtonStyle::Primary)
                        .on_press(move |window, _| {
                            source.pick_update(Some(dl_ver.clone()));
                            window.remove_window();
                        }),
                );
            }
            Some(Stage::Downloading(_) | Stage::Installing(_)) => {
                left = left.child(Text::plain("backup-note", UpdateWord::BackupNote.shared(lang)).size(Size::Xs).paint(Tone::Dim));
                right = right.child(
                    Button::new("close-bg", UpdateWord::Done.shared(lang))
                        .on_press(|window, _| window.remove_window()),
                );
            }
            _ => {
                left = left.child(
                    Button::new("all-releases", UpdateWord::AllReleases.shared(lang))
                        .icon("arrow-up-right")
                        .size(Size::S)
                        .style(ButtonStyle::Ghost)
                        .on_press(|_, cx| cx.open_url(RELEASES_URL)),
                );
                let has_error = news.is_some_and(|news| {
                    news.undone.is_some() || !matches!(news.last, Last::Never | Last::Current)
                });
                if has_error {
                    let this = cx.weak_entity();
                    right = right.child(
                        Button::new("recheck", UpdateWord::Recheck.shared(lang))
                            .icon("rotate-ccw")
                            .style(ButtonStyle::Primary)
                            .on_press(move |_, cx| {
                                source.pick_update(None);
                                let _ = this.update(cx, UpdateDialog::reload);
                            }),
                    );
                } else {
                    right = right.child(
                        Button::new("done-update", UpdateWord::Done.shared(lang))
                            .style(ButtonStyle::Primary)
                            .on_press(|window, _| window.remove_window()),
                    );
                }
            }
        }
        div()
            .w_full()
            .flex_none()
            .px(theme.space(Size::L))
            .py(theme.space(Size::M))
            .border_t_1()
            .border_color(theme.colors.line)
            .bg(theme.colors.surface)
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(theme.space(Size::S))
            .child(left)
            .child(right)
            .into_any_element()
    }
}
