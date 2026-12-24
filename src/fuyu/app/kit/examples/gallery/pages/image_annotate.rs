use app_kit::image_annotate::{Dot, Extra, Fill, ImageAnnotate, Level, Mark, Picture, Setup, Span, Style, Tool};
use gpui::{App, AppContext, Entity, ParentElement, Styled, Window, div, px};

use super::{State, say, state};

const WIDE: u32 = 640;
const TALL: u32 = 360;

fn sample() -> Picture {
    let rgba = (0..TALL)
        .flat_map(|y| {
            (0..WIDE).flat_map(move |x| {
                let line = (y / 24) % 2 == 1 && y % 24 > 6 && x > 32 && x < WIDE - 96 && (x / 11 + y / 24) % 5 != 0 && (x + y) % 7 > 2;
                if line { [40, 44, 52, 255] } else { [236 - (y / 6) as u8, 240 - (x / 16) as u8, 248, 255] }
            })
        })
        .collect();
    Picture::new(WIDE, TALL, rgba).expect("a picture")
}

fn drawn(tool: Tool, level: Level, fill: Fill, color: u32, from: (f32, f32), to: (f32, f32)) -> Option<Mark> {
    let style = Style { color, level, fill, boxed: false };
    let mut mark = Mark::start(tool, Dot::new(from.0, from.1), style, 1.0, &[])?;
    mark.extend(Dot::new(to.0, to.1), false);
    Some(mark)
}

fn marks(words: &str) -> Vec<Mark> {
    let red = Style::default();
    let mut marks: Vec<Mark> = [
        drawn(Tool::Rect, Level::Medium, Fill::None, red.color, (24.0, 24.0), (220.0, 76.0)),
        drawn(Tool::Ellipse, Level::Medium, Fill::Soft, 0x34C759, (250.0, 20.0), (350.0, 84.0)),
        drawn(Tool::Arrow, Level::Thick, Fill::None, 0x0A84FF, (470.0, 40.0), (370.0, 100.0)),
        drawn(Tool::Line, Level::Thin, Fill::None, 0xAF52DE, (490.0, 36.0), (610.0, 90.0)),
        drawn(Tool::Highlighter, Level::Medium, Fill::None, 0xFFCC00, (40.0, 110.0), (330.0, 110.0)),
        drawn(Tool::Mosaic, Level::Medium, Fill::None, red.color, (32.0, 140.0), (250.0, 172.0)),
        drawn(Tool::Blur, Level::Medium, Fill::None, red.color, (32.0, 194.0), (250.0, 216.0)),
        drawn(Tool::Magnify, Level::Medium, Fill::None, 0xFF9500, (400.0, 120.0), (600.0, 240.0)),
        drawn(Tool::Pen, Level::Medium, Fill::None, red.color, (40.0, 330.0), (130.0, 300.0)),
    ]
    .into_iter()
    .flatten()
    .collect();
    marks.push(Mark::text(Dot::new(280.0, 190.0), words, Style { boxed: true, color: 0x000000, ..red }, 1.0));
    marks.push(Mark::redaction(Span { x: 32.0, y: 236.0, width: 220.0, height: 20.0 }));
    for at in [(300.0, 290.0), (340.0, 290.0)] {
        if let Some(number) = Mark::start(Tool::Number, Dot::new(at.0, at.1), red, 1.0, &marks) {
            marks.push(number);
        }
    }
    marks
}

fn made(marks: Vec<Mark>, extra: Vec<Extra>, window: &mut Window, cx: &mut App) -> Entity<ImageAnnotate> {
    let setup = Setup { marks, extra, scale: 1.0, ..Setup::default() };
    cx.new(|cx| ImageAnnotate::new(sample(), setup, window, cx))
}

pub fn states(window: &mut Window, cx: &mut App) -> Vec<State> {
    let words = say(cx, "这里是重点\n第二行", "Look here\nsecond line");
    let copy = Extra::new("copy", "copy", say(cx, "复制", "Copy"));
    let empty = made(Vec::new(), Vec::new(), window, cx);
    let full = made(marks(&words), vec![copy], window, cx);
    let spot: Vec<Mark> = drawn(Tool::Spotlight, Level::Medium, Fill::None, 0, (120.0, 80.0), (420.0, 250.0)).into_iter().collect();
    let lit = made(spot, Vec::new(), window, cx);
    vec![
        state("every mark", move |_, _| div().w_full().h(px(360.0)).child(full.clone())),
        state("spotlight", move |_, _| div().w_full().h(px(300.0)).child(lit.clone())),
        state("nothing drawn", move |_, _| div().w_full().h(px(300.0)).child(empty.clone())),
    ]
}
