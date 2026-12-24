use std::rc::Rc;

use gpui::{BorderStyle, Bounds, Div, Hsla, InteractiveElement, IntoElement, ParentElement, Role, SharedString, StatefulInteractiveElement, Styled, canvas, div, fill, outline, point, px, size};

use super::{geometry, words};
use crate::{
    control::Lettered,
    image_annotate::{Picture, Tool},
    theme::{Radius, Size, Theme, hex, unit},
    words::{Lang, Word},
};

pub(super) const LENS: (f32, f32) = (132.0, 212.0);
const CELLS: i32 = 15;
const CELL: f32 = 8.0;

pub(super) fn label(theme: &Theme) -> Div {
    div()
        .flex_none()
        .px(theme.space(Size::S))
        .py(theme.space(Size::Xs))
        .rounded(theme.radius(Radius::Small))
        .bg(theme.colors.popup)
        .border_1()
        .border_color(theme.colors.line)
        .text_color(theme.colors.text)
        .sized(theme, Size::S)
        .whitespace_nowrap()
}

pub(super) fn magnifier(theme: &Theme, picture: &Rc<[u32]>, at: (u32, u32), lines: Vec<String>) -> Div {
    let color = picture[(CELLS * CELLS / 2) as usize];
    let cells = Rc::clone(picture);
    let shade = Hsla { a: 0.6, ..theme.colors.shadow };
    let light = theme.colors.knob.opacity(0.9);
    let zoom = canvas(
        |_, _, _| {},
        move |bounds, (), window, _| {
            let side = bounds.size.width / CELLS as f32;
            let place = |column: i32, row: i32| Bounds::new(point(bounds.origin.x + side * column as f32, bounds.origin.y + side * row as f32), size(side, side));
            for (index, color) in cells.iter().enumerate() {
                let index = index as i32;
                window.paint_quad(fill(place(index % CELLS, index / CELLS), hex(*color)));
            }
            let middle = place(CELLS / 2, CELLS / 2);
            window.paint_quad(outline(middle.dilate(px(1.0)), shade, BorderStyle::Solid));
            window.paint_quad(outline(middle, light, BorderStyle::Solid));
        },
    )
    .size(unit(CELLS as f32 * CELL));
    label(theme)
        .w(unit(LENS.0))
        .flex()
        .flex_col()
        .items_center()
        .child(zoom)
        .child(div().flex().items_center().gap(theme.space(Size::Xs)).child(div().size(unit(10.0)).bg(hex(color)).border_1().border_color(theme.colors.line_strong)).child(format!("#{color:06X}")))
        .child(format!("{}, {}", at.0, at.1))
        .children(lines.into_iter().map(|line| div().text_color(theme.colors.dim).child(SharedString::from(line))))
}

pub(super) fn around(picture: &Picture, at: (u32, u32)) -> Rc<[u32]> {
    let half = CELLS / 2;
    (0..CELLS * CELLS).map(|index| picture.color_at(at.0 as i32 + index % CELLS - half, at.1 as i32 + index / CELLS - half).unwrap_or(0)).collect()
}

pub(super) fn measured(picture: &Picture, at: (u32, u32), from: Option<(u32, u32)>) -> Option<String> {
    match from {
        Some(from) => {
            let (across, down) = (at.0.abs_diff(from.0), at.1.abs_diff(from.1));
            Some(format!("{:.1} ({across} × {down})", (across as f32).hypot(down as f32)))
        }
        None => geometry::edges(picture, at.0, at.1).map(|edges| format!("{} × {}", edges.right - edges.left, edges.bottom - edges.top)),
    }
}

pub(super) fn card(theme: &Theme, lang: Lang, editing: bool, keyed: &[(String, SharedString)], tools: &[Tool]) -> impl IntoElement + use<> {
    let rows = words::rows(editing, lang)
        .into_iter()
        .filter(|(keys, _)| !keys.starts_with("R ") || !tools.is_empty())
        .map(|(keys, what)| (keys.to_owned(), SharedString::from(what)))
        .chain(keyed.iter().cloned());
    let title = Word::PickShortcuts.text(lang);
    label(theme)
        .id("pick-shortcuts")
        .role(Role::Group)
        .aria_label(title)
        .flex()
        .flex_col()
        .gap(theme.space(Size::Xs))
        .child(div().text_color(theme.colors.dim).child(title))
        .children(rows.map(|(keys, what)| div().flex().gap(theme.space(Size::M)).justify_between().child(what).child(div().text_color(theme.colors.dim).child(SharedString::from(keys)))))
}
