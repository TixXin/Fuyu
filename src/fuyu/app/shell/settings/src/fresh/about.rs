mod links;
mod update_hub;

use std::{sync::Arc, time::Duration};

use app_kit::{
    APP_ICON_ASSET, Lang, Radius, Size, Theme, Tone, badge::Badge, button::{Button, ButtonStyle}, popover::Popover,
    text::Text, unit,
};
use gpui::{
    AnyElement, App, Context, InteractiveElement, IntoElement, ObjectFit, ParentElement, SharedString, Styled,
    StyledImage, WeakEntity, Window, div, img,
};

use super::{FreshSettings, backup, update_words::UpdateWord};
use crate::{REMINDER_MODE, ReminderMode, Target, Word, updates};

const RELEASES_URL: &str = "https://github.com/TixXin/fuyu/releases";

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

    pub(super) fn is_in_about_head(key: &str) -> bool {
        key == updates::CHECK
            || key == updates::CHANNEL
            || key == "update-version"
            || key == "update-trouble"
    }
}
