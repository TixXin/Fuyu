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

pub fn looks_again(hold: Hold, pinned: bool) -> bool {
    hold != Hold::Keyboard && !pinned
}

pub const COMES_BACK_MS: f64 = 20.0;
const LOOKS_FOR_IT: u32 = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotBack {
    Gone,
    Refused,
}

#[derive(Clone, Copy, Debug)]
pub struct WayBack {
    wanted: Option<isize>,
    looks: u32,
}

impl WayBack {
    pub fn new(ours: bool, front: Option<isize>, behind: Option<isize>) -> Self {
        Self {
            wanted: if ours { behind } else { front },
            looks: LOOKS_FOR_IT,
        }
    }

    pub fn look(&mut self, front: Option<isize>) -> Option<Result<(), NotBack>> {
        if self.wanted.is_none() {
            return Some(Err(NotBack::Gone));
        }
        if front == self.wanted {
            return Some(Ok(()));
        }
        self.looks = self.looks.saturating_sub(1);
        (self.looks == 0).then_some(Err(NotBack::Refused))
    }
}
