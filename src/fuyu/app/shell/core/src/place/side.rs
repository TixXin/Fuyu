use super::screens::Screen;
use super::state::Stage;
use super::types::{Edge, Position, Rect};

pub const EDGE_SNAP_DISTANCE: f64 = 16.0;

pub(crate) fn side_origin(
    edge: Edge,
    along: f64,
    work: Rect,
    stage_width: i32,
    island_height: f64,
) -> (i32, i32) {
    let x = if edge == Edge::Right {
        work.right() - stage_width
    } else {
        work.left
    };
    let highest = f64::from(work.top);
    let top = highest + along * f64::from(work.height) - island_height / 2.0;
    let lowest = (f64::from(work.bottom()) - island_height)
        .floor()
        .max(highest);
    (x, top.min(lowest).max(highest).round() as i32)
}

pub(crate) fn island_height(stage: &Stage, scale: f64) -> f64 {
    stage.base_size().1 * stage.active_scale() * scale
}

pub(crate) fn along_for(island_center: f64, work: Rect) -> f64 {
    if work.height <= 0 {
        return 0.5;
    }
    ((island_center - f64::from(work.top)) / f64::from(work.height)).clamp(0.0, 1.0)
}

pub fn is_outer(edge: Edge, own: Rect, frames: impl IntoIterator<Item = Rect>) -> bool {
    !frames.into_iter().any(|other| {
        let beside = other.top < own.bottom() && other.bottom() > own.top;
        let below = other.left < own.right() && other.right() > own.left;
        match edge {
            Edge::Left => beside && other.right() == own.left,
            Edge::Right => beside && other.left == own.right(),
            Edge::Bottom => below && other.top == own.bottom(),
            Edge::Top => below && other.bottom() == own.top,
        }
    })
}

pub(crate) fn is_outer_edge(edge: Edge, screen: &Screen, screens: &[Screen]) -> bool {
    is_outer(edge, screen.frame, screens.iter().map(|other| other.frame))
}

pub(crate) fn near_side(
    island_left: f64,
    island_width: f64,
    work: Rect,
    snap: f64,
) -> Option<Edge> {
    let to_left = island_left - f64::from(work.left);
    let to_right = f64::from(work.right()) - (island_left + island_width);
    match (to_left <= snap, to_right <= snap) {
        (true, true) => Some(if to_left <= to_right {
            Edge::Left
        } else {
            Edge::Right
        }),
        (true, false) => Some(Edge::Left),
        (false, true) => Some(Edge::Right),
        (false, false) => None,
    }
}

pub(crate) fn side_position(stage: &Stage, screen: &Screen, edge: Edge, along: f64) -> Position {
    let sided = Stage {
        attached_edge: Some(edge),
        ..*stage
    };
    let stage_width = (stage.window_width() * screen.scale).round() as i32;
    let (x, y) = side_origin(
        edge,
        along,
        screen.work,
        stage_width,
        island_height(&sided, screen.scale),
    );
    Position {
        edge: Some(edge),
        along: Some(along),
        screen: Some(screen.mark()),
        ..Position::at(x, y)
    }
}
