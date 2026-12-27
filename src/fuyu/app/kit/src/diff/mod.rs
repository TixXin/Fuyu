mod compare;

use std::{ops::Range, rc::Rc};

use gpui::{App, ElementId, HighlightStyle, InteractiveElement, IntoElement, ParentElement, Rems, RenderOnce, Role, SharedString, StatefulInteractiveElement, Styled, UnderlineStyle, Window, combine_highlights, div, prelude::FluentBuilder, px};
use gpui_base::SelectableText;

use crate::{code::{fold, highlights}, control::{Cut, Lettered}, theme::{Palette, Radius, Size, Theme, Tone, over}, words::Word};

const MOST_ROWS: usize = 400;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DiffRow {
    Same { old: usize, new: usize, text: SharedString },
    Added { new: usize, text: SharedString },
    Removed { old: usize, text: SharedString },
    Skipped(usize),
}

#[derive(Clone, PartialEq)]
enum Given {
    Texts(SharedString, SharedString),
    Rows(Rc<Vec<DiffRow>>),
}

#[derive(IntoElement)]
pub struct Diff {
    id: ElementId,
    given: Given,
    name: SharedString,
    language: SharedString,
    lines: usize,
}

type Styles = Vec<(Range<usize>, HighlightStyle)>;

#[derive(Default)]
struct Shown {
    open: bool,
    of: Option<(Given, SharedString, Palette)>,
    made: Rc<Made>,
}

#[derive(Default)]
struct Made {
    rows: Vec<(DiffRow, Styles)>,
    added: usize,
    removed: usize,
    largest: usize,
    endings: bool,
}

impl Diff {
    pub fn new(id: impl Into<ElementId>, before: impl Into<SharedString>, after: impl Into<SharedString>) -> Self {
        Self::of(id, Given::Texts(before.into(), after.into()))
    }

    pub fn rows(id: impl Into<ElementId>, rows: impl Into<Rc<Vec<DiffRow>>>) -> Self {
        Self::of(id, Given::Rows(rows.into()))
    }

    fn of(id: impl Into<ElementId>, given: Given) -> Self {
        Self { id: id.into(), given, name: SharedString::default(), language: SharedString::default(), lines: 0 }
    }

    pub fn name(mut self, name: impl Into<SharedString>) -> Self {
        self.name = name.into();
        self
    }

    pub fn language(mut self, language: impl Into<SharedString>) -> Self {
        self.language = language.into();
        self
    }

    pub fn lines(mut self, lines: usize) -> Self {
        self.lines = lines;
        self
    }
}

impl Made {
    fn new(given: &Given, language: &str, theme: &Theme) -> Self {
        let (rows, endings) = match given {
            Given::Texts(before, after) => (compare::rows(before, after), compare::endings_differ(before, after)),
            Given::Rows(rows) => (rows.as_ref().clone(), false),
        };
        let parts = compare::changed_parts(&rows);
        let mut made = Self { endings, ..Self::default() };
        for (row, part) in rows.into_iter().zip(parts) {
            let (text, tone) = match &row {
                DiffRow::Same { old, new, text } => {
                    made.largest = made.largest.max(*old).max(*new);
                    (text, None)
                }
                DiffRow::Added { new, text } => {
                    made.added += 1;
                    made.largest = made.largest.max(*new);
                    (text, Some(Tone::Good))
                }
                DiffRow::Removed { old, text } => {
                    made.removed += 1;
                    made.largest = made.largest.max(*old);
                    (text, Some(Tone::Danger))
                }
                DiffRow::Skipped(_) => {
                    made.rows.push((row, Vec::new()));
                    continue;
                }
            };
            let mark = tone.filter(|_| !part.is_empty()).map(|tone| {
                let color = theme.tone(tone);
                let style = if theme.contrast {
                    HighlightStyle { underline: Some(UnderlineStyle { thickness: px(2.0), color: Some(color), wavy: false }), ..HighlightStyle::default() }
                } else {
                    HighlightStyle { background_color: Some(color.opacity(0.28)), ..HighlightStyle::default() }
                };
                (part, style)
            });
            let painted = if made.rows.len() < MOST_ROWS { highlights(text, language, &theme.colors) } else { Vec::new() };
            let styles = combine_highlights(painted, mark).collect();
            made.rows.push((row, styles));
        }
        made
    }
}

fn line(at: usize, row: &DiffRow, styles: &Styles, digits: Rems, theme: &Theme) -> impl IntoElement + use<> {
    let colors = theme.colors;
    let (number, sign, tone, text) = match row {
        DiffRow::Same { new, text, .. } => (*new, "", None, text),
        DiffRow::Added { new, text } => (*new, "+", Some(Tone::Good), text),
        DiffRow::Removed { old, text } => (*old, "−", Some(Tone::Danger), text),
        DiffRow::Skipped(count) => {
            return div().id(("row", at)).role(Role::ListItem).aria_label(theme.lang.same_lines(*count)).w_full().px(theme.space(Size::M)).py(theme.space(Size::Xs)).font_family(theme.font.clone()).text_color(colors.dim).child(theme.lang.same_lines(*count));
        }
    };
    let said: SharedString = match row {
        DiffRow::Added { .. } => format!("{} {number}: {text}", Word::LineAdded.text(theme.lang)).into(),
        DiffRow::Removed { .. } => format!("{} {number}: {text}", Word::LineRemoved.text(theme.lang)).into(),
        _ => format!("{number}: {text}").into(),
    };
    let front = tone.map_or(colors.faint, |tone| theme.tone(tone));
    div()
        .id(("row", at))
        .role(Role::ListItem)
        .aria_label(said)
        .w_full()
        .min_w_0()
        .flex()
        .items_start()
        .pr(theme.space(Size::M))
        .when_some(tone, |made, tone| made.bg(theme.wash(tone)))
        .child(div().flex_none().w(digits).pl(theme.space(Size::S)).flex().justify_end().text_color(front).child(number.to_string()))
        .child(div().flex_none().w(theme.text_size(Size::S) * 1.5).flex().justify_center().text_color(front).child(sign))
        .child(div().flex_1().min_w_0().min_h(theme.line_height(Size::S)).child(SelectableText::new(("words", at), text.clone()).highlights(styles.iter().cloned()).selection_color(colors.selection).in_paint_order()))
}

impl RenderOnce for Diff {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Theme::of(cx);
        let colors = theme.colors;
        let state = window.use_keyed_state((self.id.clone(), "diff"), cx, |_, _| Shown::default());
        let of = Some((self.given, self.language, colors));
        let (made, open) = state.update(cx, |state, _| {
            if state.of != of {
                if let Some((given, language, _)) = &of {
                    state.made = Rc::new(Made::new(given, language, &theme));
                }
                state.of = of;
            }
            (Rc::clone(&state.made), state.open || self.lines == 0)
        });
        let most = if open { MOST_ROWS } else { self.lines.min(MOST_ROWS) };
        let left = made.rows.len().saturating_sub(most);
        let digits = theme.text_size(Size::S) * (0.58 * made.largest.max(10).ilog10() as f32 + 0.58) + theme.space(Size::S);
        let toggle = (self.lines > 0 && made.rows.len() > self.lines).then(|| {
            let state = state.clone();
            fold("fold", open, left, &theme).on_press(move |_, cx| {
                state.update(cx, |state, cx| {
                    state.open = !state.open;
                    cx.notify();
                });
            })
        });
        let note = if open && left > 0 {
            Some(theme.lang.unseen_lines(left))
        } else if made.endings {
            Some(Word::LineEnds.shared(theme.lang))
        } else {
            made.rows.is_empty().then(|| Word::NoChange.shared(theme.lang))
        };
        let counts = theme.lang.changed_lines(made.added, made.removed);
        let said: SharedString = if self.name.is_empty() { counts.clone() } else { format!("{}, {counts}", self.name).into() };
        let small = |made: gpui::Div| made.sized(&theme, Size::S);
        div()
            .id(self.id)
            .role(Role::List)
            .aria_label(said)
            .w_full()
            .min_w_0()
            .rounded(theme.radius(Radius::Medium))
            .overflow_hidden()
            .bg(colors.sunken)
            .when(!self.name.is_empty(), |shown| {
                shown.child(
                    small(div())
                        .w_full()
                        .flex()
                        .items_center()
                        .gap(theme.space(Size::M))
                        .px(theme.space(Size::M))
                        .py(theme.space(Size::S))
                        .child(div().flex_1().min_w_0().cut().child(self.name.clone()))
                        .child(div().flex_none().text_color(over(theme.tone(Tone::Good), colors.surface)).child(format!("+{}", made.added)))
                        .child(div().flex_none().text_color(over(theme.tone(Tone::Danger), colors.surface)).child(format!("−{}", made.removed))),
                )
            })
            .when(!made.rows.is_empty(), |shown| {
                shown.child(small(div()).w_full().py(theme.space(Size::S)).font_family(theme.mono.clone()).children(made.rows.iter().take(most).enumerate().map(|(at, (row, styles))| line(at, row, styles, digits, &theme))))
            })
            .when_some(note, |shown, words| shown.child(small(div()).px(theme.space(Size::M)).py(theme.space(Size::S)).text_color(colors.dim).child(words)))
            .when_some(toggle, |shown, toggle| shown.child(div().px(theme.space(Size::Xs)).pb(theme.space(Size::Xs)).flex().child(toggle)))
    }
}

#[cfg(test)]
mod tests;
