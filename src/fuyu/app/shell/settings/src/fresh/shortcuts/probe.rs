use app_kit::{
    Keys, Lang, Radius, Size, Theme, Tone, badge::{Badge, BadgeKind}, button::{Button, ButtonStyle}, text::Text,
    unit,
};
use app_shell_core::pages::shortcut::{NEXT, PREVIOUS, in_effect};
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Role, SharedString,
    StatefulInteractiveElement, Styled, div,
};

use super::{ProbeMatch, ProbeResult, copy, drawn};
use crate::{Word, commands, fresh::FreshSettings, island_keys, spec::said};

impl FreshSettings {
    pub(super) fn find_shortcut_owners(&self, keys: &str, lang: Lang) -> Vec<ProbeMatch> {
        let wanted = Keys::system_wide(keys);
        let mut found = Vec::new();
        for cmd in &self.known.facts.commands {
            if !cmd.key.is_empty() && Keys::system_wide(&cmd.key) == wanted {
                let group = if cmd.plugin == island_keys::OWNER {
                    island_keys::title()
                } else {
                    cmd.plugin_title.clone()
                };
                found.push(ProbeMatch {
                    key: commands::key(&cmd.plugin, &cmd.id),
                    title: said(&cmd.title, lang),
                    group: said(&group, lang),
                });
            }
        }
        let next = in_effect(&self.known.island.next, NEXT);
        if Keys::system_wide(&next) == wanted {
            found.push(ProbeMatch {
                key: "island/next".into(),
                title: copy::shared(copy::NEXT_TITLE, lang),
                group: copy::shared(copy::SECTION_PAGING, lang),
            });
        }
        let previous = in_effect(&self.known.island.previous, PREVIOUS);
        if Keys::system_wide(&previous) == wanted {
            found.push(ProbeMatch {
                key: "island/previous".into(),
                title: copy::shared(copy::PREV_TITLE, lang),
                group: copy::shared(copy::SECTION_PAGING, lang),
            });
        }
        found
    }

    pub(super) fn probe_banner(&self, result: &ProbeResult, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let lang = theme.lang;
        let close_this = cx.weak_entity();
        let close = Button::icon_only("close-probe", "x", Word::Close.shared(lang))
            .size(Size::S)
            .style(ButtonStyle::Ghost)
            .on_press(move |_, cx| {
                let _ = close_this.update(cx, |this, cx| {
                    this.shortcuts.probe = None;
                    cx.notify();
                });
            });
        let (tone, body): (Tone, AnyElement) = if result.matches.is_empty() {
            (
                Tone::Good,
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(theme.space(Size::S))
                    .child(Badge::new(BadgeKind::Key(drawn(&result.keys))).paint(Tone::Good))
                    .child(Text::plain("free", copy::shared(copy::PROBE_FREE, lang)).size(Size::S).paint(Tone::Good))
                    .into_any_element(),
            )
        } else {
            let is_conflict = result.matches.len() > 1;
            let tone = if is_conflict { Tone::Danger } else { Tone::Accent };
            let prefix = if is_conflict { copy::PROBE_CONFLICT } else { copy::PROBE_USED };
            let names: SharedString = result.matches.iter()
                .map(|one| format!("{} · {}", one.group, one.title))
                .collect::<Vec<_>>()
                .join(" / ")
                .into();
            let jumps = result.matches.iter().enumerate().map(|(at, one)| {
                let this = cx.weak_entity();
                let key = one.key.clone();
                Button::new(("locate", at), copy::shared(copy::PROBE_LOCATE, lang))
                    .size(Size::S)
                    .on_press(move |window, cx| {
                        let _ = this.update(cx, |this, cx| this.point_shortcut(key.clone(), window, cx));
                    })
            });
            (
                tone,
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap(theme.space(Size::S))
                    .child(
                        div()
                            .flex_1()
                            .min_w(unit(160.0))
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(theme.space(Size::S))
                            .child(Badge::new(BadgeKind::Key(drawn(&result.keys))).paint(tone))
                            .child(Text::plain("prefix", copy::shared(prefix, lang)).size(Size::S).paint(Tone::Dim))
                            .child(Text::plain("owners", names).size(Size::S).bold(true)),
                    )
                    .child(div().flex_none().flex().items_center().gap(theme.space(Size::Xs)).children(jumps))
                    .into_any_element(),
            )
        };
        div()
            .id("probe-banner")
            .role(Role::Status)
            .w_full()
            .px(theme.space(Size::M))
            .py(theme.space(Size::S))
            .rounded(theme.radius(Radius::Medium))
            .border_1()
            .border_color(theme.tone(tone))
            .bg(theme.wash(tone))
            .flex()
            .items_center()
            .gap(theme.space(Size::S))
            .child(body)
            .child(close)
            .into_any_element()
    }
}
