use app_shell_core::{
    open::linger::Bounds as Area,
    pages::nearby::{Near, near},
};
use gpui::{Bounds, Context, Pixels};

use super::{Face, Island};

#[derive(Default)]
pub(super) struct Nearby {
    arrows: Option<[Area; 2]>,
    now: Option<Near>,
}

fn area(bounds: &Bounds<Pixels>) -> Area {
    let side = |at: Pixels| f64::from(f32::from(at));
    Area {
        left: side(bounds.left()),
        top: side(bounds.top()),
        right: side(bounds.right()),
        bottom: side(bounds.bottom()),
    }
}

impl Island {
    pub(crate) fn panel_arrows(&mut self, drawn: &[Bounds<Pixels>]) {
        self.nearby.arrows = match drawn {
            [previous, next] => Some([area(previous), area(next)]),
            _ => None,
        };
    }

    pub(super) fn nears_arrow(&mut self, spot: Option<(f64, f64)>, cx: &mut Context<Self>) {
        let arrows = self.nearby.arrows.as_ref().filter(|_| self.is_open() && self.face == Face::Panel);
        let spot = spot.filter(|&(x, y)| self.covers((x as f32, y as f32)));
        let now = spot.zip(arrows).and_then(|(spot, arrows)| near(spot, arrows, self.nearby.now));
        if self.nearby.now != now {
            self.nearby.now = now;
            cx.notify();
        }
    }

    pub(super) fn near_arrow(&self) -> Option<Near> {
        let busy = self.resizing() || self.put.is_dragging() || self.popups.is_open() || self.files.is_over() || self.away.carrying;
        self.nearby.now.filter(|_| !busy)
    }

    pub(super) fn forget_arrows(&mut self) {
        self.nearby = Nearby::default();
    }
}
