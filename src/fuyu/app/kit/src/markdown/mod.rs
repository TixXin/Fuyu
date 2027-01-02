mod tail;

use std::{ops::Range, sync::Arc};

use gpui::{App, AppContext, ElementId, Entity, FontWeight, HighlightStyle, ImageCacheError, ImageSource, InteractiveElement, IntoElement, ParentElement, RenderOnce, Role, SharedString, StatefulInteractiveElement, StyleRefinement, Styled, WeakEntity, Window, div, prelude::FluentBuilder};
use gpui_base::text::{CodeBlock, TextView, TextViewState, TextViewStyle};

use crate::{code::{copy_button, fold, highlights}, control::{Choose, Lettered}, image::{Got, Seen, Wanted, picture}, theme::{Palette, Radius, Size, Theme, unit}};

use tail::{mended, settled};

const LARGEST: f32 = 1024.0;
const SAFE: [&str; 3] = ["http://", "https://", "mailto:"];

type Painter = Arc<dyn Fn(&CodeBlock) -> Vec<(Range<usize>, HighlightStyle)> + Send + Sync>;

#[derive(IntoElement)]
pub struct Markdown {
    id: ElementId,
    source: SharedString,
    lines: usize,
    writing: bool,
    size: Size,
    on_link: Option<Choose<SharedString>>,
}

struct Shown {
    done: Entity<TextViewState>,
    tail: Entity<TextViewState>,
    given: (SharedString, bool, bool),
    settled: bool,
    open: bool,
    pictures: Entity<Seen>,
    painter: Option<(Palette, Painter)>,
    on_link: Option<Choose<SharedString>>,
}

impl Markdown {
    pub fn new(id: impl Into<ElementId>, source: impl Into<SharedString>) -> Self {
        Self { id: id.into(), source: source.into(), lines: 0, writing: false, size: Size::M, on_link: None }
    }

    pub fn lines(mut self, lines: usize) -> Self {
        self.lines = lines;
        self
    }

    pub fn writing(mut self, writing: bool) -> Self {
        self.writing = writing;
        self
    }

    pub fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }

    pub fn on_link(mut self, open: impl Fn(SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.on_link = Some(std::rc::Rc::new(open));
        self
    }
}

fn is_safe(link: &str) -> bool {
    let link = link.trim_start().to_ascii_lowercase();
    SAFE.iter().any(|kind| link.starts_with(kind))
}

impl Shown {
    fn new(cx: &mut gpui::Context<Self>) -> Self {
        let done = cx.new(|cx| TextViewState::markdown("", cx));
        let tail = cx.new(|cx| TextViewState::markdown("", cx));
        for view in [&done, &tail] {
            cx.observe(view, |_, _, cx| cx.notify()).detach();
        }
        let pictures = cx.new(Seen::new);
        cx.observe(&pictures, |_, _, cx| cx.notify()).detach();
        Self { done, tail, given: (SharedString::default(), false, false), settled: false, open: false, pictures, painter: None, on_link: None }
    }

    fn take(&mut self, source: &SharedString, writing: bool, limited: bool, cx: &mut gpui::Context<Self>) {
        let same = self.given.0.len() == source.len() && (self.given.0.as_ptr() == source.as_ptr() || self.given.0 == *source);
        if same && (self.given.1, self.given.2) == (writing, limited) {
            return;
        }
        let growing = writing && !self.given.0.is_empty() && source.starts_with(self.given.0.as_ref());
        if !same && !growing && !self.given.0.is_empty() {
            self.pictures.update(cx, |seen, cx| seen.reset(cx));
        }
        self.given = (source.clone(), writing, limited);
        let (done, tail) = match (writing, limited) {
            (true, false) => {
                let split = settled(source);
                (source[..split].into(), mended(&source[split..]))
            }
            (true, true) => (mended(source), "".into()),
            _ => (source.as_ref().into(), "".into()),
        };
        self.settled = !done.is_empty();
        self.done.update(cx, |view, cx| view.set_text(&done, cx));
        self.tail.update(cx, |view, cx| view.set_text(&tail, cx));
    }

    fn painter(&mut self, colors: Palette) -> Painter {
        if let Some((_, painter)) = self.painter.as_ref().filter(|(made, _)| *made == colors) {
            return Arc::clone(painter);
        }
        let painter: Painter = Arc::new(move |block| highlights(&block.code(), &block.lang().unwrap_or_default(), &colors));
        self.painter = Some((colors, Arc::clone(&painter)));
        painter
    }
}

fn look(theme: &Theme, size: Size) -> TextViewStyle {
    let colors = theme.colors;
    let mono = theme.mono.clone();
    let heads: Vec<_> = [Size::L, Size::L, Size::M].iter().map(|size| (theme.text_size(*size), theme.line_height(*size))).collect();
    let small = (theme.text_size(Size::S), theme.line_height(Size::S));
    let round = theme.radius(Radius::Medium);
    let gap = theme.space(if size == Size::S { Size::S } else { Size::M });
    let mut inline = StyleRefinement::default().font_family(mono.clone()).rounded(unit(4.0)).bg(colors.hover);
    inline = inline.px(unit(3.0));
    TextViewStyle::default()
        .with_foreground(colors.text)
        .with_muted_foreground(colors.dim)
        .with_link(colors.accent)
        .with_selection(colors.selection)
        .with_code_background(colors.sunken)
        .with_border(colors.line)
        .with_paragraph_gap(gap)
        .with_heading(move |level| {
            let (letters, line) = heads[usize::from(level.clamp(1, 3)) - 1];
            StyleRefinement::default().text_size(letters).line_height(line).font_weight(FontWeight::SEMIBOLD)
        })
        .with_code_block(StyleRefinement::default().font_family(mono).text_size(small.0).line_height(small.1).rounded(round).border_0().px(theme.space(Size::L)).py(theme.space(Size::M)))
        .with_inline_code_style(inline)
        .with_table(StyleRefinement::default().bg(gpui::transparent_black()).rounded(round))
        .with_dark(theme.look == crate::Look::Dark)
}

fn dressed(view: &Entity<TextViewState>, style: &TextViewStyle, painter: &Painter, shown: &WeakEntity<Shown>) -> TextView {
    let (opens, pictures) = (shown.clone(), shown.clone());
    TextView::new(view)
        .style(style.clone())
        .markdown_raw_html(false)
        .shared_code_block_highlighter(Arc::clone(painter))
        .code_block_actions(|block, window, cx| copy_button("copy", block.code(), window, cx))
        .link(|link, _| is_safe(&link.url).then(|| link.clone()))
        .on_link_click(move |link, _, window, cx| {
            let open = opens.upgrade().and_then(|shown| shown.read(cx).on_link.clone());
            if let Some(open) = open.filter(|_| is_safe(link)) {
                open(link.clone(), window, cx);
            }
        })
        .image_source(move |address| {
            let (key, shown) = (SharedString::from(address.to_string()), pictures.clone());
            ImageSource::Custom(Arc::new(move |_, cx| {
                let seen = shown.upgrade()?.read(cx).pictures.clone();
                let token = seen.read(cx).token.clone();
                match picture(&Wanted::within(key.clone(), LARGEST), &token, seen.entity_id(), cx) {
                    Got::Coming => None,
                    Got::Here(shown) => Some(Ok(shown.image)),
                    Got::Failed(trouble) => Some(Err(ImageCacheError::Asset(trouble.word().text(crate::Lang::En).into()))),
                }
            }))
        })
}

impl RenderOnce for Markdown {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Theme::of(cx);
        let state = window.use_keyed_state((self.id.clone(), "markdown"), cx, |_, cx| Shown::new(cx));
        let limited = self.lines > 0;
        let painter = state.update(cx, |state, cx| {
            state.take(&self.source, self.writing, limited, cx);
            state.on_link = self.on_link;
            state.painter(theme.colors)
        });
        let (done, tail, open) = {
            let state = state.read(cx);
            (state.done.clone(), (self.writing && !limited).then(|| state.tail.clone()), state.open)
        };
        let style = look(&theme, self.size);
        let weak = state.downgrade();
        let foldable = limited && (open || done.read(cx).is_clamped());
        let toggle = foldable.then(|| {
            let state = state.clone();
            fold("fold", open, 0, &theme).on_press(move |_, cx| {
                state.update(cx, |state, cx| {
                    state.open = !state.open;
                    cx.notify();
                });
            })
        });
        let settled = state.read(cx).settled;
        div()
            .id(self.id)
            .role(Role::Group)
            .w_full()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(style.paragraph_gap())
            .sized(&theme, self.size)
            .when(settled || tail.is_none(), |made| made.child(dressed(&done, &style, &painter, &weak).when(limited && !open, |view| view.max_lines(self.lines))))
            .when_some(tail, |made, tail| made.child(dressed(&tail, &style, &painter, &weak)))
            .when_some(toggle, |made, toggle| made.child(div().flex().ml(unit(-6.0)).child(toggle)))
    }
}

#[cfg(test)]
mod tests;
