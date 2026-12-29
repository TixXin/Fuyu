use app_kit::{
    Keys, Opt, Radius, Size, Theme, Tone,
    badge::{Badge, BadgeKind},
    choice::Choice,
    form::Value,
    text::Text,
    toggle::Toggle,
    unit,
};
use app_shell_core::pages::shortcut::{NEXT, PREVIOUS, digit_modifiers, in_effect};
use gpui::{AnyElement, Context, InteractiveElement, IntoElement, ParentElement, SharedString, Styled, div, prelude::FluentBuilder};

use super::{Filter, ListenMode, copy, drawn, matches_text, section_head};
use crate::{fresh::FreshSettings, search::hits::Query};

const DIGITS: [&str; 5] = ["Alt", "Ctrl", "Ctrl+Alt", "Alt+Shift", "Ctrl+Shift"];

fn modifier_label(id: &str, short: bool) -> SharedString {
    if cfg!(target_os = "macos") {
        let sign = drawn(id);
        if short {
            return sign;
        }
        let words: Vec<_> = id.split('+').map(|part| match part {
            "Ctrl" => "Control",
            "Alt" => "Option",
            other => other,
        }).collect();
        format!("{sign} {}", words.join("+")).into()
    } else if short {
        id.into()
    } else {
        id.replace('+', " + ").into()
    }
}

impl FreshSettings {
    pub(super) fn island_shortcut_section(
        &self,
        query: &mut Option<Query<'_>>,
        theme: &Theme,
        cx: &Context<Self>,
    ) -> Option<AnyElement> {
        if self.shortcuts.filter == Filter::Issue {
            return None;
        }
        let lang = theme.lang;
        let island = &self.known.island;
        let digit_now = digit_modifiers(&island.digits);
        let next_now = in_effect(&island.next, NEXT);
        let prev_now = in_effect(&island.previous, PREVIOUS);
        let digit_drawn = drawn(&digit_now);
        let next_drawn = drawn(&next_now);
        let prev_drawn = drawn(&prev_now);

        let matched = matches_text(
            query,
            copy::SECTION_PAGING.0,
            copy::SECTION_PAGING.1,
            &[
                copy::text(copy::DIGIT_TITLE, lang),
                copy::text(copy::NEXT_TITLE, lang),
                copy::text(copy::PREV_TITLE, lang),
                copy::text(copy::ARROWS_TITLE, lang),
                copy::text(copy::HOVER_TITLE, lang),
                &digit_now,
                &digit_drawn,
                &next_now,
                &next_drawn,
                &prev_now,
                &prev_drawn,
            ],
        );
        if !matched {
            return None;
        }

        let preview = self.island_preview_strip(&digit_now, &next_now, &prev_now, theme);
        let card = self.island_settings_card(&digit_now, &next_now, &prev_now, theme, cx);

        Some(
            div()
                .w_full()
                .flex()
                .flex_col()
                .gap(theme.space(Size::S))
                .child(section_head(copy::shared(copy::SECTION_PAGING, lang), Some(copy::shared(copy::SCOPE_ISLAND, lang)), theme))
                .child(preview)
                .child(card)
                .into_any_element(),
        )
    }

    fn island_preview_strip(&self, digit_now: &str, next_now: &str, prev_now: &str, theme: &Theme) -> AnyElement {
        let lang = theme.lang;
        let island = &self.known.island;
        let narrow = self.shortcuts.is_narrow();
        let tile = |content: AnyElement| {
            div()
                .flex_1()
                .min_w(if narrow { unit(0.0) } else { unit(180.0) })
                .px(theme.space(Size::M))
                .py(theme.space(Size::S))
                .rounded(theme.radius(Radius::Medium))
                .bg(theme.colors.card)
                .border_1()
                .border_color(theme.colors.line)
                .child(content)
        };

        let digits_tile = tile(
            div()
                .flex()
                .flex_col()
                .gap(theme.space(Size::S))
                .child(Text::plain("p-digits", copy::shared(copy::PREVIEW_DIGITS, lang)).size(Size::S).paint(Tone::Dim))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(theme.space(Size::Xs))
                        .child(Badge::new(BadgeKind::Key(drawn(digit_now))).paint(Tone::Accent))
                        .child(Text::plain("plus", "+").size(Size::S).paint(Tone::Dim))
                        .child(Badge::new(BadgeKind::Key("1".into())).paint(Tone::Dim))
                        .child(Badge::new(BadgeKind::Key("2".into())).paint(Tone::Dim))
                        .child(Text::plain("dots", "…").size(Size::S).paint(Tone::Dim))
                        .child(Badge::new(BadgeKind::Key("9".into())).paint(Tone::Dim)),
                )
                .into_any_element(),
        );

        let cycle_tile = tile(
            div()
                .flex()
                .flex_col()
                .gap(theme.space(Size::S))
                .child(Text::plain("p-cycle", copy::shared(copy::PREVIEW_CYCLE, lang)).size(Size::S).paint(Tone::Dim))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(theme.space(Size::Xs))
                        .child(Badge::new(BadgeKind::Key(drawn(prev_now))).paint(Tone::Dim))
                        .child(Text::plain("slash", "/").size(Size::S).paint(Tone::Dim))
                        .child(Badge::new(BadgeKind::Key(drawn(next_now))).paint(Tone::Dim)),
                )
                .into_any_element(),
        );

        let hover_badge = if island.hover_takes_keyboard {
            Badge::text(copy::shared(copy::PREVIEW_HOVER_ON, lang)).paint(Tone::Accent)
        } else {
            Badge::text(copy::shared(copy::PREVIEW_HOVER_OFF, lang)).paint(Tone::Dim)
        };
        let arrows_tile = tile(
            div()
                .flex()
                .flex_col()
                .gap(theme.space(Size::S))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(theme.space(Size::Xs))
                        .child(Text::plain("p-arrows", copy::shared(copy::PREVIEW_ARROWS, lang)).size(Size::S).paint(Tone::Dim))
                        .child(hover_badge),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(theme.space(Size::Xs))
                        .when(!island.arrow_keys, |made| made.opacity(0.45))
                        .child(Badge::new(BadgeKind::Key(Keys::in_window("left").shown())).paint(Tone::Dim))
                        .child(Badge::new(BadgeKind::Key(Keys::in_window("right").shown())).paint(Tone::Dim))
                        .child(Badge::new(BadgeKind::Key(Keys::in_window("up").shown())).paint(Tone::Dim))
                        .child(Badge::new(BadgeKind::Key(Keys::in_window("down").shown())).paint(Tone::Dim))
                        .when(!island.arrow_keys, |made| {
                            made.child(Text::plain("arrows-off", copy::shared(copy::PREVIEW_OFF, lang)).size(Size::S).paint(Tone::Dim))
                        }),
                )
                .into_any_element(),
        );

        div()
            .w_full()
            .p(theme.space(Size::S))
            .rounded(theme.radius(Radius::Large))
            .bg(theme.colors.sunken)
            .border_1()
            .border_color(theme.colors.line)
            .flex()
            .map(|made| if narrow { made.flex_col() } else { made.flex_wrap() })
            .gap(theme.space(Size::S))
            .child(digits_tile)
            .child(cycle_tile)
            .child(arrows_tile)
            .into_any_element()
    }

    fn island_settings_card(
        &self,
        digit_now: &str,
        next_now: &str,
        prev_now: &str,
        theme: &Theme,
        cx: &Context<Self>,
    ) -> AnyElement {
        let lang = theme.lang;
        let island = &self.known.island;
        let narrow = self.shortcuts.is_narrow();
        let options = DIGITS.into_iter().map(|id| Opt::new(id, modifier_label(id, narrow)));
        let digit_this = cx.weak_entity();
        let digits_choice = Choice::new("island-digits", copy::shared(copy::DIGIT_TITLE, lang), options)
            .picked([digit_now])
            .on_pick(move |picks, window, cx| {
                if let Some(picked) = picks.into_iter().next() {
                    let _ = digit_this.update(cx, |this, cx| {
                        this.apply_shortcut_value("island/digits".into(), Value::Text(picked), window, cx);
                    });
                }
            });

        let digit_row = div()
            .w_full()
            .px(theme.space(Size::L))
            .py(theme.space(Size::M))
            .when(self.shortcuts.pointed.as_deref() == Some("island/digits"), |made| made.bg(theme.wash(Tone::Accent)))
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(theme.space(Size::M))
            .child(
                div()
                    .flex_1()
                    .min_w(unit(180.0))
                    .flex()
                    .flex_col()
                    .gap(unit(2.0))
                    .child(Text::plain("digit-title", copy::shared(copy::DIGIT_TITLE, lang)))
                    .child(Text::plain("digit-help", copy::shared(copy::DIGIT_HELP, lang)).size(Size::S).paint(Tone::Dim)),
            )
            .child(digits_choice);

        let key_row = |field_key: &'static str, title_say: copy::Say, value: &str, usual: &'static str| {
            let key: SharedString = field_key.into();
            let title = copy::shared(title_say, lang);
            let pointed = self.shortcuts.pointed.as_ref() == Some(&key);
            let listening = self.shortcuts.listening.as_ref().is_some_and(|one| one.mode == ListenMode::Record(key.clone()));
            let control = self.shortcut_control(&key, &title, value, usual, false, None, None, theme, cx);
            div()
                .id(field_key)
                .w_full()
                .px(theme.space(Size::L))
                .py(theme.space(Size::M))
                .border_t_1()
                .border_color(theme.colors.line)
                .when(pointed, |made| made.bg(theme.wash(Tone::Accent)))
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(theme.space(Size::M))
                .child(
                    div()
                        .flex_1()
                        .min_w(unit(160.0))
                        .flex()
                        .flex_col()
                        .gap(unit(2.0))
                        .child(Text::plain("title", title))
                        .when(listening, |made| {
                            made.child(Text::plain("hint", copy::shared(copy::LISTENING_HINT, lang)).size(Size::S).paint(Tone::Accent))
                        }),
                )
                .child(control)
        };

        let toggle_row = |id: &'static str, field_key: &'static str, title_say: copy::Say, help_say: copy::Say, on: bool| {
            let this = cx.weak_entity();
            let pointed = self.shortcuts.pointed.as_deref() == Some(field_key);
            div()
                .w_full()
                .px(theme.space(Size::L))
                .py(theme.space(Size::S))
                .border_t_1()
                .border_color(theme.colors.line)
                .when(pointed, |made| made.bg(theme.wash(Tone::Accent)))
                .child(super::super::body::flush(
                    Toggle::new(id, copy::shared(title_say, lang), on)
                        .hint(copy::shared(help_say, lang))
                        .on_change(move |next, window, cx| {
                            let _ = this.update(cx, |this, cx| {
                                this.apply_shortcut_value(field_key.into(), Value::Flag(next), window, cx);
                            });
                        }),
                ))
        };

        div()
            .w_full()
            .rounded(theme.radius(Radius::Large))
            .bg(theme.colors.card)
            .border_1()
            .border_color(theme.colors.line)
            .overflow_hidden()
            .child(digit_row)
            .child(key_row("island/next", copy::NEXT_TITLE, next_now, NEXT))
            .child(key_row("island/previous", copy::PREV_TITLE, prev_now, PREVIOUS))
            .child(toggle_row("island-arrow-keys", "island/arrow_keys", copy::ARROWS_TITLE, copy::ARROWS_HELP, island.arrow_keys))
            .child(toggle_row("island-hover-keys", "island/hover_takes_keyboard", copy::HOVER_TITLE, copy::HOVER_HELP, island.hover_takes_keyboard))
            .into_any_element()
    }
}
