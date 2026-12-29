use std::{sync::Arc, time::Duration};

use app_kit::{
    APP_ICON_ASSET, Lang, Radius, Size, Theme, Tone,
    badge::Badge,
    button::{Button, ButtonStyle},
    icon::Icon,
    popover::Popover,
    text::Text,
    unit,
};
use gpui::{
    AnyElement, App, Context, InteractiveElement, IntoElement, ObjectFit, ParentElement,
    Role, SharedString, StatefulInteractiveElement, Styled, StyledImage, WeakEntity, Window, div,
    img, relative,
};

use super::{FreshSettings, backup, update_words::UpdateWord};
use crate::{Last, News, REMINDER_MODE, ReminderMode, Stage, Target, Word, pages::TROUBLE, updates};

const RELEASES_URL: &str = "https://github.com/TixXin/fuyu/releases";
const COMMUNITY_URL: &str = "https://fuyu.ing/community/";
const CONTRIBUTORS_URL: &str = "https://github.com/TixXin/fuyu/graphs/contributors";
const LICENSE_URL: &str = "https://github.com/TixXin/fuyu/blob/main/LICENSE";
const THIRD_PARTY_URL: &str = "https://github.com/TixXin/fuyu/blob/main/docs/THIRD_PARTY_NOTICES.md";
const PRIVACY_URL: &str = "https://github.com/TixXin/fuyu/blob/main/docs/privacy.md";

const LINK_ROWS: [[(&str, &str, UpdateWord, UpdateWord, &str); 2]; 2] = [
    [
        ("history", "history", UpdateWord::LinkHistory, UpdateWord::LinkHistorySub, RELEASES_URL),
        ("site", "globe", UpdateWord::LinkSite, UpdateWord::LinkSiteSub, "https://fuyu.ing"),
    ],
    [
        ("report", "bug", UpdateWord::LinkReport, UpdateWord::LinkReportSub, "https://github.com/TixXin/fuyu/issues/new"),
        ("source", "code-xml", UpdateWord::LinkSource, UpdateWord::LinkSourceSub, "https://github.com/TixXin/fuyu"),
    ],
];

const PEERS: [&str; 4] = ["TX", "SL", "FX", "AK"];

fn state(news: Option<&News>, dismissed_undone: Option<&str>, lang: Lang) -> (SharedString, SharedString, Tone, Option<String>) {
    let filled = |word: Word, version: &str| word.text(lang).replace("{}", version).into();
    let Some(news) = news else {
        return (Word::AboutFixed.shared(lang), UpdateWord::FixedSub.shared(lang), Tone::Dim, None);
    };
    let active_undone = news.undone.as_ref().filter(|undone| dismissed_undone != Some(undone.version.as_str()));
    match &news.stage {
        Stage::Idle => match &news.last {
            Last::NotChecked(detail) | Last::NotDownloaded(detail) | Last::NotStarted(detail) => {
                (Word::AboutIdle.shared(lang), detail.clone().into(), Tone::Warn, None)
            }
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

fn platform_chip() -> &'static str {
    if cfg!(target_os = "macos") {
        if cfg!(target_arch = "aarch64") { "macOS · Apple Silicon" } else { "macOS · Intel" }
    } else if cfg!(windows) {
        if cfg!(target_arch = "aarch64") { "Windows · arm64" } else { "Windows · x64" }
    } else {
        std::env::consts::OS
    }
}

fn section_block(id: &'static str, word: UpdateWord, content: AnyElement, theme: &Theme) -> AnyElement {
    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(unit(8.0))
        .child(
            div()
                .px(unit(4.0))
                .child(Text::plain(id, word.shared(theme.lang)).size(Size::Xs).bold(true).paint(Tone::Dim)),
        )
        .child(content)
        .into_any_element()
}

fn seg_shell(theme: &Theme, children: impl IntoIterator<Item = AnyElement>) -> AnyElement {
    div()
        .flex_none()
        .p(unit(3.0))
        .rounded(theme.radius(Radius::Medium))
        .bg(theme.colors.sunken)
        .border_1()
        .border_color(theme.colors.line)
        .flex()
        .items_center()
        .gap(unit(2.0))
        .children(children)
        .into_any_element()
}

fn seg_btn(
    id: &'static str,
    label: SharedString,
    active: bool,
    disabled: bool,
    on_press: impl Fn(&mut Window, &mut App) + 'static,
) -> AnyElement {
    Button::new(id, label)
        .size(Size::Xs)
        .style(if active { ButtonStyle::Plain } else { ButtonStyle::Ghost })
        .tone(if active { Tone::Plain } else { Tone::Dim })
        .disabled(disabled)
        .on_press(on_press)
        .into_any_element()
}

pub(super) fn quit_button(this: WeakEntity<FreshSettings>, cx: &App) -> impl IntoElement + use<> {
    let lang = Theme::of(cx).lang;
    Button::icon_only("quit-fuyu", "power", Word::QuitFuyu.shared(lang))
        .style(ButtonStyle::Ghost)
        .size(Size::S)
        .on_press(move |_, cx| {
            let _ = this.update(cx, FreshSettings::ask_quit);
        })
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

    fn reminder_mode(&self) -> ReminderMode {
        let saved = self.kept.get::<String>(REMINDER_MODE).ok().flatten();
        ReminderMode::parse(saved.as_deref())
    }

    fn set_reminder_mode(&mut self, mode: ReminderMode, cx: &mut Context<Self>) {
        if let Err(error) = self.kept.set(REMINDER_MODE, &mode.as_str()) {
            log::warn!("update reminder mode was not saved: {error}");
        }
        cx.notify();
    }

    fn copy_env_info(&mut self, text: String, cx: &mut Context<Self>) {
        let _ = self.source.copy_unrecorded(&text);
        let reset = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(1800)).await;
            let _ = this.update(cx, |this, cx| {
                this.helping.clear_env_copied();
                cx.notify();
            });
        });
        self.helping.mark_env_copied(reset);
        cx.notify();
    }

    pub(super) fn about_head(&self, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let lang = theme.lang;
        let news = self.known.facts.updates.as_ref();
        let version = env!("CARGO_PKG_VERSION");
        let (channel_label, channel_tone) = match news {
            None if cfg!(debug_assertions) => (UpdateWord::ChannelDev.shared(lang), Tone::Warn),
            Some(news) if news.beta => (UpdateWord::ChannelBeta.shared(lang), Tone::Warn),
            _ => (UpdateWord::ChannelStable.shared(lang), Tone::Accent),
        };
        let env_text = format!(
            "Fuyu v{version} · {} · {} · {} plugins",
            platform_chip(),
            if news.is_none() && cfg!(debug_assertions) {
                "Dev"
            } else if news.is_some_and(|news| news.beta) {
                "Beta"
            } else {
                "Stable"
            },
            self.known.facts.cards.len(),
        );
        let copied = self.helping.env_copied();
        let this = cx.weak_entity();
        let copy_btn = Button::new(
            "copy-env",
            if copied { UpdateWord::CopiedEnv.shared(lang) } else { UpdateWord::CopyEnv.shared(lang) },
        )
        .icon(if copied { "check" } else { "copy" })
        .tone(if copied { Tone::Good } else { Tone::Plain })
        .size(Size::S)
        .on_press(move |_, cx| {
            let env = env_text.clone();
            let _ = this.update(cx, |this, cx| this.copy_env_info(env, cx));
        });
        let logo = img(APP_ICON_ASSET)
            .size(unit(66.0))
            .object_fit(ObjectFit::Contain)
            .flex_none();
        let hero_card = div()
            .id("about-hero")
            .w_full()
            .px(unit(22.0))
            .py(unit(20.0))
            .rounded(theme.radius(Radius::Large))
            .bg(theme.colors.card)
            .flex()
            .flex_wrap()
            .items_center()
            .gap(unit(18.0))
            .child(logo)
            .child(
                div()
                    .flex_1()
                    .min_w(unit(210.0))
                    .flex()
                    .flex_col()
                    .gap(unit(6.0))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(theme.space(Size::S))
                            .child(Text::plain("name", UpdateWord::BrandTitle.shared(lang)).size(Size::Xl).bold(true))
                            .child(Badge::text(format!("v{version}")).paint(Tone::Dim))
                            .child(Badge::text(channel_label).paint(channel_tone))
                            .child(Badge::text(platform_chip()).paint(Tone::Dim)),
                    )
                    .child(Text::plain("slogan", UpdateWord::Slogan.shared(lang)).size(Size::S).paint(Tone::Dim)),
            )
            .child(copy_btn);
        let top_stack = div()
            .w_full()
            .flex()
            .flex_col()
            .gap(unit(10.0))
            .child(hero_card)
            .child(self.about_update_hub(theme, cx));
        let prefs = section_block("sec-prefs", UpdateWord::SecPreferences, self.about_preferences(theme, cx), theme);
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(unit(18.0))
            .child(top_stack)
            .child(prefs)
            .into_any_element()
    }

    fn about_update_hub(&self, theme: &Theme, cx: &Context<Self>) -> AnyElement {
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

    fn about_preferences(&self, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let lang = theme.lang;
        let news = self.known.facts.updates.as_ref();
        let can_channel = news.is_some();
        let is_beta = news.is_some_and(|news| news.beta);
        let channel_ctrl = {
            let s1 = Arc::clone(&self.source);
            let s2 = Arc::clone(&self.source);
            let v1 = cx.weak_entity();
            let v2 = cx.weak_entity();
            seg_shell(theme, [
                seg_btn("chan-stable", UpdateWord::ChannelStable.shared(lang), !is_beta, !can_channel, move |_, cx| {
                    let _ = s1.take_beta_updates(false);
                    let _ = v1.update(cx, |this, cx| this.reload(cx));
                }),
                seg_btn("chan-beta", UpdateWord::ChannelBeta.shared(lang), is_beta, !can_channel, move |_, cx| {
                    let _ = s2.take_beta_updates(true);
                    let _ = v2.update(cx, |this, cx| this.reload(cx));
                }),
            ])
        };
        let mode = self.reminder_mode();
        let reminder_ctrl = {
            let entries = [
                ("rem-full", UpdateWord::ReminderFull, ReminderMode::Full),
                ("rem-quiet", UpdateWord::ReminderQuiet, ReminderMode::Quiet),
                ("rem-manual", UpdateWord::ReminderManual, ReminderMode::Manual),
            ];
            let buttons = entries.map(|(id, word, target)| {
                let view = cx.weak_entity();
                seg_btn(id, word.shared(lang), mode == target, false, move |_, cx| {
                    let _ = view.update(cx, |this, cx| this.set_reminder_mode(target, cx));
                })
            });
            seg_shell(theme, buttons)
        };
        let to_backup = cx.weak_entity();
        let backup_ctrl = Button::new("pref-backup", UpdateWord::OpenBackup.shared(lang))
            .size(Size::S)
            .on_press(move |window, cx| {
                let _ = to_backup.update(cx, |this, cx| this.visit(Target::Page(backup::PAGE), window, cx));
            })
            .into_any_element();
        let row = |id: &'static str, name: UpdateWord, help: UpdateWord, control: AnyElement, divided: bool| {
            let made = div()
                .id(id)
                .w_full()
                .py(unit(13.0))
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(theme.space(Size::M))
                .child(
                    div()
                        .flex_1()
                        .min_w(unit(220.0))
                        .flex()
                        .flex_col()
                        .gap(unit(2.0))
                        .child(Text::plain(SharedString::from(format!("{id}-n")), name.shared(lang)).size(Size::S).bold(true))
                        .child(Text::plain(SharedString::from(format!("{id}-h")), help.shared(lang)).size(Size::Xs).paint(Tone::Dim)),
                )
                .child(control);
            if divided { made.border_b_1().border_color(theme.colors.line) } else { made }
        };
        div()
            .id("about-prefs")
            .w_full()
            .px(unit(20.0))
            .py(unit(4.0))
            .rounded(theme.radius(Radius::Large))
            .bg(theme.colors.card)
            .flex()
            .flex_col()
            .child(row("pref-channel", UpdateWord::PrefChannel, UpdateWord::PrefChannelHelp, channel_ctrl, true))
            .child(row("pref-reminder", UpdateWord::PrefReminder, UpdateWord::PrefReminderHelp, reminder_ctrl, true))
            .child(row("pref-backup", UpdateWord::PrefBackup, UpdateWord::PrefBackupHelp, backup_ctrl, false))
            .into_any_element()
    }

    fn about_community(&self, theme: &Theme) -> AnyElement {
        let lang = theme.lang;
        let qr_btn = Button::new("comm-qr", UpdateWord::CommunityQr.shared(lang))
            .size(Size::Xs)
            .on_press(|_, cx| cx.open_url(COMMUNITY_URL));
        let icon_chip = |icon: &'static str| {
            div()
                .flex_none()
                .size(unit(28.0))
                .rounded(theme.radius(Radius::Small))
                .bg(theme.wash(Tone::Accent))
                .flex()
                .items_center()
                .justify_center()
                .child(Icon::new(icon).size(Size::Xs).paint(Tone::Accent))
        };
        let group_box = div()
            .flex_1()
            .min_w_0()
            .p(unit(16.0))
            .rounded(theme.radius(Radius::Large))
            .bg(theme.colors.card)
            .flex()
            .flex_col()
            .gap(unit(10.0))
            .child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(theme.space(Size::S))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(unit(9.0))
                            .child(icon_chip("qr-code"))
                            .child(Text::plain("comm-g-t", UpdateWord::CommunityGroup.shared(lang)).size(Size::S).bold(true)),
                    )
                    .child(qr_btn),
            )
            .child(Text::plain("comm-g-s", UpdateWord::CommunityGroupSub.shared(lang)).size(Size::Xs).paint(Tone::Dim));
        let all_btn = Button::new("comm-all", UpdateWord::CommunityAll.shared(lang))
            .size(Size::Xs)
            .on_press(|_, cx| cx.open_url(CONTRIBUTORS_URL));
        let avatars = PEERS.into_iter().enumerate().map(|(idx, initials)| {
            div()
                .flex_none()
                .size(unit(28.0))
                .rounded_full()
                .bg(theme.wash(Tone::Accent))
                .flex()
                .items_center()
                .justify_center()
                .child(Text::plain(("peer", idx), initials).size(Size::Xs).bold(true).paint(Tone::Accent))
        });
        let contrib_box = div()
            .flex_1()
            .min_w_0()
            .p(unit(16.0))
            .rounded(theme.radius(Radius::Large))
            .bg(theme.colors.card)
            .flex()
            .flex_col()
            .gap(unit(10.0))
            .child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(theme.space(Size::S))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(unit(9.0))
                            .child(icon_chip("users"))
                            .child(Text::plain("comm-c-t", UpdateWord::CommunityContrib.shared(lang)).size(Size::S).bold(true)),
                    )
                    .child(all_btn),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(unit(6.0))
                    .children(avatars)
                    .child(Text::plain("comm-c-s", UpdateWord::CommunityPeers.shared(lang)).size(Size::Xs).paint(Tone::Dim)),
            );
        div()
            .w_full()
            .flex()
            .gap(unit(10.0))
            .child(group_box)
            .child(contrib_box)
            .into_any_element()
    }

    pub(super) fn about_links(&self, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let lang = theme.lang;
        let has_dialog = self.known.facts.updates.as_ref().is_some_and(|news| {
            matches!(news.stage, Stage::Ready(_) | Stage::Portable(_) | Stage::Downloading(_))
                || news.undone.is_some()
        });
        let make_card = |(id, icon, word, help, link): (&'static str, &'static str, UpdateWord, UpdateWord, &'static str)| {
            let source = Arc::clone(&self.source);
            let open_dialog = id == "history" && has_dialog;
            let hover = theme.colors.hover;
            div()
                .id(SharedString::from(format!("about-link-{id}")))
                .role(Role::Button)
                .aria_label(word.shared(lang))
                .flex_1()
                .min_w_0()
                .px(unit(16.0))
                .py(unit(14.0))
                .rounded(theme.radius(Radius::Large))
                .bg(theme.colors.card)
                .cursor_pointer()
                .hover(move |style| style.bg(hover))
                .flex()
                .items_center()
                .gap(unit(12.0))
                .on_click(move |_, _, cx| {
                    if open_dialog {
                        source.open_update_dialog();
                    } else {
                        cx.open_url(link);
                    }
                })
                .child(
                    div()
                        .flex_none()
                        .size(unit(36.0))
                        .rounded(theme.radius(Radius::Medium))
                        .bg(theme.wash(Tone::Accent))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(Icon::new(icon).size(Size::S).paint(Tone::Accent)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(unit(2.0))
                        .child(Text::plain(SharedString::from(format!("lt-{id}")), word.shared(lang)).size(Size::S).bold(true))
                        .child(Text::plain(SharedString::from(format!("lh-{id}")), help.shared(lang)).size(Size::Xs).paint(Tone::Dim).lines(1)),
                )
                .child(Icon::new("arrow-up-right").size(Size::S).paint(Tone::Dim))
        };
        let rows = LINK_ROWS.map(|pair| {
            div()
                .w_full()
                .flex()
                .gap(unit(10.0))
                .child(make_card(pair[0]))
                .child(make_card(pair[1]))
        });
        let grid = div().w_full().flex().flex_col().gap(unit(10.0)).children(rows).into_any_element();
        let to_trouble = cx.weak_entity();
        let footer_link = |id: &'static str, word: UpdateWord, url: &'static str| {
            Button::new(id, word.shared(lang))
                .size(Size::Xs)
                .style(ButtonStyle::Ghost)
                .on_press(move |_, cx| cx.open_url(url))
        };
        let dot = |id: &'static str| Text::plain(id, "·").size(Size::Xs).paint(Tone::Dim);
        let colophon = div()
            .w_full()
            .pt(unit(8.0))
            .pb(unit(4.0))
            .flex()
            .flex_col()
            .items_center()
            .gap(unit(6.0))
            .child(Text::plain("colophon", UpdateWord::Colophon.shared(lang)).size(Size::Xs).paint(Tone::Dim))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_center()
                    .gap(unit(4.0))
                    .child(footer_link("about-license", UpdateWord::LinkLicense, LICENSE_URL))
                    .child(dot("dot-1"))
                    .child(footer_link("about-third", UpdateWord::LinkThirdParty, THIRD_PARTY_URL))
                    .child(dot("dot-2"))
                    .child(footer_link("about-privacy", UpdateWord::LinkPrivacy, PRIVACY_URL))
                    .child(dot("dot-3"))
                    .child(
                        Button::new("about-trouble", UpdateWord::OpenTrouble.shared(lang))
                            .size(Size::Xs)
                            .style(ButtonStyle::Ghost)
                            .on_press(move |window, cx| {
                                let _ = to_trouble.update(cx, |this, cx| this.visit(Target::Page(TROUBLE), window, cx));
                            }),
                    ),
            );
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(unit(18.0))
            .child(section_block("sec-links", UpdateWord::SecLinks, grid, theme))
            .child(section_block("sec-community", UpdateWord::SecCommunity, self.about_community(theme), theme))
            .child(colophon)
            .into_any_element()
    }

    pub(super) fn is_in_about_head(key: &str) -> bool {
        key == updates::CHECK
            || key == updates::CHANNEL
            || key == "update-version"
            || key == "update-trouble"
    }
}
