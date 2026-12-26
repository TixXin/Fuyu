use std::time::Duration;

use crate::screen::Pixels;

const TRIES: usize = 5;
const SPAN: Duration = Duration::from_secs(60);

pub(crate) const SHELL_CLASSES: &[&str] = &[
    "Shell_TrayWnd",
    "Shell_SecondaryTrayWnd",
    "Windows.UI.Core.CoreWindow",
    "XamlExplorerHostIslandWindow",
    "MultitaskingViewFrame",
    "TaskSwitcherWnd",
    "ForegroundStaging",
    "NotifyIconOverflowWindow",
    "TopLevelWindowForOverflowXamlIsland",
    "Shell_InputSwitchTopLevelWindow",
    "Xaml_WindowedPopupClass",
    "#32768",
    "tooltips_class32",
    "SysShadow",
    "IME",
    "MSCTFIME UI",
    "Microsoft.IME.UIManager.CandidateWindow.Host",
    "Progman",
    "WorkerW",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Cover {
    pub(crate) window: isize,
    pub(crate) class: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Note {
    Lost,
    GaveUp,
    Covered { class: String },
    LeftUnder { class: String },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Now {
    Rest,
    Lost,
    Kept,
}

#[derive(Debug, Default)]
pub(crate) struct Guard {
    tries: Vec<Duration>,
    gave_up: bool,
    cover: isize,
    raises: usize,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Step {
    pub(crate) raise: bool,
    pub(crate) note: Option<Note>,
}

impl Step {
    const NOTHING: Self = Self { raise: false, note: None };
}

impl Guard {
    pub(crate) fn step(&mut self, now: Now, cover: Option<Cover>, at: Duration) -> Step {
        match now {
            Now::Rest => {
                *self = Self::default();
                Step::NOTHING
            }
            Now::Lost => self.lost(at),
            Now::Kept => self.kept(cover, at),
        }
    }

    fn forget_old(&mut self, at: Duration) {
        self.tries.retain(|tried| at.saturating_sub(*tried) < SPAN);
    }

    fn lost(&mut self, at: Duration) -> Step {
        (self.cover, self.raises) = (0, 0);
        if self.gave_up {
            return Step::NOTHING;
        }
        self.forget_old(at);
        if self.tries.len() >= TRIES {
            self.gave_up = true;
            return Step { raise: false, note: Some(Note::GaveUp) };
        }
        self.tries.push(at);
        Step { raise: true, note: (self.tries.len() == 1).then_some(Note::Lost) }
    }

    fn kept(&mut self, cover: Option<Cover>, at: Duration) -> Step {
        if self.gave_up {
            self.tries.clear();
            self.gave_up = false;
        }
        self.forget_old(at);
        let Some(cover) = cover else {
            (self.cover, self.raises) = (0, 0);
            return Step::NOTHING;
        };
        if self.cover != cover.window {
            (self.cover, self.raises) = (cover.window, 0);
        }
        self.raises = self.raises.saturating_add(1);
        let first = self.raises == 1;
        match self.raises {
            ..=TRIES => Step { raise: true, note: first.then_some(Note::Covered { class: cover.class }) },
            _ if self.raises == TRIES + 1 => Step { raise: false, note: Some(Note::LeftUnder { class: cover.class }) },
            _ => Step::NOTHING,
        }
    }
}

pub(crate) fn is_top_bar(area: &Pixels, screen: &Pixels, work: &Pixels) -> bool {
    let inset = work.top - screen.top;
    if inset <= 0 || screen.width() <= 0 {
        return false;
    }
    let seen = area.right.min(screen.right) - area.left.max(screen.left);
    let slack = (inset / 2).clamp(8, 24);
    seen > 0 && i64::from(seen) * 4 >= i64::from(screen.width()) * 3 && (area.top - screen.top).abs() <= slack && area.bottom > screen.top && area.bottom <= work.top + slack
}

#[derive(Clone, Debug)]
pub(crate) struct Above {
    pub(crate) area: Pixels,
    pub(crate) seen: bool,
    pub(crate) own: bool,
    pub(crate) lets_clicks_through: bool,
    pub(crate) popup: bool,
    pub(crate) class: String,
}

pub(crate) fn is_lost(topmost: bool, above: impl IntoIterator<Item = bool>) -> bool {
    !topmost || above.into_iter().any(|other| !other)
}

pub(crate) fn covers(other: &Above, island: &Pixels, top_bar: Option<(Pixels, Pixels)>) -> bool {
    let bar = || top_bar.is_some_and(|(screen, work)| is_top_bar(&other.area, &screen, &work));
    other.seen
        && !other.own
        && !other.lets_clicks_through
        && other.area.overlap(island).is_some()
        && (!other.popup || bar())
        && !SHELL_CLASSES.contains(&other.class.as_str())
}

#[cfg(test)]
mod tests;
