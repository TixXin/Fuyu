use app_shell_core::{
    place::Rect,
    popup::{Anchor, Front, Spot},
};
use app_shell_native::{Pixels, Point, Spot as At, cursor, nearest, screens};

#[derive(Clone, Copy, Debug, Default)]
pub struct Looked {
    pub front: Front,
    pub window: Option<isize>,
    pub flyout: Option<Rect>,
}

pub fn look() -> Looked {
    Looked::default()
}

pub fn rect(area: Pixels) -> Rect {
    Rect::new(area.left, area.top, area.width(), area.height())
}

pub fn spot(anchor: Anchor, flyout: Option<Rect>) -> Option<Spot> {
    let pointer = cursor();
    let near = match anchor {
        Anchor::At((x, y)) => Some(Point { x, y }),
        Anchor::Pointer | Anchor::Center => pointer,
    };
    let screens = screens();
    let screen = match near {
        Some(at) => nearest(&screens, At::At(at)),
        None => screens.iter().find(|screen| screen.primary),
    };
    screen.map(|screen| Spot {
        work: rect(screen.work),
        scale: f64::from(screen.scale),
        pointer: pointer.map(|at| (at.x, at.y)),
        flyout,
    })
}
