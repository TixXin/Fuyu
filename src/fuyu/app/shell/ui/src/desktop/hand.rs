use app_shell_core::desktop::{
    GAP, SLOP,
    arrange::{carried, cleared, landed},
    frame::Frame,
    ground::under,
    plan::{Spot, on},
    resize::{Grip, resized},
};
use app_shell_native::Point;
use gpui::Context;

use super::Desktop;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Act {
    Move,
    Resize(Grip),
}

pub(super) struct Hold {
    pub(super) now: Spot,
    act: Act,
    from: Point,
    start: Spot,
    moved: bool,
}

impl Desktop {
    pub(super) fn carried(&self) -> Option<&str> {
        let hold = self.hold.as_ref().filter(|hold| hold.moved)?;
        Some(&hold.now.id)
    }

    pub(super) fn grab(&mut self, id: &str, act: Act, cx: &mut Context<Self>) {
        if self.settings.locked || !self.accepts_input(id) {
            return;
        }
        let spot = self.spots.iter().find(|spot| spot.id == id).cloned();
        let (Some(spot), Some(from)) = (spot, (self.eyes.cursor)()) else {
            return;
        };
        self.hold = Some(Hold {
            now: spot.clone(),
            act,
            from,
            start: spot,
            moved: false,
        });
        cx.notify();
    }

    pub(super) fn carry(&mut self, cx: &mut Context<Self>) {
        let (Some(hold), Some(at)) = (&self.hold, (self.eyes.cursor)()) else {
            return;
        };
        let start = &self.grounds[hold.start.ground];
        let by = (
            f64::from(at.x - hold.from.x) / start.unit,
            f64::from(at.y - hold.from.y) / start.unit,
        );
        if !hold.moved && by.0.hypot(by.1) < SLOP {
            return;
        }
        let frame = hold.start.frame;
        let (ground, frame) = match hold.act {
            Act::Resize(grip) => (hold.start.ground, resized(frame, grip, by, start.canvas())),
            Act::Move => {
                let ground = under(&self.grounds, at.x, at.y).unwrap_or(hold.start.ground);
                let from = start.point(hold.from.x, hold.from.y);
                let here = self.grounds[ground].point(at.x, at.y);
                let raw = frame.at(
                    here.0 - (from.0 - frame.left),
                    here.1 - (from.1 - frame.top),
                );
                let others = on(&self.spots, ground, Some(&hold.now.id));
                let canvas = self.grounds[ground].canvas();
                (ground, carried(raw, &others, canvas))
            }
        };
        let Some(hold) = &mut self.hold else { return };
        if hold.moved && (hold.now.ground, hold.now.frame) == (ground, frame) {
            return;
        }
        hold.moved = true;
        (hold.now.ground, hold.now.frame) = (ground, frame);
        self.sync(cx);
    }

    fn rests(&self, hold: &Hold) -> Option<Frame> {
        let others = on(&self.spots, hold.now.ground, Some(&hold.now.id));
        let canvas = self.grounds.get(hold.now.ground)?.canvas();
        match hold.act {
            Act::Move => landed(hold.now.frame, &others, canvas),
            Act::Resize(_) => cleared(hold.now.frame, &others, canvas, GAP),
        }
    }

    pub(super) fn drop_it(&mut self, cx: &mut Context<Self>) {
        let Some(hold) = self.hold.take().filter(|hold| hold.moved) else {
            return;
        };
        let has_changed = self.rests(&hold).is_some_and(|frame| {
            let home = self.grounds[hold.now.ground].home();
            self.cards.put(&hold.now.id, home, frame)
        });
        if has_changed {
            self.changed(cx);
        } else {
            self.sync(cx);
        }
    }
}
