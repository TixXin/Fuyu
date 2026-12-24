pub const LOOK_AGAIN_MS: f64 = 120.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Front {
    #[default]
    Plain,
    Flyout,
    Renaming,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hold {
    Keyboard,
    BesideFlyout,
    WhileRenaming { window: isize },
    Without { window: Option<isize> },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    Open(Hold),
    TakeKeyboard,
    Close,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Now {
    pub ours: bool,
    pub window: Option<isize>,
    pub front: Front,
    pub pinned: bool,
    pub capturing: bool,
}

pub fn opens_with(front: Front, window: Option<isize>) -> Hold {
    match (front, window) {
        (Front::Flyout, _) => Hold::BesideFlyout,
        (Front::Renaming, Some(window)) => Hold::WhileRenaming { window },
        _ => Hold::Keyboard,
    }
}

pub fn pressed(open: Option<Hold>, front: Front, window: Option<isize>) -> Press {
    match open {
        None => Press::Open(opens_with(front, window)),
        Some(Hold::BesideFlyout) => Press::TakeKeyboard,
        Some(_) => Press::Close,
    }
}

pub fn stays(hold: Hold, now: Now) -> bool {
    if now.ours || now.pinned || now.capturing {
        return true;
    }
    match hold {
        Hold::Keyboard => false,
        Hold::BesideFlyout => now.front == Front::Flyout,
        Hold::WhileRenaming { window } => {
            now.front == Front::Renaming && now.window == Some(window)
        }
        Hold::Without { window } => now.window == window,
    }
}

pub fn looks_again(hold: Hold) -> bool {
    matches!(hold, Hold::BesideFlyout | Hold::WhileRenaming { .. })
}
