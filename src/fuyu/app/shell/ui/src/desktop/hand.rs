use app_shell_core::desktop::{
    GAP, SLOP,
    arrange::{cleared, landed},
    cards::Card,
    frame::Frame,
    ground::{Home, under},
    plan::{Spot, moving, on},
    resize::{Grip, resized},
};
use app_shell_native::Point;
use gpui::Context;

use super::{Desktop, host::DragGuard};
use crate::host::Standing;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Act {
    Move,
    Resize(Grip),
}

pub(super) struct Hold {
    pub(super) start: Spot,
    pub(super) now: Spot,
    pub(super) released: bool,
    act: Act,
    from: Point,
    plugin: String,
    widget: String,
    home: Home,
    frame: Frame,
    click_through: bool,
    standing: Option<Standing>,
    guard: DragGuard,
    moved: bool,
}

impl Hold {
    pub(super) fn current_card<'a>(&self, desktop: &'a Desktop) -> Option<&'a Card> {
        let card = desktop.grabbable(&self.start.id)?;
        (card.plugin == self.plugin
            && card.widget == self.widget
            && card.home == self.home
            && card.frame == self.frame
            && card.click_through == self.click_through
            && desktop.kind(&card.plugin, &card.widget).map(|kind| kind.standing) == self.standing)
            .then_some(card)
    }
}

impl Desktop {
    pub(super) fn carried(&self) -> Option<&str> {
        let hold = self.hold.as_ref().filter(|hold| hold.moved)?;
        Some(&hold.now.id)
    }

    fn grabbable(&self, id: &str) -> Option<&Card> {
        if !self.settings.on || self.settings.locked || !self.accepts_input(id) {
            return None;
        }
        self.window_of(id)?;
        let mut matching = self.cards.items.iter().filter(|card| card.id == id);
        let card = matching.next()?;
        (matching.next().is_none()
            && !id.trim().is_empty()
            && !card.plugin.trim().is_empty()
            && !card.widget.trim().is_empty()
            && card.frame.is_good())
            .then_some(card)
    }

    pub(super) fn grab(&mut self, id: &str, act: Act, cx: &mut Context<Self>) {
        let Some(card) = self.grabbable(id) else {
            return;
        };
        let spot = self.spots.iter().find(|spot| spot.id == id).cloned();
        let (Some(spot), Some(from)) = (spot, (self.eyes.cursor)()) else {
            return;
        };
        let standing = self.kind(&card.plugin, &card.widget).map(|kind| kind.standing);
        let Some(guard) = self.host.drag_guard(cx.entity_id(), &card.plugin, &card.widget, standing) else {
            return;
        };
        let hold = Hold {
            now: spot.clone(),
            released: false,
            act,
            from,
            start: spot,
            plugin: card.plugin.clone(),
            widget: card.widget.clone(),
            home: card.home.clone(),
            frame: card.frame,
            click_through: card.click_through,
            standing,
            guard,
            moved: false,
        };
        if self.hold.replace(hold).is_some_and(|previous| previous.moved) {
            self.sync(cx);
        }
        cx.notify();
    }

    pub(super) fn carry(&mut self, cx: &mut Context<Self>) {
        let Some(hold) = self.hold.as_mut().filter(|hold| !hold.released) else {
            return;
        };
        let Some(at) = (self.eyes.cursor)() else {
            self.hold = None;
            self.sync(cx);
            return;
        };
        let start = &self.grounds[hold.start.ground];
        let by = (
            f64::from(at.x - hold.from.x) / start.unit,
            f64::from(at.y - hold.from.y) / start.unit,
        );
        if by.0.hypot(by.1) < SLOP {
            if hold.moved {
                hold.moved = false;
                hold.now.clone_from(&hold.start);
                self.sync(cx);
            }
            return;
        }
        let frame = hold.start.frame;
        let (ground, frame) = match hold.act {
            Act::Resize(grip) => (hold.start.ground, resized(frame, grip, by, start.canvas())),
            Act::Move => {
                let Some(ground) = under(&self.grounds, at.x, at.y) else {
                    self.hold = None;
                    self.sync(cx);
                    return;
                };
                let Some(card) = self.cards.get(&hold.now.id) else {
                    return;
                };
                let canvas = self.grounds[ground].canvas();
                let from = start.point(hold.from.x, hold.from.y);
                let here = self.grounds[ground].point(at.x, at.y);
                let wanted = card.frame.at(
                    here.0 - (from.0 - frame.left),
                    here.1 - (from.1 - frame.top),
                );
                let others = on(&self.spots, ground, Some(&hold.now.id));
                (ground, moving(wanted, &others, canvas))
            }
        };
        if hold.moved && (hold.now.ground, hold.now.frame) == (ground, frame) {
            return;
        }
        hold.moved = true;
        (hold.now.ground, hold.now.frame) = (ground, frame);
        self.sync(cx);
    }

    fn dropped_frame(&self, hold: &Hold) -> Option<Frame> {
        if hold.now == hold.start {
            return None;
        }
        let card = hold.current_card(self)?;
        let others = on(&self.spots, hold.now.ground, Some(&hold.now.id));
        let canvas = self.grounds.get(hold.now.ground)?.canvas();
        let shown = match hold.act {
            Act::Move => landed(hold.now.frame, &others, canvas),
            Act::Resize(_) => cleared(hold.now.frame, &others, canvas, GAP),
        }?;
        if hold.start.ground == hold.now.ground && hold.start.frame == shown {
            return None;
        }
        let mut saved = card.frame.at(shown.left, shown.top);
        if let Act::Resize(grip) = hold.act {
            if grip.across.is_some() {
                saved.width = shown.width;
            }
            if grip.down.is_some() {
                saved.height = shown.height;
            }
        }
        Some(saved)
    }

    pub(super) fn drop_it(&mut self, cx: &mut Context<Self>) {
        let Some(mut hold) = self.hold.take().filter(|hold| hold.moved) else {
            return;
        };
        if self.awaiting_desks {
            hold.released = true;
            self.hold = Some(hold);
            return;
        }
        let mut has_changed = false;
        if let Some(frame) = self.dropped_frame(&hold) {
            let id = &hold.start.id;
            let home = self.grounds[hold.now.ground].home();
            (hold.guard)(id, (hold.home, hold.frame), (home.clone(), frame), &mut || {
                has_changed = self.cards.put(id, home.clone(), frame);
                has_changed
            });
        }
        if has_changed {
            self.changed(cx);
        } else {
            self.sync(cx);
        }
    }
}
