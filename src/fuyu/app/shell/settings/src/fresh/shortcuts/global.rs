use std::collections::{HashMap, HashSet};

use app_kernel::Status;
use app_kit::{
    Keys, Lang, Radius, Reached, Ring, Size, Theme, Tone,
    badge::{Badge, BadgeKind},
    button::{Button, ButtonStyle},
    form::{Value, naming},
    icon::{Icon, IconSource},
    lively, plain_key,
    text::Text,
    unit,
};
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, KeyDownEvent, ParentElement, Role,
    SharedString, StatefulInteractiveElement, Styled, div, prelude::FluentBuilder,
};

use super::{Filter, ListenMode, copy, drawn, matches_text, section_head};
use crate::{
    Command, NoKeys, Word, commands,
    fresh::{FreshSettings, pages},
    island_keys,
    search::text::Query,
    spec::said,
};

#[derive(Clone)]
pub(super) struct Issue {
    pub(super) tone: Tone,
    pub(super) text: SharedString,
}

#[derive(Clone)]
pub(super) struct BannerIssue {
    pub(super) keys: SharedString,
    pub(super) tone: Tone,
    pub(super) target: SharedString,
    pub(super) title: SharedString,
    pub(super) reason: SharedString,
}

pub(super) struct Issues {
    pub(super) by_key: HashMap<SharedString, Issue>,
    pub(super) banners: Vec<BannerIssue>,
}

fn island_icon(id: &str) -> &'static str {
    match id {
        island_keys::OPEN => "panel-top",
        island_keys::LAYER => "layers",
        island_keys::LOCK => "lock",
        _ => "keyboard",
    }
}

impl FreshSettings {
    pub(super) fn shortcut_issues(&self, lang: Lang) -> Issues {
        let mut by_combo: HashMap<SharedString, Vec<&Command>> = HashMap::new();
        for cmd in &self.known.facts.commands {
            let key = commands::key(&cmd.plugin, &cmd.id);
            if cmd.key.is_empty() || self.known.command_blocked(&key, lang).is_some() {
                continue;
            }
            let shown = drawn(&cmd.key);
            by_combo.entry(shown).or_default().push(cmd);
        }

        let mut by_key = HashMap::new();
        let mut banners = Vec::new();
        let mut seen_dup: HashSet<SharedString> = HashSet::new();

        for cmd in &self.known.facts.commands {
            let key = commands::key(&cmd.plugin, &cmd.id);
            if self.known.command_blocked(&key, lang).is_some() {
                continue;
            }
            let shown = (!cmd.key.is_empty()).then(|| drawn(&cmd.key));
            let dup = shown.as_ref().and_then(|s| by_combo.get(s)).filter(|list| list.len() > 1);
            if let Some(holder) = &cmd.held_by {
                let text: SharedString = format!("{}{}", Word::HeldBy.text(lang), said(holder, lang)).into();
                by_key.insert(key.clone(), Issue { tone: Tone::Danger, text: text.clone() });
                if shown.is_some_and(|s| seen_dup.insert(s)) {
                    banners.push(BannerIssue {
                        keys: cmd.key.clone().into(),
                        tone: Tone::Danger,
                        target: key,
                        title: said(&cmd.title, lang),
                        reason: text,
                    });
                }
            } else if let Some(list) = dup {
                let others = list.iter()
                    .filter(|other| !(other.plugin == cmd.plugin && other.id == cmd.id))
                    .map(|other| said(&other.title, lang))
                    .collect::<Vec<_>>()
                    .join(" / ");
                let text: SharedString = format!("{}{others}", Word::HeldBy.text(lang)).into();
                by_key.insert(key.clone(), Issue { tone: Tone::Danger, text });
                if let Some(shown) = shown && seen_dup.insert(shown) {
                    let titles = list.iter().map(|one| said(&one.title, lang)).collect::<Vec<_>>().join(" / ");
                    banners.push(BannerIssue {
                        keys: cmd.key.clone().into(),
                        tone: Tone::Danger,
                        target: key,
                        title: titles.into(),
                        reason: copy::shared(copy::CONFLICT_DUP, lang),
                    });
                }
            } else if let Some(why) = cmd.not_free {
                let (tone, word) = match why {
                    NoKeys::Taken => (Tone::Warn, Word::KeysTaken),
                    NoKeys::NotAllowed => (Tone::Danger, Word::KeysNotAllowed),
                };
                let text = word.shared(lang);
                by_key.insert(key.clone(), Issue { tone, text: text.clone() });
                banners.push(BannerIssue {
                    keys: cmd.key.clone().into(),
                    tone,
                    target: key,
                    title: said(&cmd.title, lang),
                    reason: text,
                });
            }
        }
        Issues { by_key, banners }
    }

    pub(super) fn conflict_banner(&self, banners: &[BannerIssue], theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let lang = theme.lang;
        let heading: SharedString = if banners.len() == 1 {
            copy::shared(copy::CONFLICT_HEADING_ONE, lang)
        } else {
            copy::text(copy::CONFLICT_HEADING, lang).replace("{}", &banners.len().to_string()).into()
        };
        let head = div()
            .w_full()
            .px(theme.space(Size::L))
            .py(theme.space(Size::M))
            .border_b_1()
            .border_color(theme.colors.line)
            .flex()
            .items_center()
            .gap(theme.space(Size::M))
            .child(Icon::new("triangle-alert").size(Size::M).paint(Tone::Warn))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(unit(2.0))
                    .child(Text::plain("conflict-head", heading).size(Size::S).bold(true))
                    .child(Text::plain("conflict-sub", copy::shared(copy::CONFLICT_SUB, lang)).size(Size::S).paint(Tone::Dim)),
            );

        let rows = banners.iter().enumerate().map(|(at, item)| {
            let this = cx.weak_entity();
            let target = item.target.clone();
            let fix = Button::new(("fix-conflict", at), copy::shared(copy::CONFLICT_FIX, lang))
                .size(Size::S)
                .on_press(move |window, cx| {
                    let _ = this.update(cx, |this, cx| this.point_shortcut(target.clone(), window, cx));
                });
            div()
                .id(("conflict", at))
                .w_full()
                .px(theme.space(Size::L))
                .py(theme.space(Size::S))
                .when(at > 0, |made| made.border_t_1().border_color(theme.colors.line))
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
                        .flex_wrap()
                        .items_center()
                        .gap(theme.space(Size::S))
                        .child(Badge::new(BadgeKind::Key(drawn(&item.keys))).paint(item.tone))
                        .child(Text::plain("who", item.title.clone()).size(Size::S).bold(true))
                        .child(Text::plain("why", format!("· {}", item.reason)).size(Size::S).paint(Tone::Dim)),
                )
                .child(fix)
        });

        div()
            .id("shortcuts-conflicts")
            .role(Role::Alert)
            .w_full()
            .rounded(theme.radius(Radius::Large))
            .border_1()
            .border_color(theme.colors.warn)
            .bg(theme.wash(Tone::Warn))
            .overflow_hidden()
            .child(head)
            .children(rows)
            .into_any_element()
    }

    pub(super) fn global_sections(
        &self,
        issues: &Issues,
        query: Option<&Query>,
        theme: &Theme,
        cx: &Context<Self>,
    ) -> Vec<AnyElement> {
        let lang = theme.lang;
        let mut out = Vec::new();

        let island_cmds: Vec<&Command> = self.known.facts.commands.iter()
            .filter(|cmd| cmd.plugin == island_keys::OWNER)
            .filter(|cmd| self.command_visible(cmd, issues, query))
            .collect();

        if !island_cmds.is_empty() {
            let rows = island_cmds.into_iter().enumerate().map(|(at, cmd)| {
                self.command_row(cmd, Some(IconSource::from(island_icon(&cmd.id))), issues, at == 0, theme, cx)
            });
            let card = div()
                .w_full()
                .rounded(theme.radius(Radius::Large))
                .bg(theme.colors.card)
                .border_1()
                .border_color(theme.colors.line)
                .overflow_hidden()
                .children(rows);
            out.push(
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap(theme.space(Size::S))
                    .child(section_head(copy::shared(copy::SECTION_ISLAND, lang), Some(copy::shared(copy::SCOPE_GLOBAL, lang)), theme))
                    .child(card)
                    .into_any_element(),
            );
        }

        let mut groups: Vec<(&str, Vec<&Command>)> = Vec::new();
        for cmd in self.known.facts.commands.iter().filter(|cmd| cmd.plugin != island_keys::OWNER) {
            match groups.last_mut() {
                Some((plugin, list)) if *plugin == cmd.plugin => list.push(cmd),
                _ => groups.push((&cmd.plugin, vec![cmd])),
            }
        }

        let has_any_plugins = !groups.is_empty();
        let mut plugin_cards = Vec::new();
        for (plugin_id, cmds) in groups {
            let total_in_group = cmds.len();
            let bound_in_group = cmds.iter().filter(|cmd| !cmd.key.is_empty()).count();
            let visible: Vec<&Command> = cmds.into_iter().filter(|cmd| self.command_visible(cmd, issues, query)).collect();
            if visible.is_empty() {
                continue;
            }
            let card_meta = self.known.facts.card(plugin_id);
            let title = card_meta.map(|card| said(&card.title, lang)).unwrap_or_else(|| said(&visible[0].plugin_title, lang));
            let icon = card_meta.and_then(|card| card.icon.clone()).unwrap_or_else(|| IconSource::from("blocks"));
            let is_off = card_meta.is_some_and(|card| matches!(card.status, Status::Off { .. }));
            let open_this = cx.weak_entity();
            let plugin_owned = plugin_id.to_owned();
            let open_btn = Button::new(SharedString::from(format!("open-plugin-{plugin_owned}")), Word::PluginSettingsOpen.shared(lang))
                .size(Size::S)
                .style(ButtonStyle::Ghost)
                .on_press(move |window, cx| {
                    let _ = open_this.update(cx, |this, cx| this.enter(pages::plugin_page(&plugin_owned).into(), window, cx));
                });

            let header = div()
                .w_full()
                .px(theme.space(Size::L))
                .py(theme.space(Size::S))
                .bg(theme.colors.sunken)
                .border_b_1()
                .border_color(theme.colors.line)
                .flex()
                .items_center()
                .justify_between()
                .gap(theme.space(Size::S))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .items_center()
                        .gap(theme.space(Size::S))
                        .child(Icon::new(icon).size(Size::S).paint(if is_off { Tone::Dim } else { Tone::Accent }))
                        .child(Text::plain("plugin-title", title).size(Size::S).bold(true).paint(if is_off { Tone::Dim } else { Tone::Plain }))
                        .child(Badge::text(format!("{bound_in_group}/{total_in_group}")).paint(Tone::Dim))
                        .when(is_off, |made| made.child(Badge::text(Word::StateOff.shared(lang)).paint(Tone::Warn))),
                )
                .child(open_btn);

            let rows = visible.into_iter().enumerate().map(|(at, cmd)| {
                self.command_row(cmd, None, issues, at == 0, theme, cx)
            });

            plugin_cards.push(
                div()
                    .id(SharedString::from(format!("plugin-keys-{plugin_id}")))
                    .w_full()
                    .rounded(theme.radius(Radius::Large))
                    .bg(theme.colors.card)
                    .border_1()
                    .border_color(theme.colors.line)
                    .overflow_hidden()
                    .child(header)
                    .children(rows)
                    .into_any_element(),
            );
        }

        if !plugin_cards.is_empty() {
            out.push(
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap(theme.space(Size::S))
                    .child(section_head(copy::shared(copy::SECTION_PLUGINS, lang), None, theme))
                    .child(div().w_full().flex().flex_col().gap(theme.space(Size::M)).children(plugin_cards))
                    .into_any_element(),
            );
        } else if !has_any_plugins && query.is_none() && self.shortcuts.filter == Filter::All {
            let this = cx.weak_entity();
            let market = Button::new("shortcuts-to-market", Word::BrowseMarket.shared(lang))
                .size(Size::S)
                .icon("package")
                .on_press(move |window, cx| {
                    let _ = this.update(cx, |this, cx| this.enter(crate::pages::MARKET.into(), window, cx));
                });
            let empty_card = div()
                .w_full()
                .px(theme.space(Size::L))
                .py(theme.space(Size::L))
                .rounded(theme.radius(Radius::Large))
                .bg(theme.colors.card)
                .border_1()
                .border_color(theme.colors.line)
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
                        .flex_col()
                        .gap(unit(2.0))
                        .child(Text::plain("empty-title", copy::shared(copy::NO_PLUGINS_TITLE, lang)).size(Size::S).bold(true))
                        .child(Text::plain("empty-hint", copy::shared(copy::NO_PLUGINS_HINT, lang)).size(Size::S).paint(Tone::Dim)),
                )
                .child(market);
            out.push(
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap(theme.space(Size::S))
                    .child(section_head(copy::shared(copy::SECTION_PLUGINS, lang), None, theme))
                    .child(empty_card)
                    .into_any_element(),
            );
        }

        out
    }

    fn command_visible(&self, cmd: &Command, issues: &Issues, query: Option<&Query>) -> bool {
        let key = commands::key(&cmd.plugin, &cmd.id);
        match self.shortcuts.filter {
            Filter::All => {}
            Filter::Bound if cmd.key.is_empty() => return false,
            Filter::Bound => {}
            Filter::Issue if !issues.by_key.contains_key(&key) => return false,
            Filter::Issue => {}
        }
        let shown = drawn(&cmd.key);
        matches_text(
            query,
            &cmd.title.zh,
            &cmd.title.en,
            &[&cmd.hint.zh, &cmd.hint.en, &cmd.plugin_title.zh, &cmd.plugin_title.en, &cmd.plugin, &cmd.key, &shown],
        )
    }

    fn command_row(
        &self,
        cmd: &Command,
        icon: Option<IconSource>,
        issues: &Issues,
        first: bool,
        theme: &Theme,
        cx: &Context<Self>,
    ) -> AnyElement {
        let lang = theme.lang;
        let key = commands::key(&cmd.plugin, &cmd.id);
        let title = said(&cmd.title, lang);
        let hint = said(&cmd.hint, lang);
        let blocked = self.known.command_blocked(&key, lang);
        let issue = issues.by_key.get(&key);
        let pointed = self.shortcuts.pointed.as_ref() == Some(&key);
        let listening = self.shortcuts.listening.as_ref().filter(|one| one.mode == ListenMode::Record(key.clone()));
        let is_listening = listening.is_some();
        let listen_trouble = listening.and_then(|one| one.trouble).map(|word| naming(word.text(lang)));

        let control = self.shortcut_control(
            &key,
            &title,
            &cmd.key,
            &cmd.usual,
            true,
            blocked.as_ref(),
            issue,
            theme,
            cx,
        );

        let left_icon = icon.map(|src| {
            div()
                .flex_none()
                .size(unit(28.0))
                .rounded(theme.radius(Radius::Small))
                .bg(theme.glass_bed())
                .flex()
                .items_center()
                .justify_center()
                .child(Icon::new(src).size(Size::S).paint(if blocked.is_some() { Tone::Dim } else { Tone::Plain }))
        });

        let words = div()
            .flex_1()
            .min_w(unit(160.0))
            .flex()
            .flex_col()
            .gap(unit(2.0))
            .child(Text::plain("title", title).paint(if blocked.is_some() { Tone::Dim } else { Tone::Plain }))
            .when(!hint.is_empty(), |made| made.child(Text::plain("hint", hint).size(Size::S).paint(Tone::Dim)))
            .when(is_listening, |made| {
                let text = listen_trouble.unwrap_or_else(|| copy::shared(copy::LISTENING_HINT, lang));
                made.child(Text::plain("listen-hint", text).size(Size::S).paint(Tone::Accent))
            })
            .when_some(blocked.clone(), |made, why| {
                made.child(Text::plain("blocked", why).size(Size::S).paint(Tone::Dim))
            })
            .when(blocked.is_none() && !is_listening, |made| {
                made.when_some(issue, |made, issue| {
                    made.child(
                        div()
                            .pt(unit(2.0))
                            .flex()
                            .items_center()
                            .gap(theme.space(Size::Xs))
                            .child(Icon::new("triangle-alert").size(Size::Xs).paint(issue.tone))
                            .child(Text::plain("issue", issue.text.clone()).size(Size::S).paint(issue.tone)),
                    )
                })
            });

        div()
            .id(SharedString::from(format!("cmd-row-{key}")))
            .w_full()
            .px(theme.space(Size::L))
            .py(theme.space(Size::M))
            .when(!first, |made| made.border_t_1().border_color(theme.colors.line))
            .when(pointed, |made| made.bg(theme.wash(Tone::Accent)))
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(theme.space(Size::M))
            .child(div().flex_1().min_w(unit(180.0)).flex().items_start().gap(theme.space(Size::M)).children(left_icon).child(words))
            .child(control)
            .into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn shortcut_control(
        &self,
        key: &SharedString,
        title: &SharedString,
        value: &str,
        usual: &str,
        allow_clear: bool,
        blocked: Option<&SharedString>,
        issue: Option<&Issue>,
        theme: &Theme,
        cx: &Context<Self>,
    ) -> AnyElement {
        let lang = theme.lang;
        let colors = theme.colors;
        let off = blocked.is_some();
        let listening = self.shortcuts.listening.as_ref().filter(|one| one.mode == ListenMode::Record(key.clone()));
        let on = listening.is_some();

        let trouble: SharedString = if let Some(word) = listening.and_then(|one| one.trouble) {
            naming(word.text(lang))
        } else if let Some(issue) = issue {
            issue.text.clone()
        } else {
            SharedString::default()
        };

        let can_reset = !off && !on && !usual.is_empty() && Keys::system_wide(value) != Keys::system_wide(usual);
        let can_clear = !off && !on && allow_clear && !value.is_empty();

        let reset = can_reset.then(|| {
            let (this, key, usual) = (cx.weak_entity(), key.clone(), SharedString::from(usual.to_owned()));
            Button::icon_only(SharedString::from(format!("reset-{key}")), "rotate-ccw", format!("{} {title}", copy::text(copy::RESET_ACTION, lang)))
                .size(Size::S)
                .style(ButtonStyle::Ghost)
                .on_press(move |window, cx| {
                    let _ = this.update(cx, |this, cx| this.apply_shortcut_value(key.clone(), Value::Text(usual.clone()), window, cx));
                })
        });

        let clear = can_clear.then(|| {
            let (this, key) = (cx.weak_entity(), key.clone());
            Button::icon_only(SharedString::from(format!("clear-{key}")), "x", format!("{} {title}", copy::text(copy::CLEAR_ACTION, lang)))
                .size(Size::S)
                .style(ButtonStyle::Ghost)
                .on_press(move |window, cx| {
                    let _ = this.update(cx, |this, cx| this.apply_shortcut_value(key.clone(), Value::Text(SharedString::default()), window, cx));
                })
        });

        let (border_color, bg_color) = if on {
            (colors.accent, theme.wash(Tone::Accent))
        } else if let Some(issue) = issue {
            (theme.tone(issue.tone), theme.wash(issue.tone))
        } else {
            (if value.is_empty() { colors.line } else { colors.line_strong }, colors.sunken)
        };

        let words: SharedString = if on {
            app_kit::Word::PressKeys.shared(lang)
        } else if value.is_empty() {
            copy::shared(copy::RECORD_PROMPT, lang)
        } else {
            value.to_owned().into()
        };

        let this = cx.weak_entity();
        let record_key = key.clone();
        let cap_tone = issue.map_or(Tone::Dim, |one| one.tone);
        let hover_border = if on || issue.is_some() { border_color } else { colors.line_strong };
        let slot = div()
            .id(SharedString::from(format!("record-{key}")))
            .role(Role::Button)
            .aria_label(format!("{title}, {words}"))
            .aria_disabled(off)
            .when(!trouble.is_empty(), |made| made.aria_description(trouble))
            .min_w(unit(104.0))
            .h(theme.control_height(Size::M))
            .px(theme.space(Size::M))
            .flex()
            .items_center()
            .justify_center()
            .rounded(theme.radius(Radius::Medium))
            .ring(theme)
            .border_1()
            .border_color(border_color)
            .bg(bg_color)
            .map(|made| {
                if on {
                    made.child(Text::plain("recording", words).size(Size::S).paint(Tone::Accent))
                } else if value.is_empty() {
                    made.child(Text::plain("empty", words).size(Size::S).paint(Tone::Dim))
                } else {
                    made.child(Badge::new(BadgeKind::Key(drawn(value))).paint(cap_tone))
                }
            })
            .when(off, |made| made.opacity(0.45))
            .when(!off, |made| {
                let slot_focus = self.shortcuts.slot_focus(key, cx);
                let listen_focus = slot_focus.clone();
                made.track_focus(&slot_focus.tab_stop(lively(cx)))
                    .cursor_pointer()
                    .hover(move |style| style.border_color(hover_border))
                    .capture_key_down(|event: &KeyDownEvent, window, cx| {
                        if event.is_held && matches!(plain_key(event), Some("enter" | "space")) {
                            window.prevent_default();
                            cx.stop_propagation();
                        }
                    })
                    .on_activate(move |_, window, cx| {
                        let _ = this.update(cx, |this, cx| {
                            this.listen_shortcut(
                                ListenMode::Record(record_key.clone()),
                                listen_focus.clone(),
                                window,
                                cx,
                            );
                        });
                    })
            });

        div()
            .flex_none()
            .flex()
            .items_center()
            .gap(theme.space(Size::Xs))
            .children(reset)
            .children(clear)
            .child(slot)
            .into_any_element()
    }
}
