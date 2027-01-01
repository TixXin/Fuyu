use std::ops::Range;

use gpui::{
    App, AvailableSpace, Bounds, Element, ElementId, GlobalElementId, HighlightStyle, InspectorElementId, LayoutId, Pixels,
    ShapedLine, SharedString, Style, TextAlign, TextRun, TextStyle, Window, point, px, size,
};

use crate::control::DOTS;

const SLACK: Pixels = px(0.5);

pub(crate) struct OneLine {
    text: SharedString,
    styles: Vec<(Range<usize>, HighlightStyle)>,
}

pub(crate) struct Shaped {
    whole: ShapedLine,
    runs: Vec<TextRun>,
    font_size: Pixels,
    height: Pixels,
    align: TextAlign,
}

impl OneLine {
    pub fn new(text: SharedString, styles: Vec<(Range<usize>, HighlightStyle)>) -> Self {
        let text = if text.contains(['\n', '\r']) { text.replace(['\n', '\r'], " ").into() } else { text };
        Self { text, styles }
    }

    fn runs(&self, style: &TextStyle) -> Vec<TextRun> {
        let mut runs = Vec::with_capacity(self.styles.len() * 2 + 1);
        let mut at = 0;
        for (range, own) in &self.styles {
            if at < range.start {
                runs.push(style.to_run(range.start - at));
            }
            runs.push(style.clone().highlight(*own).to_run(range.len()));
            at = range.end;
        }
        if at < self.text.len() {
            runs.push(style.to_run(self.text.len() - at));
        }
        runs
    }
}

fn shortened(runs: &[TextRun], end: usize) -> Vec<TextRun> {
    let mut kept: Vec<TextRun> = Vec::with_capacity(runs.len());
    let mut left = end;
    for run in runs {
        if left == 0 && !kept.is_empty() {
            break;
        }
        kept.push(TextRun { len: run.len.min(left), ..run.clone() });
        left -= run.len.min(left);
    }
    if let Some(last) = kept.last_mut() {
        last.len += DOTS.len();
    }
    kept
}

pub(crate) fn cut_to(text: &str, width: Pixels, whole: &ShapedLine, runs: &[TextRun], font_size: Pixels, window: &Window) -> ShapedLine {
    let shape = |end: usize| {
        let end = text[..end].trim_end().len();
        (end, window.text_system().shape_line(format!("{}{DOTS}", &text[..end]).into(), font_size, &shortened(runs, end), None))
    };
    let (_, dots) = shape(0);
    let mut end = whole.index_for_x((width - dots.width()).max(px(0.0))).unwrap_or(text.len());
    loop {
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        let (kept, line) = shape(end);
        if kept == 0 || line.width() <= width + SLACK {
            return line;
        }
        end = text[..kept].char_indices().next_back().map_or(0, |(at, _)| at);
    }
}

impl Element for OneLine {
    type RequestLayoutState = Shaped;
    type PrepaintState = ShapedLine;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, window: &mut Window, _: &mut App) -> (LayoutId, Shaped) {
        let style = window.text_style();
        let font_size = style.font_size.to_pixels(window.rem_size());
        let height = window.pixel_snap(style.line_height.to_pixels(font_size.into(), window.rem_size()));
        let runs = self.runs(&style);
        let whole = window.text_system().shape_line(self.text.clone(), font_size, &runs, None);
        let wide = whole.width().ceil();
        let layout = window.request_measured_layout(Style::default(), move |known, room, _, _| {
            let width = known.width.unwrap_or(match room.width {
                AvailableSpace::Definite(room) => wide.min(room),
                _ => wide,
            });
            size(width, height)
        });
        (layout, Shaped { whole, runs, font_size, height, align: style.text_align })
    }

    fn prepaint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, bounds: Bounds<Pixels>, shaped: &mut Shaped, window: &mut Window, _: &mut App) -> ShapedLine {
        if shaped.whole.width() <= bounds.size.width + SLACK {
            return shaped.whole.clone();
        }
        cut_to(&self.text, bounds.size.width, &shaped.whole, &shaped.runs, shaped.font_size, window)
    }

    fn paint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, bounds: Bounds<Pixels>, shaped: &mut Shaped, line: &mut ShapedLine, window: &mut Window, cx: &mut App) {
        let spare = (bounds.size.width - line.width()).max(px(0.0));
        let left = match shaped.align {
            TextAlign::Left => px(0.0),
            TextAlign::Center => spare / 2.0,
            TextAlign::Right => spare,
        };
        let origin = point(bounds.left() + left, bounds.top());
        let _ = line.paint_background(origin, shaped.height, TextAlign::Left, None, window, cx);
        let _ = line.paint(origin, shaped.height, TextAlign::Left, None, window, cx);
    }
}
