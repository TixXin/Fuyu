use super::Fullscreen;
use crate::{rules::topmost::SHELL_CLASSES, screen::Pixels};

const MAGNIFIER: &str = "Window_Magpie_";
const STORE_APP: &str = "ApplicationFrameWindow";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Report {
    Nothing,
    Away,
    Busy,
    Exclusive,
    Presenting,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Look {
    pub(crate) window: isize,
    pub(crate) process: u32,
    pub(crate) class: String,
    pub(crate) area: Pixels,
    pub(crate) screen: Pixels,
    pub(crate) own: bool,
    pub(crate) owned: bool,
    pub(crate) overlay: bool,
    pub(crate) topmost: bool,
    pub(crate) maximized: bool,
    pub(crate) titled: bool,
    pub(crate) sizable: bool,
    pub(crate) listed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Small,
    Maximized,
    Bare,
    Overlay,
    Magnifier,
    Stretched,
    Filled,
    Full,
}

impl State {
    fn is_real(self) -> bool {
        matches!(self, Self::Magnifier | Self::Stretched | Self::Filled | Self::Full)
    }

    fn takes_a_screen(self) -> bool {
        matches!(self, Self::Filled | Self::Full)
    }
}

impl Look {
    pub(crate) fn fills(&self) -> bool {
        let (area, screen) = (self.area, self.screen);
        !screen.is_empty() && area.left <= screen.left && area.top <= screen.top && area.right >= screen.right && area.bottom >= screen.bottom
    }

    pub(crate) fn is_program(&self) -> bool {
        !self.own && self.process != 0 && !SHELL_CLASSES.contains(&self.class.as_str())
    }

    fn is_ordinary(&self) -> bool {
        self.is_program() && !self.owned && !self.overlay
    }

    fn is_maximized(&self) -> bool {
        self.is_program() && ((self.listed && self.fills()) || (self.maximized && self.sizable && self.class != STORE_APP))
    }

    fn state(&self) -> State {
        if !self.is_program() {
            State::Small
        } else if self.fills() && self.class.starts_with(MAGNIFIER) {
            State::Magnifier
        } else if self.is_maximized() {
            if self.fills() && (!self.titled || self.listed) { State::Bare } else { State::Maximized }
        } else if !self.fills() {
            State::Small
        } else if self.overlay {
            State::Overlay
        } else if !self.sizable && (!self.titled || (!self.maximized && self.area.top < self.screen.top)) {
            State::Full
        } else if self.maximized {
            State::Stretched
        } else {
            State::Filled
        }
    }
}

pub(crate) fn is_listed(names: &[String], path: &str) -> bool {
    let plain = |name: &str| {
        let name = name.trim().to_lowercase();
        name.strip_suffix(".exe").map_or(name.clone(), str::to_owned)
    };
    let program = plain(path.rsplit(['\\', '/']).next().unwrap_or(path));
    !program.is_empty() && names.iter().any(|name| plain(name) == program)
}

pub(crate) fn unless_away(report: Report, before: Fullscreen, look: impl FnOnce() -> Fullscreen) -> Fullscreen {
    if report == Report::Away { before } else { look() }
}

pub(crate) fn judge(report: Report, island: Pixels, front: Option<&Look>, all: impl FnOnce() -> Vec<Look>) -> Fullscreen {
    let plain_to_see = front.is_some_and(|front| front.state() == State::Full);
    if matches!(report, Report::Nothing | Report::Away) && !plain_to_see {
        return Fullscreen::default();
    }
    let mut all = all();
    all.retain(Look::is_program);
    let somewhere = plain_to_see || report != Report::Busy || is_busy_with_a_full_screen(front, &all);
    Fullscreen { somewhere, here: somewhere && is_here(report, island, front, &all) }
}

fn is_busy_with_a_full_screen(front: Option<&Look>, all: &[Look]) -> bool {
    let program = match front {
        Some(front) if front.own => all.iter().find(|look| look.is_ordinary() && (!look.topmost || look.fills())),
        front => front,
    };
    if let Some(program) = program {
        if program.is_maximized() && (!program.titled || program.listed) {
            return all.iter().any(|look| look.screen != program.screen && look.state().takes_a_screen());
        }
        if program.state().is_real() || program.state() == State::Overlay {
            return true;
        }
    }
    !all.iter().any(|look| look.state() == State::Bare) || all.iter().any(|look| look.state().is_real())
}

fn is_here(report: Report, island: Pixels, front: Option<&Look>, all: &[Look]) -> bool {
    let front = front.filter(|front| front.is_program());
    if let Some(front) = front {
        let beside = front.screen == island;
        if front.is_maximized() && report != Report::Exclusive {
            if beside {
                return false;
            }
        } else if front.fills() {
            return beside;
        }
    }
    let here = || all.iter().filter(|look| look.screen == island);
    let is_full = |process: u32| here().any(|look| look.process == process && look.state() == State::Full);
    if let Some(front) = front.filter(|front| front.screen == island) {
        let elsewhere = all.iter().any(|look| look.screen != island && look.state().takes_a_screen());
        let magnified = report == Report::Busy && here().any(|look| look.state() == State::Magnifier) && !here().any(|look| look.state() == State::Full);
        if is_full(front.process) || ((report == Report::Exclusive || magnified) && !elsewhere) {
            return true;
        }
    }
    let floats = |look: &Look| look.topmost && !look.maximized && front.is_none_or(|front| front.window != look.window);
    here()
        .filter(|look| look.is_ordinary())
        .find(|look| !floats(look) || look.state() == State::Full)
        .is_some_and(|look| look.state() == State::Full || is_full(look.process))
}

#[cfg(test)]
mod tests;
