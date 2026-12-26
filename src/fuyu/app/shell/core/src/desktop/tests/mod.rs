mod arrange;
mod cards;
mod fit;
mod ground;
mod new_card;
mod old;
mod resize;
mod workarea;

use super::{
    frame::{Canvas, Frame},
    ground::Ground,
};
use crate::place::Rect;

const CANVAS: Canvas = Canvas {
    width: 1280.0,
    height: 800.0,
};

fn frame(left: f64, top: f64, width: f64, height: f64) -> Frame {
    Frame::new(left, top, width, height)
}

fn screen(id: &str, area: Rect, unit: f64, primary: bool) -> Ground {
    let taskbar = (48.0 * unit) as i32;
    let work = Rect::new(area.left, area.top, area.width, area.height - taskbar);
    Ground {
        id: id.to_owned(),
        area,
        work,
        unit,
        primary,
    }
}

fn two() -> [Ground; 2] {
    [
        screen("left", Rect::new(-1920, 0, 1920, 1080), 1.0, false),
        screen("main", Rect::new(0, 0, 3840, 2160), 1.5, true),
    ]
}
