pub const REOPEN_GUARD_MS: f64 = 400.0;
pub const KEPT_MS: f64 = 120_000.0;

pub fn icon_shown(wanted: bool, island_on: bool) -> bool {
    wanted || !island_on
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Reopened {
    pub shows_island: bool,
    pub opens_settings: bool,
}

pub fn reopened(wanted: bool, island_on: bool) -> Reopened {
    Reopened {
        shows_island: island_on,
        opens_settings: !island_on || !wanted,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Click {
    Open,
    Close,
    Menu,
    Nothing,
}

pub fn clicked(open: bool, closed_for_ms: Option<f64>, can_draw: bool) -> Click {
    if open {
        Click::Close
    } else if closed_for_ms.is_some_and(|ago| ago < REOPEN_GUARD_MS) {
        Click::Nothing
    } else if can_draw {
        Click::Open
    } else {
        Click::Menu
    }
}
