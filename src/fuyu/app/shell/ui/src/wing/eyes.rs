use std::rc::Rc;

use app_shell_core::place::Rect;
use app_shell_native::{Pixels, cursor, screens};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ground {
    pub frame: Rect,
    pub work: Rect,
    pub scale: f64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Seen {
    pub pointer: Option<(i32, i32)>,
    pub screens: Vec<Ground>,
    pub primary: usize,
}

pub type Eyes = Rc<dyn Fn() -> Seen>;

fn rect(area: Pixels) -> Rect {
    Rect::new(area.left, area.top, area.width(), area.height())
}

pub fn system() -> Eyes {
    Rc::new(|| {
        let screens = screens();
        let primary = screens.iter().position(|screen| screen.primary);
        Seen {
            pointer: cursor().map(|at| (at.x, at.y)),
            primary: primary.unwrap_or_default(),
            screens: screens
                .iter()
                .map(|screen| Ground {
                    frame: rect(screen.area),
                    work: rect(screen.work),
                    scale: f64::from(screen.scale),
                })
                .collect(),
        }
    })
}
