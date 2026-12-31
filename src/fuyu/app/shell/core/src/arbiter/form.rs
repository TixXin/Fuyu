use super::{attention::Cause, banner::Banner, notices::{Mode, Notices}};
use crate::bar::closed::{ClosedBar, Content};

pub const STILL_MS: f64 = 2_000.0;
pub const LONGEST_WAIT_MS: f64 = 20_000.0;
pub const LOOK_AGAIN_MS: f64 = 250.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    pub content: Content,
    pub upright: bool,
    pub flips: bool,
}

pub fn mode_of(settings: &Notices, banner: &Banner, place: Place) -> Mode {
    let chosen = settings.route(&banner.plugin, &banner.id).mode;
    let wanted = chosen.unwrap_or(settings.mode);
    let fits = |mode| match mode {
        Mode::Peek if place.upright => Mode::Banner,
        Mode::Flip if !place.flips && place.upright => Mode::Banner,
        Mode::Flip if !place.flips => Mode::Peek,
        Mode::Line if place.content == Content::Fixed => Mode::Glance,
        mode => mode,
    };
    if banner.stays() || banner.sealed || banner.cause == Cause::NeedsAnswer {
        return fits(if chosen == Some(Mode::Peek) { Mode::Peek } else { Mode::Banner });
    }
    if banner.has_view && matches!(wanted, Mode::Line | Mode::Panel) {
        return Mode::Banner;
    }
    if banner.cause == Cause::Timer {
        return fits(if matches!(wanted, Mode::Peek | Mode::Flip | Mode::Glance) { Mode::Peek } else { Mode::Banner });
    }
    fits(wanted)
}

pub fn can_wait(settings: &Notices, banner: &Banner) -> bool {
    settings.waits
        && !banner.stays()
        && !banner.sealed
        && matches!(banner.cause, Cause::Plugin | Cause::Source(_))
}

pub fn keeps_waiting(idle_ms: Option<f64>, held_ms: f64) -> bool {
    held_ms < LONGEST_WAIT_MS && idle_ms.is_some_and(|idle| idle < STILL_MS)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preset {
    Quiet,
    Balanced,
    Timely,
}

impl Preset {
    pub const ALL: [Self; 3] = [Self::Quiet, Self::Balanced, Self::Timely];

    pub fn content(self) -> Content {
        match self {
            Self::Quiet => Content::Fixed,
            Self::Balanced => Content::Borrow,
            Self::Timely => Content::Auto,
        }
    }

    pub fn mode(self) -> Mode {
        match self {
            Self::Quiet => Mode::Glance,
            Self::Balanced => Mode::Peek,
            Self::Timely => Mode::Panel,
        }
    }

    pub fn waits(self) -> bool {
        self != Self::Timely
    }

    pub fn matches(self, closed: &ClosedBar, notices: &Notices) -> bool {
        closed.content == self.content()
            && notices.mode == self.mode()
            && notices.waits == self.waits()
            && notices.missed
    }

    pub fn of(closed: &ClosedBar, notices: &Notices) -> Option<Self> {
        Self::ALL.into_iter().find(|preset| preset.matches(closed, notices))
    }

    pub fn wear(self, closed: &mut ClosedBar, notices: &mut Notices) {
        closed.content = self.content();
        notices.mode = self.mode();
        notices.form = None;
        notices.waits = self.waits();
        notices.missed = true;
    }
}
