use app_kit::{
    Lang, Radius, Size, Theme, Tone,
    badge::{Badge, BadgeKind},
    text::Text,
    unit,
};
use gpui::{AnyElement, InteractiveElement, IntoElement, ParentElement, SharedString, Styled, div};

use super::{copy, matches_text, section_head};
use crate::{
    Word,
    fresh::{FreshSettings, keys, pages},
    search::hits::Query,
};

struct CheatRow {
    label: SharedString,
    zh: &'static str,
    en: &'static str,
    keys: Vec<AnyElement>,
}

fn cap(keys_str: &str) -> AnyElement {
    Badge::new(BadgeKind::Key(keys::drawn(keys_str))).paint(Tone::Dim).into_any_element()
}

fn cheat_grid(id: &'static str, rows: Vec<CheatRow>, narrow: bool, theme: &Theme) -> AnyElement {
    let tile = |row: CheatRow| {
        div()
            .id(row.label.clone())
            .flex_1()
            .min_w(if narrow { unit(0.0) } else { unit(260.0) })
            .px(theme.space(Size::M))
            .py(theme.space(Size::S))
            .rounded(theme.radius(Radius::Medium))
            .bg(theme.colors.sunken)
            .flex()
            .items_center()
            .justify_between()
            .gap(theme.space(Size::M))
            .child(div().flex_1().min_w_0().child(Text::plain("cheat", row.label).size(Size::S).paint(Tone::Dim)))
            .child(div().flex_none().flex().items_center().gap(theme.space(Size::Xs)).children(row.keys))
            .into_any_element()
    };

    let content: Vec<AnyElement> = if narrow {
        rows.into_iter().map(tile).collect()
    } else {
        let mut iter = rows.into_iter();
        let mut lines = Vec::new();
        while let Some(first) = iter.next() {
            let second = iter.next();
            let mut line = div().w_full().flex().gap(theme.space(Size::S)).child(tile(first));
            if let Some(second) = second {
                line = line.child(tile(second));
            } else {
                line = line.child(div().flex_1());
            }
            lines.push(line.into_any_element());
        }
        lines
    };

    div()
        .id(id)
        .w_full()
        .p(theme.space(Size::S))
        .rounded(theme.radius(Radius::Large))
        .bg(theme.colors.card)
        .border_1()
        .border_color(theme.colors.line)
        .flex()
        .flex_col()
        .gap(theme.space(Size::S))
        .children(content)
        .into_any_element()
}

impl FreshSettings {
    pub(super) fn reference_sections(&self, query: &mut Option<Query<'_>>, theme: &Theme) -> Vec<AnyElement> {
        let lang = theme.lang;
        let narrow = self.shortcuts.is_narrow();
        let last = pages::visible(&self.panels.layout.menu, &self.known.facts).count().clamp(1, 9);
        let from_word = |word: Word, keys: Vec<AnyElement>| CheatRow {
            label: word.shared(lang),
            zh: word.text(Lang::Zh),
            en: word.text(Lang::En),
            keys,
        };
        let window_all = vec![
            from_word(Word::KeysFind, vec![cap(keys::FIND)]),
            from_word(
                Word::KeysPages,
                vec![
                    cap("Ctrl+1"),
                    Text::plain("to", Word::KeysTo.shared(lang)).size(Size::S).paint(Tone::Dim).into_any_element(),
                    cap(&format!("Ctrl+{last}")),
                ],
            ),
            from_word(Word::KeysSide, vec![cap(keys::SIDE)]),
            from_word(
                Word::KeysBack,
                vec![
                    cap(keys::BACK),
                    Text::plain("or", "/").size(Size::S).paint(Tone::Dim).into_any_element(),
                    cap(keys::AHEAD),
                ],
            ),
            from_word(Word::KeysUp, vec![cap("Escape")]),
            from_word(Word::KeysUndo, vec![cap("Ctrl+Z")]),
        ];

        let window_rows: Vec<_> = window_all
            .into_iter()
            .filter(|row| matches_text(query, row.zh, row.en, &["设置窗口", "window"]))
            .collect();

        let from_say = |say: copy::Say, keys: Vec<AnyElement>| CheatRow {
            label: copy::shared(say, lang),
            zh: say.0,
            en: say.1,
            keys,
        };
        let fixed_all = vec![
            from_say(copy::FIXED_COLLAPSE, vec![cap("Escape")]),
            from_say(
                copy::FIXED_MOVE,
                vec![Badge::text(copy::shared(copy::FIXED_DRAG, lang)).paint(Tone::Dim).into_any_element()],
            ),
        ];

        let fixed_rows: Vec<_> = fixed_all
            .into_iter()
            .filter(|row| {
                matches_text(query, row.zh, row.en, &[copy::FIXED_DRAG.0, copy::FIXED_DRAG.1, "esc", "岛", "island"])
            })
            .collect();

        let mut out = Vec::new();
        if !window_rows.is_empty() {
            out.push(
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap(theme.space(Size::S))
                    .child(section_head(copy::shared(copy::SECTION_WINDOW, lang), Some(copy::shared(copy::SCOPE_WINDOW, lang)), theme))
                    .child(cheat_grid("window-keys", window_rows, narrow, theme))
                    .into_any_element(),
            );
        }
        if !fixed_rows.is_empty() {
            out.push(
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap(theme.space(Size::S))
                    .child(section_head(copy::shared(copy::SECTION_FIXED, lang), Some(copy::shared(copy::SCOPE_FIXED, lang)), theme))
                    .child(cheat_grid("fixed-keys", fixed_rows, narrow, theme))
                    .into_any_element(),
            );
        }
        out
    }
}
