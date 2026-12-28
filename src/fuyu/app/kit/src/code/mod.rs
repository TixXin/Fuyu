mod paint;

use std::{ops::Range, rc::Rc};

use gpui::{App, ClipboardItem, ElementId, HighlightStyle, InteractiveElement, IntoElement, ParentElement, RenderOnce, Role, ScrollEvent, ScrollHandle, SharedString, StatefulInteractiveElement, Styled, Task, Window, div, prelude::FluentBuilder, px};
use gpui_base::SelectableText;

use crate::{button::{Button, ButtonStyle}, control::Lettered, theme::{Palette, Radius, Size, Theme, Tone, over}, words::Word};

pub(crate) use paint::highlights;

pub(crate) const MOST_LINES: usize = 1000;
const MOST_LETTERS: usize = 60_000;
const WIDEST: usize = 400;

#[derive(IntoElement)]
pub struct Code {
    id: ElementId,
    source: SharedString,
    language: SharedString,
    lines: usize,
    wrap: bool,
}

#[derive(Default)]
struct Copied(Option<Task<()>>);

type Painted = Vec<(Range<usize>, HighlightStyle)>;

#[derive(Default)]
struct Shown {
    open: bool,
    made: Option<Made>,
    across: ScrollHandle,
}

#[derive(Clone)]
struct Made {
    of: (SharedString, SharedString, usize),
    colors: Palette,
    text: SharedString,
    left: usize,
    painted: Rc<Painted>,
}

impl Code {
    pub fn new(id: impl Into<ElementId>, source: impl Into<SharedString>) -> Self {
        Self { id: id.into(), source: source.into(), language: SharedString::default(), lines: 0, wrap: true }
    }

    pub fn language(mut self, language: impl Into<SharedString>) -> Self {
        self.language = language.into();
        self
    }

    pub fn lines(mut self, lines: usize) -> Self {
        self.lines = lines;
        self
    }

    pub fn wrap(mut self, wrap: bool) -> Self {
        self.wrap = wrap;
        self
    }
}

pub(crate) fn hold_sideways(across: ScrollHandle) -> impl Fn(&ScrollEvent, &mut Window, &mut App) + 'static {
    move |event, window, cx| {
        let by = event.delta.pixel_delta(window.line_height());
        if across.max_offset().x > px(0.0) && by.x.abs() > by.y.abs() {
            cx.stop_propagation();
        }
    }
}

pub(crate) fn cut(source: &str, lines: usize, letters: usize) -> (usize, usize) {
    let mut end = source.match_indices('\n').nth(lines.saturating_sub(1)).map_or(source.len(), |(at, _)| at);
    if let Some((at, _)) = source.char_indices().nth(letters) {
        end = end.min(at);
    }
    (end, source[end..].matches('\n').count())
}

fn hidden(letter: char) -> bool {
    matches!(letter, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{200b}'..='\u{200f}' | '\u{feff}' | '\u{7f}') || (letter.is_control() && !matches!(letter, '\n' | '\t'))
}

pub(crate) fn seen(source: &str) -> SharedString {
    let source = source.replace("\r\n", "\n");
    if !source.contains(hidden) {
        return source.into();
    }
    let mut made = String::with_capacity(source.len());
    for letter in source.chars() {
        if hidden(letter) { made.push_str(&format!("[U+{:04X}]", u32::from(letter))) } else { made.push(letter) }
    }
    made.into()
}

pub(crate) fn copy_button(id: impl Into<ElementId>, words: SharedString, window: &mut Window, cx: &mut App) -> Button {
    let id = id.into();
    let theme = Theme::of(cx);
    let copied = window.use_keyed_state((id.clone(), "copied"), cx, |_, _| Copied::default());
    let done = copied.read(cx).0.is_some();
    let patience = theme.motion.settle;
    let button = if done { Button::icon_only(id, "check", Word::Copied.shared(theme.lang)).tone(Tone::Good) } else { Button::icon_only(id, "copy", Word::Copy.shared(theme.lang)) };
    button.size(Size::Xs).on_press(move |_, cx| {
        cx.write_to_clipboard(ClipboardItem::new_string(words.to_string()));
        copied.update(cx, |copied, cx| {
            copied.0 = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(patience).await;
                let _ = this.update(cx, |this, cx| {
                    this.0 = None;
                    cx.notify();
                });
            }));
            cx.notify();
        });
    })
}

pub(crate) fn fold(id: &'static str, open: bool, left: usize, theme: &Theme) -> Button {
    let label = if open { Word::Less.shared(theme.lang) } else if left == 0 { Word::More.shared(theme.lang) } else { theme.lang.more_lines(left) };
    Button::new(id, label).size(Size::Xs).style(ButtonStyle::Ghost).tone(Tone::Accent).expanded(open)
}

impl RenderOnce for Code {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Theme::of(cx);
        let colors = theme.colors;
        let state = window.use_keyed_state((self.id.clone(), "code"), cx, |_, _| Shown::default());
        let source: SharedString = match self.source.trim_end_matches(['\n', '\r']) {
            trimmed if trimmed.len() == self.source.len() => self.source.clone(),
            trimmed => trimmed.to_owned().into(),
        };
        let open = state.read(cx).open || self.lines == 0;
        let across = state.read(cx).across.clone();
        let lines = if open { MOST_LINES } else { self.lines };
        let of = (source.clone(), self.language.clone(), lines);
        let made = state.update(cx, |state, _| {
            if let Some(made) = state.made.as_ref().filter(|made| made.of == of && made.colors == colors) {
                return made.clone();
            }
            let (end, left) = cut(&source, lines, if open { MOST_LETTERS } else { lines * WIDEST });
            let text = seen(&source[..end]);
            let painted = Rc::new(highlights(&text, &self.language, &colors));
            let made = Made { of, colors, text, left: if end == source.len() { 0 } else { left.max(1) }, painted };
            state.made = Some(made.clone());
            made
        });
        let foldable = self.lines > 0 && (made.left > 0 || state.read(cx).open);
        let toggle = foldable.then(|| {
            let state = state.clone();
            fold("fold", open, made.left, &theme).on_press(move |_, cx| {
                state.update(cx, |state, cx| {
                    state.open = !state.open;
                    cx.notify();
                });
            })
        });
        let unseen = (open && made.left > 0).then(|| theme.lang.unseen_lines(made.left));
        let words = SelectableText::new("words", made.text.clone()).highlights(made.painted.iter().cloned()).selection_color(colors.selection).in_paint_order();
        div()
            .id(self.id)
            .role(Role::Code)
            .aria_label(made.text.clone())
            .relative()
            .w_full()
            .min_w_0()
            .rounded(theme.around(Radius::Medium, theme.space(Size::Xs)))
            .bg(colors.sunken)
            .child(
                div()
                    .id("scroll")
                    .w_full()
                    .py(theme.space(Size::M))
                    .pl(theme.space(Size::L))
                    .pr(theme.control_height(Size::Xs) + theme.space(Size::M))
                    .font_family(theme.mono.clone())
                    .sized(&theme, Size::S)
                    .when(!self.wrap, |made| made.flex().overflow_x_scroll().restrict_scroll_to_axis().whitespace_nowrap().track_scroll(&across).on_scroll(hold_sideways(across.clone())))
                    .child(div().when(!self.wrap, |made| made.flex_none().min_w_full()).child(words)),
            )
            .child(div().absolute().top(theme.space(Size::Xs)).right(theme.space(Size::Xs)).rounded(theme.radius(Radius::Medium)).bg(over(colors.sunken, colors.surface)).child(copy_button("copy", source, window, cx)))
            .when_some(unseen, |made, words| made.child(div().px(theme.space(Size::L)).pb(theme.space(Size::S)).sized(&theme, Size::S).text_color(colors.dim).child(words)))
            .when_some(toggle, |made, toggle| made.child(div().px(theme.space(Size::Xs)).pb(theme.space(Size::Xs)).flex().child(toggle)))
    }
}

#[cfg(test)]
mod tests;
