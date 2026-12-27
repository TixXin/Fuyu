use app_shell_core::{
    place::Rect,
    popup::{Anchor, Front, Spot},
};
use app_shell_native::{FrontKind, Pixels, Point, Spot as At, cursor, front, nearest, screens};

#[derive(Clone, Copy, Debug, Default)]
pub struct Looked {
    pub front: Front,
    pub window: Option<isize>,
    pub flyout: Option<Rect>,
}

pub fn look() -> Looked {
    let Some(seen) = front() else {
        return Looked::default();
    };
    let (kind, flyout) = match seen.kind {
        FrontKind::Plain => (Front::Plain, None),
        FrontKind::Flyout(area) => (Front::Flyout, Some(rect(area))),
        FrontKind::Renaming => (Front::Renaming, None),
    };
    Looked {
        front: kind,
        window: Some(seen.id),
        flyout,
    }
}

pub fn rect(area: Pixels) -> Rect {
    Rect::new(area.left, area.top, area.width(), area.height())
}

pub fn spot(anchor: Anchor, flyout: Option<Rect>) -> Option<Spot> {
    let pointer = cursor();
    let near = match anchor {
        Anchor::At(at) => {
            let (x, y) = app_shell_core::popup::desktop_point(at);
            Some(Point { x, y })
        }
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
