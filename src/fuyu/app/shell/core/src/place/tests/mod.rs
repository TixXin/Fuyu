mod card;
mod drag;
mod drop;
mod edges;
mod fit;
mod follow;
mod grab;
mod guard;
mod hit;
mod island_screen;
mod notch;
mod placement;
mod pointer;
mod resize;
mod saved;
mod screens;
mod side;
mod size;
mod slide;
mod state;
mod taskbar;
mod tuck;
mod watch;

use super::{Area, CornerShape, Mode, Rect, Stage, hit::RoundedArea};

const WORK: Rect = Rect::new(0, 0, 1920, 1040);

fn stage(mode: Mode, scale: f64, expanded_height: f64) -> Stage {
    Stage {
        mode,
        collapsed_scale: scale,
        expanded_scale: scale,
        expanded_height,
        ..Stage::default()
    }
}

fn rounded(area: Area, bottom_radius: f64, top_radius: f64, shape: CornerShape) -> RoundedArea {
    RoundedArea {
        area,
        bottom_radius,
        top_radius,
        shape,
    }
}
