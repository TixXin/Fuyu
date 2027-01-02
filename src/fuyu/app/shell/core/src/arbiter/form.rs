use super::{attention::Cause, banner::Banner, lane::Lane, notices::{Mode, Notices}};
use crate::bar::closed::{ClosedBar, Content};

pub const STILL_MS: f64 = 2_000.0;
pub const LONGEST_WAIT_MS: f64 = 20_000.0;
pub const LOOK_AGAIN_MS: f64 = 250.0;
pub const AWAY_MS: f64 = 600_000.0;
pub const BRIEF_MS: f64 = 8_000.0;
pub const BRIEF_LINES: usize = 5;
pub const TAGS_MOST: usize = 4;
pub const JELLY_SECONDS: u8 = 8;
pub const DROP_MS: f64 = 8_000.0;
pub const DROP_HELD_MS: f64 = 1_500.0;
pub const POINTER_MS: f64 = 4_000.0;
pub const POINTER_MOST_MS: f64 = 8_000.0;
const JUST_NOW_MS: f64 = 10_000.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    pub content: Content,
    pub upright: bool,
    pub flips: bool,
    pub just_acted: bool,
}

pub fn mode_of(settings: &Notices, banner: &Banner, place: Place) -> Mode {
    let chosen = settings.route(&banner.plugin, &banner.id).mode;
    let wanted = chosen.unwrap_or(if banner.near_pointer { Mode::Pointer } else { settings.mode });
    let fits = |mode| match mode {
        Mode::Window if banner.window.is_some() => Mode::Window,
        Mode::Peek | Mode::Tag | Mode::Jelly | Mode::Drop | Mode::Window if place.upright => Mode::Banner,
        Mode::Window => Mode::Tag,
        Mode::Flip if !place.flips && place.upright => Mode::Banner,
        Mode::Flip if !place.flips => Mode::Peek,
        Mode::Line if place.content == Content::Fixed => Mode::Glance,
        mode => mode,
    };
    if banner.stays() || banner.sealed || banner.cause == Cause::NeedsAnswer {
        return fits(chosen.filter(|mode| matches!(mode, Mode::Peek | Mode::Tag | Mode::Drop | Mode::Window)).unwrap_or(Mode::Banner));
    }
    let by_hand = place.just_acted || matches!(banner.cause, Cause::UserEvent { .. });
    let wanted = match wanted {
        Mode::Tag | Mode::Window => Mode::Peek,
        Mode::Pointer if !by_hand || banner.has_view || !banner.buttons.is_empty() => fits_or_peek(chosen, settings.mode),
        wanted => wanted,
    };
    if banner.has_view && matches!(wanted, Mode::Line | Mode::Panel) {
        return Mode::Banner;
    }
    if banner.cause == Cause::Timer {
        return fits(match wanted {
            Mode::Jelly | Mode::Drop => wanted,
            Mode::Peek | Mode::Flip | Mode::Glance | Mode::Ripple | Mode::Pointer => Mode::Peek,
            _ => Mode::Banner,
        });
    }
    fits(wanted)
}

fn fits_or_peek(chosen: Option<Mode>, usual: Mode) -> Mode {
    if chosen.is_none() && usual.suits_everything() { usual } else { Mode::Peek }
}

pub fn just_acted(idle_ms: Option<f64>) -> bool {
    idle_ms.is_some_and(|idle| idle < JUST_NOW_MS)
}

pub fn is_ordinary(banner: &Banner) -> bool {
    banner.lane == Lane::Ongoing
        && !banner.sealed
        && matches!(banner.cause, Cause::Plugin | Cause::Source(_))
}

pub fn can_wait(settings: &Notices, banner: &Banner) -> bool {
    settings.waits && is_ordinary(banner)
}

pub fn is_away(idle_ms: Option<f64>, locked: bool) -> bool {
    locked || idle_ms.is_some_and(|idle| idle >= AWAY_MS)
}

pub fn is_back(idle_ms: Option<f64>, locked: bool) -> bool {
    !locked && idle_ms.is_none_or(|idle| idle < STILL_MS)
}

pub fn keeps_waiting(idle_ms: Option<f64>, held_ms: f64) -> bool {
    held_ms < LONGEST_WAIT_MS && idle_ms.is_some_and(|idle| idle < STILL_MS)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preset {
    Quiet,
    Balanced,
    Timely,
    Playful,
}

impl Preset {
    pub const ALL: [Self; 4] = [Self::Quiet, Self::Balanced, Self::Timely, Self::Playful];

    pub fn content(self) -> Content {
        match self {
            Self::Quiet => Content::Fixed,
            Self::Balanced | Self::Playful => Content::Borrow,
            Self::Timely => Content::Auto,
        }
    }

    pub fn mode(self) -> Mode {
        match self {
            Self::Quiet => Mode::Glance,
            Self::Balanced => Mode::Peek,
            Self::Timely => Mode::Panel,
            Self::Playful => Mode::Jelly,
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
            && notices.merges
            && notices.brief
            && notices.tide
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
        notices.merges = true;
        notices.brief = true;
        notices.tide = true;
    }
}
