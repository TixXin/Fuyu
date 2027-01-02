mod one_line;

use std::{ops::Range, rc::Rc};

use gpui::{App, FontWeight, HighlightStyle, InteractiveElement, InteractiveText, IntoElement, MouseButton, MouseDownEvent, MouseUpEvent, ParentElement, Pixels, Point, RenderOnce, Role, SharedString, StatefulInteractiveElement, Styled, StyledText, UnderlineStyle, Window, canvas, div, prelude::FluentBuilder, px};
use gpui_base::{SelectableText, TextSelection};

use crate::{reach::Reached, control::{Choose, Cut, Lettered, Ring}, theme::{lively, Paint, Size, Theme, Tone, over, unit}, words::Word};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Span {
    pub text: SharedString,
    pub bold: bool,
    pub mark: bool,
    pub link: SharedString,
    pub paint: Option<Paint>,
}

impl Span {
    pub fn new(text: impl Into<SharedString>) -> Self {
        Self { text: text.into(), ..Self::default() }
    }

    pub fn bold(mut self) -> Self {
        self.bold = true;
        self
    }

    pub fn mark(mut self) -> Self {
        self.mark = true;
        self
    }

    pub fn link(mut self, link: impl Into<SharedString>) -> Self {
        self.link = link.into();
        self
    }

    pub fn tone(mut self, tone: Tone) -> Self {
        self.paint = Some(tone.into());
        self
    }
}

impl<T: Into<SharedString>> From<T> for Span {
    fn from(text: T) -> Self {
        Self::new(text)
    }
}

#[derive(IntoElement)]
pub struct Text {
    id: gpui::ElementId,
    spans: Vec<Span>,
    paint: Option<Paint>,
    size: Option<Size>,
    lines: usize,
    bold: bool,
    selectable: bool,
    grow: bool,
    expands: bool,
    on_link: Option<Choose<SharedString>>,
}

pub(crate) struct Laid {
    pub text: SharedString,
    pub styles: Vec<(Range<usize>, HighlightStyle)>,
    pub links: Vec<(Range<usize>, SharedString)>,
}

pub(crate) fn lay(spans: &[Span], theme: &Theme) -> Laid {
    let mut text = String::new();
    let (mut styles, mut links) = (Vec::new(), Vec::new());
    for span in spans.iter().filter(|span| !span.text.is_empty()) {
        let start = text.len();
        text.push_str(&span.text);
        let range = start..text.len();
        let link = !span.link.is_empty();
        if link {
            links.push((range.clone(), span.link.clone()));
        }
        let color = match span.paint {
            Some(paint) => Some(over(theme.paint(paint), theme.colors.surface)),
            None => link.then_some(theme.colors.accent),
        };
        let style = HighlightStyle {
            color,
            font_weight: span.bold.then_some(FontWeight::SEMIBOLD),
            background_color: span.mark.then_some(theme.colors.mark),
            underline: link.then(|| UnderlineStyle { thickness: px(1.0), color: color.map(|color| theme.thin(color, 0.5)), wavy: false }),
            ..HighlightStyle::default()
        };
        if style != HighlightStyle::default() {
            styles.push((range, style));
        }
    }
    Laid { text: text.into(), styles, links }
}

impl Text {
    pub fn new(id: impl Into<gpui::ElementId>, spans: impl IntoIterator<Item = impl Into<Span>>) -> Self {
        Self {
            id: id.into(),
            spans: spans.into_iter().map(Into::into).collect(),
            paint: None,
            size: None,
            lines: 0,
            bold: false,
            selectable: false,
            grow: false,
            expands: true,
            on_link: None,
        }
    }

    pub fn plain(id: impl Into<gpui::ElementId>, text: impl Into<SharedString>) -> Self {
        Self::new(id, [Span::new(text)])
    }

    pub fn paint(mut self, paint: impl Into<Paint>) -> Self {
        self.paint = Some(paint.into());
        self
    }

    pub fn size(mut self, size: Size) -> Self {
        self.size = Some(size);
        self
    }

    pub fn lines(mut self, lines: usize) -> Self {
        self.lines = lines;
        self
    }

    pub fn bold(mut self, bold: bool) -> Self {
        self.bold = bold;
        self
    }

    pub fn selectable(mut self, selectable: bool) -> Self {
        self.selectable = selectable;
        self
    }

    pub fn grow(mut self, grow: bool) -> Self {
        self.grow = grow;
        self
    }

    pub fn expands(mut self, expands: bool) -> Self {
        self.expands = expands;
        self
    }

    pub fn on_link(mut self, open: impl Fn(SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.on_link = Some(Rc::new(open));
        self
    }
}

#[derive(Default)]
struct Folding {
    open: bool,
    cut: bool,
}

impl RenderOnce for Text {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Theme::of(cx);
        let bold = self.bold || (self.spans.iter().any(|span| span.bold) && self.spans.iter().all(|span| span.bold || span.text.is_empty()));
        let laid = if bold { lay(&self.spans.iter().map(|span| Span { bold: false, ..span.clone() }).collect::<Vec<_>>(), &theme) } else { lay(&self.spans, &theme) };
        let folding = window.use_keyed_state((self.id.clone(), "fold"), cx, |_, _| Folding::default());
        let (open, cut) = {
            let folding = folding.read(cx);
            (folding.open, folding.cut)
        };
        let limited = self.lines > 0 && !open;
        let several = self.lines > 1 && self.expands;
        let words = laid.text.clone();

        let single = self.lines == 1 && limited && !self.selectable && (self.on_link.is_none() || laid.links.is_empty());
        let written = if single {
            one_line::OneLine::new(words.clone(), laid.styles).into_any_element()
        } else if self.selectable {
            let needs_layout = (several && !open) || (self.on_link.is_some() && !laid.links.is_empty());
            if !needs_layout {
                SelectableText::new("words", words.clone()).highlights(laid.styles).selection_color(theme.colors.selection).in_paint_order().into_any_element()
            } else {
                let probe = StyledText::new(words.clone()).with_highlights(laid.styles.clone());
                let layout = probe.layout().clone();
                let selectable = SelectableText::new("words", words.clone()).highlights(laid.styles).selection_color(theme.colors.selection).in_paint_order();
                let mut holder = div().relative().child(div().absolute().inset_0().invisible().child(probe)).child(selectable);
                if let Some(open_link) = self.on_link.as_ref().filter(|_| !laid.links.is_empty()) {
                    let down = window.use_keyed_state((self.id.clone(), "link-down"), cx, |_, _| None::<Point<Pixels>>);
                    let down_press = down.clone();
                    let link_layout = layout.clone();
                    let links = laid.links.clone();
                    let open_link = Rc::clone(open_link);
                    holder = holder
                        .on_mouse_down(MouseButton::Left, move |event: &MouseDownEvent, _, cx| {
                            down_press.update(cx, |at, _| *at = Some(event.position));
                        })
                        .on_mouse_up(MouseButton::Left, move |event: &MouseUpEvent, window, cx| {
                            let start = down.update(cx, |at, _| at.take());
                            let stayed = start.is_some_and(|from| (event.position.x - from.x).abs().max((event.position.y - from.y).abs()) <= px(4.0));
                            if !stayed || TextSelection::has_selection(window, cx) {
                                return;
                            }
                            if let Ok(index) = link_layout.index_for_position(event.position)
                                && let Some((_, target)) = links.iter().find(|(range, _)| range.contains(&index))
                            {
                                open_link(target.clone(), window, cx);
                            }
                        });
                }
                if several && !open {
                    let folding = folding.downgrade();
                    let lines = self.lines;
                    let whole = words.clone();
                    holder = holder.child(
                        canvas(
                            move |_, _, cx| {
                                let shown = layout.len();
                                let over = shown != whole.len() || layout.text() != whole.as_ref() || layout.wrapped_text().lines().count() > lines;
                                cx.defer(move |cx| {
                                    let _ = folding.update(cx, |folding, cx| {
                                        if folding.cut != over {
                                            folding.cut = over;
                                            cx.notify();
                                        }
                                    });
                                });
                            },
                            |_, (), _, _| {},
                        )
                        .absolute()
                        .size_0(),
                    );
                }
                holder.into_any_element()
            }
        } else {
            let styled = StyledText::new(words.clone()).with_highlights(laid.styles);
            let layout = styled.layout().clone();
            let body = match (&self.on_link, laid.links.is_empty()) {
                (Some(open), false) => {
                    let (ranges, targets): (Vec<_>, Vec<_>) = laid.links.iter().cloned().unzip();
                    let open = Rc::clone(open);
                    InteractiveText::new("words", styled).on_click(ranges, move |at, window, cx| open(targets[at].clone(), window, cx)).into_any_element()
                }
                _ => styled.into_any_element(),
            };
            if several && !open {
                let folding = folding.downgrade();
                let lines = self.lines;
                let whole = words.clone();
                div()
                    .relative()
                    .child(body)
                    .child(
                        canvas(
                            move |_, _, cx| {
                                let shown = layout.len();
                                let over = shown != whole.len() || layout.text() != whole.as_ref() || layout.wrapped_text().lines().count() > lines;
                                cx.defer(move |cx| {
                                    let _ = folding.update(cx, |folding, cx| {
                                        if folding.cut != over {
                                            folding.cut = over;
                                            cx.notify();
                                        }
                                    });
                                });
                            },
                            |_, (), _, _| {},
                        )
                        .absolute()
                        .size_0(),
                    )
                    .into_any_element()
            } else {
                body
            }
        };

        let links = match &self.on_link {
            Some(open) if !laid.links.is_empty() => laid
                .links
                .into_iter()
                .enumerate()
                .map(|(at, (range, target))| {
                    let open = Rc::clone(open);
                    let label: SharedString = words[range].to_owned().into();
                    div()
                        .id(("link", at))
                        .role(Role::Link)
                        .aria_label(label.clone())
                        .focusable()
                        .tab_stop(lively(cx))
                        .absolute()
                        .top_full()
                        .left_0()
                        .max_w_full()
                        .size_0()
                        .overflow_hidden()
                        .focus_visible({
                            let colors = theme.colors;
                            move |style| style.w_auto().h_auto().px(unit(6.0)).rounded(unit(4.0)).bg(colors.popup).border_color(colors.focus)
                        })
                        .ring(&theme)
                        .child(label)
                        .on_activate(move |_, window, cx| open(target.clone(), window, cx))
                })
                .collect(),
            _ => Vec::new(),
        };

        let fold = (several && (cut || open)).then(|| {
            let folding = folding.clone();
            div()
                .id("fold")
                .role(Role::Button)
                .aria_label(if open { Word::Less } else { Word::More }.shared(theme.lang))
                .aria_expanded(open)
                .focusable()
                .tab_stop(lively(cx))
                .cursor_pointer()
                .self_start()
                .rounded(unit(4.0))
                .ring(&theme)
                .sized(&theme, Size::S)
                .text_color(theme.colors.accent)
                .child(if open { Word::Less } else { Word::More }.shared(theme.lang))
                .on_activate(move |_, _, cx| {
                    cx.stop_propagation();
                    folding.update(cx, |folding, cx| {
                        folding.open = !folding.open;
                        cx.notify();
                    });
                })
        });

        div()
            .id(self.id)
            .role(Role::Label)
            .aria_label(words)
            .relative()
            .min_w_0()
            .max_w_full()
            .flex()
            .flex_col()
            .when(self.grow, |made| made.flex_1())
            .when_some(self.size, |made, size| made.sized(&theme, size))
            .when_some(self.paint, |made, paint| made.text_color(theme.paint(paint)))
            .when(bold, |made| made.font_weight(FontWeight::SEMIBOLD))
            .child(
                div()
                    .min_w_0()
                    .max_w_full()
                    .when(limited, Cut::dotted)
                    .map(|made| match self.lines {
                        1 if limited => made.whitespace_nowrap(),
                        lines if limited => made.line_clamp(lines),
                        _ => made,
                    })
                    .child(written),
            )
            .children(links)
            .children(fold)
    }
}

#[cfg(test)]
mod tests;
