use std::{collections::HashSet, sync::Arc};

use app_kit::{
    Lang, Radius, Size, Theme, Tone,
    badge::Badge,
    button::{Button, ButtonStyle},
    icon::{Icon, IconSource},
    stage,
    text::Text,
    unit,
};
use gpui::{
    AnyElement, App, AppContext, Bounds, Context, InteractiveElement, IntoElement, KeyDownEvent,
    ParentElement, Render, Role, ScrollHandle, SharedString, StatefulInteractiveElement, Styled,
    Task, Window, WindowBackgroundAppearance, WindowBounds, WindowHandle, WindowOptions, div,
    prelude::FluentBuilder, px, relative, size,
};

use super::{about::JELLY, update_words::UpdateWord};
use crate::{
    Last, News, Source, Stage, UpdateCategory, UpdateCategoryKind, UpdateChangeItem, Word,
};

const RELEASES_URL: &str = "https://github.com/TixXin/fuyu/releases";

pub struct UpdateDialog {
    source: Arc<dyn Source>,
    news: Option<News>,
    filter: Option<UpdateCategoryKind>,
    expand_all: bool,
    collapsed: HashSet<(usize, usize, usize)>,
    show_known: bool,
    scroll: ScrollHandle,
}

impl UpdateDialog {
    pub fn new(source: Arc<dyn Source>) -> Self {
        let news = source.facts().updates;
        Self {
            source,
            news,
            filter: None,
            expand_all: true,
            collapsed: HashSet::new(),
            show_known: false,
            scroll: ScrollHandle::new(),
        }
    }

    pub fn reload(&mut self, cx: &mut Context<Self>) {
        self.news = self.source.facts().updates;
        cx.notify();
    }

    fn toggle_item(&mut self, key: (usize, usize, usize), cx: &mut Context<Self>) {
        if !self.expand_all {
            self.expand_all = true;
            if let Some(news) = &self.news {
                for (ci, cat) in news.changelog.categories.iter().enumerate() {
                    for (gi, group) in cat.groups.iter().enumerate() {
                        for ii in 0..group.items.len() {
                            if (ci, gi, ii) != key {
                                self.collapsed.insert((ci, gi, ii));
                            }
                        }
                    }
                }
            }
        } else if !self.collapsed.remove(&key) {
            self.collapsed.insert(key);
        }
        cx.notify();
    }

    fn header(&self, theme: &Theme) -> AnyElement {
        let lang = theme.lang;
        let current = env!("CARGO_PKG_VERSION");
        let news = self.news.as_ref();
        let (title, target, tone, is_warn) = match news.map(|news| &news.stage) {
            Some(Stage::Ready(version)) => (UpdateWord::DialogReady.shared(lang), Some(version.as_str()), Tone::Accent, false),
            Some(Stage::Downloading(version)) => (
                UpdateWord::DialogDownloading.text(lang).replace("{}", version).into(),
                Some(version.as_str()),
                Tone::Info,
                false,
            ),
            Some(Stage::Installing(version)) => (
                Word::AboutInstalling.text(lang).replace("{}", version).into(),
                Some(version.as_str()),
                Tone::Info,
                false,
            ),
            Some(Stage::Portable(version)) => (
                UpdateWord::DialogPortable.text(lang).replace("{}", version).into(),
                Some(version.as_str()),
                Tone::Accent,
                false,
            ),
            _ if news.and_then(|news| news.undone.as_ref()).is_some() => {
                let version = news.and_then(|news| news.undone.as_ref()).map_or("", |u| u.version.as_str());
                (
                    UpdateWord::DialogFailed.text(lang).replace("{}", version).into(),
                    Some(version),
                    Tone::Warn,
                    true,
                )
            }
            _ => (UpdateWord::DialogLatest.shared(lang), None, Tone::Good, false),
        };
        let transition: SharedString = match target {
            Some(next) if !next.is_empty() && next != current => format!("v{current} → v{next}").into(),
            _ => format!("v{current}").into(),
        };
        let channel = if news.is_some_and(|news| news.beta) {
            (UpdateWord::ChannelBeta.shared(lang), Tone::Warn)
        } else {
            (UpdateWord::ChannelStable.shared(lang), Tone::Accent)
        };
        let published = news.and_then(|news| news.published_at.as_deref()).map(|date| {
            let short = date.split('T').next().unwrap_or(date);
            SharedString::from(format!("· {short}"))
        });
        let emblem = div()
            .flex_none()
            .size(unit(44.0))
            .rounded(theme.radius(Radius::Medium))
            .bg(theme.wash(tone))
            .flex()
            .items_center()
            .justify_center()
            .child(Icon::new(IconSource::Svg(JELLY.into())).size(Size::L).scale(1.5).paint(tone));
        let close = Button::icon_only("close-update", "x", Word::QuitCancel.text(lang))
            .style(ButtonStyle::Ghost)
            .size(Size::S)
            .on_press(|window, _| window.remove_window());
        let top = div()
            .w_full()
            .flex()
            .items_start()
            .gap(theme.space(Size::M))
            .child(emblem)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(unit(4.0))
                    .child(Text::plain("update-title", title).size(Size::L).bold(true).lines(2))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(theme.space(Size::S))
                            .child(Text::plain("update-ver", transition).size(Size::S).paint(Tone::Dim))
                            .child(Badge::text(channel.0).paint(channel.1))
                            .children(published.map(|date| Text::plain("update-date", date).size(Size::Xs).paint(Tone::Dim))),
                    ),
            )
            .child(close);
        let progress = news.and_then(|news| match &news.stage {
            Stage::Downloading(_) | Stage::Installing(_) => Some(news.progress.unwrap_or(50)),
            _ => None,
        }).map(|percent| {
            let share = (f32::from(percent.min(100)) / 100.0).clamp(0.05, 1.0);
            div()
                .w_full()
                .flex()
                .flex_col()
                .gap(unit(4.0))
                .child(
                    div()
                        .w_full()
                        .h(unit(6.0))
                        .rounded_full()
                        .bg(theme.colors.track)
                        .overflow_hidden()
                        .child(div().h_full().w(relative(share)).rounded_full().bg(theme.colors.accent)),
                )
                .child(Text::plain("progress-pct", format!("{percent}%")).size(Size::Xs).paint(Tone::Dim))
        });
        let callout = if is_warn {
            Some(callout_box("triangle-alert", UpdateWord::DialogRollback.shared(lang), Tone::Warn, theme))
        } else if matches!(news.map(|news| &news.stage), Some(Stage::Portable(_))) {
            Some(callout_box("info", UpdateWord::DialogPortableHint.shared(lang), Tone::Accent, theme))
        } else {
            None
        };
        div()
            .w_full()
            .flex_none()
            .p(theme.space(Size::L))
            .border_b_1()
            .border_color(theme.colors.line)
            .flex()
            .flex_col()
            .gap(theme.space(Size::M))
            .child(top)
            .children(progress)
            .children(callout)
            .into_any_element()
    }

    fn toolbar(&self, theme: &Theme, cx: &Context<Self>) -> Option<AnyElement> {
        let news = self.news.as_ref()?;
        if news.changelog.categories.is_empty() {
            return None;
        }
        let lang = theme.lang;
        let (added, improved, fixed) = news.changelog.counts();
        let total = added + improved + fixed;
        let entries: [(Option<UpdateCategoryKind>, UpdateWord, usize, Tone); 4] = [
            (None, UpdateWord::CatAll, total, Tone::Plain),
            (Some(UpdateCategoryKind::Added), UpdateWord::CatAdded, added, Tone::Accent),
            (Some(UpdateCategoryKind::Improved), UpdateWord::CatImproved, improved, Tone::Good),
            (Some(UpdateCategoryKind::Fixed), UpdateWord::CatFixed, fixed, Tone::Warn),
        ];
        let filters = entries.into_iter().filter(|(kind, _, count, _)| kind.is_none() || *count > 0).map(|(kind, word, count, tone)| {
            let active = self.filter == kind;
            let this = cx.weak_entity();
            let id = match kind {
                None => "filter-all",
                Some(UpdateCategoryKind::Added) => "filter-added",
                Some(UpdateCategoryKind::Improved) => "filter-improved",
                Some(UpdateCategoryKind::Fixed) => "filter-fixed",
            };
            let label = format!("{} {count}", word.text(lang));
            Button::new(id, label)
                .size(Size::Xs)
                .style(if active { ButtonStyle::Plain } else { ButtonStyle::Ghost })
                .tone(if active { tone } else { Tone::Dim })
                .on_press(move |_, cx| {
                    let _ = this.update(cx, |dialog, cx| {
                        dialog.filter = kind;
                        cx.notify();
                    });
                })
        });
        let this = cx.weak_entity();
        let expand_word = if self.expand_all { UpdateWord::TitlesOnly } else { UpdateWord::ExpandAll };
        let toggle_all = Button::new("toggle-details", expand_word.shared(lang))
            .size(Size::Xs)
            .style(ButtonStyle::Ghost)
            .on_press(move |_, cx| {
                let _ = this.update(cx, |dialog, cx| {
                    dialog.expand_all = !dialog.expand_all;
                    dialog.collapsed.clear();
                    cx.notify();
                });
            });
        Some(
            div()
                .w_full()
                .flex_none()
                .px(theme.space(Size::L))
                .py(theme.space(Size::S))
                .border_b_1()
                .border_color(theme.colors.line)
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(theme.space(Size::S))
                .child(div().flex().flex_wrap().items_center().gap(unit(4.0)).children(filters))
                .child(toggle_all)
                .into_any_element(),
        )
    }

    fn body(&self, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let lang = theme.lang;
        let changelog = self.news.as_ref().map(|news| &news.changelog);
        let mut content = div().w_full().p(theme.space(Size::L)).flex().flex_col().gap(theme.space(Size::M));
        if let Some(changelog) = changelog {
            if !changelog.summary.is_empty() {
                content = content.child(Text::plain("summary", changelog.summary.clone()).size(Size::S).paint(Tone::Dim));
            }
            if !changelog.notice.is_empty() {
                content = content.child(callout_box("shield-check", changelog.notice.clone().into(), Tone::Accent, theme));
            }
            if changelog.categories.is_empty() {
                content = content.child(Text::plain("no-notes", UpdateWord::DialogNoNotes.shared(lang)).size(Size::S).paint(Tone::Dim));
            } else {
                for (ci, category) in changelog.categories.iter().enumerate() {
                    if self.filter.is_some_and(|wanted| wanted != category.kind) {
                        continue;
                    }
                    content = content.child(self.category_block(ci, category, theme, cx));
                }
            }
            if !changelog.known_issues.is_empty() {
                let count = changelog.known_issues.len();
                let this = cx.weak_entity();
                let head = Button::new(
                    "known-toggle",
                    format!("{} ({count})", UpdateWord::KnownIssues.text(lang)),
                )
                .icon(if self.show_known { "chevron-down" } else { "chevron-right" })
                .size(Size::Xs)
                .style(ButtonStyle::Ghost)
                .on_press(move |_, cx| {
                    let _ = this.update(cx, |dialog, cx| {
                        dialog.show_known = !dialog.show_known;
                        cx.notify();
                    });
                });
                let mut known = div()
                    .w_full()
                    .p(theme.space(Size::S))
                    .rounded(theme.radius(Radius::Medium))
                    .bg(theme.colors.sunken)
                    .border_1()
                    .border_color(theme.colors.line)
                    .flex()
                    .flex_col()
                    .gap(theme.space(Size::Xs))
                    .child(head);
                if self.show_known {
                    for (index, issue) in changelog.known_issues.iter().enumerate() {
                        known = known.child(
                            div().pl(theme.space(Size::L)).child(
                                Text::plain(("known", index), format!("· {issue}")).size(Size::Xs).paint(Tone::Dim),
                            ),
                        );
                    }
                }
                content = content.child(known);
            }
        } else {
            content = content.child(Text::plain("no-notes", UpdateWord::DialogNoNotes.shared(lang)).size(Size::S).paint(Tone::Dim));
        }
        div()
            .id("update-dialog-body")
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .child(content)
            .into_any_element()
    }

    fn category_block(&self, ci: usize, category: &UpdateCategory, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let (word, tone) = match category.kind {
            UpdateCategoryKind::Added => (UpdateWord::CatAdded, Tone::Accent),
            UpdateCategoryKind::Improved => (UpdateWord::CatImproved, Tone::Good),
            UpdateCategoryKind::Fixed => (UpdateWord::CatFixed, Tone::Warn),
        };
        let count: usize = category.groups.iter().map(|group| group.items.len()).sum();
        let header = div()
            .w_full()
            .flex()
            .items_center()
            .gap(theme.space(Size::S))
            .child(div().size(unit(7.0)).rounded_full().bg(theme.tone(tone)))
            .child(Text::plain(("cat", ci), word.shared(theme.lang)).size(Size::S).bold(true).paint(tone))
            .child(Text::plain(("cat-cnt", ci), count.to_string()).size(Size::Xs).paint(Tone::Dim))
            .child(div().flex_1().h(px(1.0)).bg(theme.colors.line));
        let mut block = div().w_full().flex().flex_col().gap(theme.space(Size::S)).child(header);
        for (gi, group) in category.groups.iter().enumerate() {
            if !group.name.is_empty() {
                block = block.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(unit(6.0))
                        .child(div().w(unit(3.0)).h(unit(11.0)).rounded_full().bg(theme.colors.line_strong))
                        .child(Text::plain(("sub", ci * 100 + gi), group.name.clone()).size(Size::Xs).bold(true).paint(Tone::Dim)),
                );
            }
            for (ii, item) in group.items.iter().enumerate() {
                block = block.child(self.item_card((ci, gi, ii), item, theme, cx));
            }
        }
        block.into_any_element()
    }

    fn item_card(&self, key: (usize, usize, usize), item: &UpdateChangeItem, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let collapsed = !self.expand_all || self.collapsed.contains(&key);
        let has_detail = !item.detail.is_empty() || !item.path.is_empty();
        let this = cx.weak_entity();
        let id = SharedString::from(format!("change-{}-{}-{}", key.0, key.1, key.2));
        let plats = item.platforms.iter().map(|platform| {
            let label = match platform.as_str() {
                "mac" => "macOS",
                "win" => "Windows",
                other => other,
            };
            Badge::text(label).paint(Tone::Dim)
        });
        let head = div()
            .id(id)
            .w_full()
            .flex()
            .items_start()
            .justify_between()
            .gap(theme.space(Size::S))
            .when(has_detail, |row| {
                row.cursor_pointer().on_click(move |_, _, cx| {
                    let _ = this.update(cx, |dialog, cx| dialog.toggle_item(key, cx));
                })
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(unit(6.0))
                    .children(plats)
                    .child(Text::plain(("ct", key.0 * 1000 + key.1 * 100 + key.2), item.title.clone()).size(Size::S).bold(true)),
            )
            .when(has_detail, |row| {
                row.child(Icon::new(if collapsed { "chevron-right" } else { "chevron-down" }).size(Size::Xs).paint(Tone::Dim))
            });
        div()
            .w_full()
            .px(theme.space(Size::M))
            .py(theme.space(Size::S))
            .rounded(theme.radius(Radius::Medium))
            .bg(theme.colors.card)
            .border_1()
            .border_color(theme.colors.line)
            .flex()
            .flex_col()
            .gap(unit(5.0))
            .child(head)
            .when(!collapsed && !item.detail.is_empty(), |card| {
                card.child(Text::plain(("cd", key.0 * 1000 + key.1 * 100 + key.2), item.detail.clone()).size(Size::Xs).paint(Tone::Dim))
            })
            .when(!collapsed && !item.path.is_empty(), |card| {
                card.child(div().flex().child(Badge::text(item.path.clone()).paint(Tone::Accent)))
            })
            .into_any_element()
    }

    fn footer(&self, theme: &Theme, cx: &Context<Self>) -> AnyElement {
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

fn callout_box(icon: &'static str, text: SharedString, tone: Tone, theme: &Theme) -> AnyElement {
    div()
        .w_full()
        .px(theme.space(Size::M))
        .py(theme.space(Size::S))
        .rounded(theme.radius(Radius::Medium))
        .bg(theme.wash(tone))
        .border_1()
        .border_color(theme.colors.line)
        .flex()
        .items_start()
        .gap(theme.space(Size::S))
        .child(Icon::new(icon).size(Size::S).paint(tone))
        .child(div().flex_1().min_w_0().child(Text::plain("callout", text).size(Size::Xs)))
        .into_any_element()
}

impl Render for UpdateDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::of(cx);
        let lang = theme.lang;
        let panel = div()
            .id("update-dialog")
            .role(Role::Dialog)
            .aria_label(UpdateWord::DialogLatest.shared(lang))
            .size_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .bg(theme.colors.popup)
            .border_1()
            .border_color(theme.colors.line_strong)
            .rounded(theme.radius(Radius::Large))
            .child(self.header(&theme))
            .children(self.toolbar(&theme, cx))
            .child(self.body(&theme, cx))
            .child(self.footer(&theme, cx));
        div()
            .size_full()
            .on_key_down(|event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    cx.stop_propagation();
                    window.remove_window();
                }
            })
            .child(stage(theme, panel))
    }
}

pub fn open_update_dialog(source: Arc<dyn Source>, cx: &mut App) -> Task<gpui::Result<WindowHandle<UpdateDialog>>> {
    let scale = Theme::of(cx).font_scale.max(1.0);
    let bounds = Bounds::centered(None, size(px(580.0 * scale), px(640.0 * scale)), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: None,
        is_resizable: true,
        is_minimizable: true,
        window_background: WindowBackgroundAppearance::Transparent,
        ..WindowOptions::default()
    };
    cx.open_window(options, move |_, cx| cx.new(|_| UpdateDialog::new(source)))
}
