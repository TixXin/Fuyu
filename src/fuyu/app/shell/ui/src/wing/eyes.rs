use std::rc::Rc;

use app_shell_core::{
    place::Rect,
    wing::{WingEdge, screen_for},
};
use app_shell_native::{Pixels, cursor, left_button_down, screens};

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

pub(super) enum Source {
    System,
    Given(Eyes),
}

impl Source {
    pub fn button_down(&self) -> bool {
        matches!(self, Self::System) && left_button_down()
    }

    pub fn pointer(&self) -> Option<(i32, i32)> {
        match self {
            Self::System => cursor().map(|at| (at.x, at.y)),
            Self::Given(eyes) => eyes().pointer,
        }
    }

    pub fn ground(&self, edge: WingEdge) -> Option<Ground> {
        let seen = match self {
            Self::Given(eyes) => eyes(),
            Self::System => {
                let screens = screens();
                Seen {
                    pointer: None,
                    primary: screens.iter().position(|screen| screen.primary).unwrap_or_default(),
                    screens: screens
                        .iter()
                        .map(|screen| Ground {
                            frame: rect(screen.area),
                            work: rect(screen.work),
                            scale: f64::from(screen.scale),
                        })
                        .collect(),
                }
            }
        };
        let frames: Vec<_> = seen.screens.iter().map(|screen| screen.frame).collect();
        let mut ground = seen.screens[screen_for(edge, seen.primary, &frames)?];
        ground.scale = ground.scale.max(0.1);
        ground.work.is_usable().then_some(ground)
    }
}
