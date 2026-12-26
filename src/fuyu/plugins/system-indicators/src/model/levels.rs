pub const POPUP_MS: u64 = 1500;
pub const VOLUME_SETTLE_MS: u64 = 300;
pub const BRIGHTNESS_SETTLE_MS: u64 = 800;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    Volume { percent: u8, muted: bool },
    Brightness { percent: u8 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Muted,
    Quiet,
    Loud,
    Brightness,
}

pub fn icon(change: Change) -> Icon {
    match change {
        Change::Volume { percent: 0, .. } | Change::Volume { muted: true, .. } => Icon::Muted,
        Change::Volume { percent, .. } if percent < 50 => Icon::Quiet,
        Change::Volume { .. } => Icon::Loud,
        Change::Brightness { .. } => Icon::Brightness,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Island {
    pub collapsed: bool,
    pub tucked: bool,
    pub quiet: bool,
}

pub fn pops_up(island: Island) -> bool {
    island.collapsed && !island.tucked && !island.quiet
}

#[derive(Debug, Clone, Copy)]
pub struct Hold {
    settle_ms: u64,
    dragging: bool,
    until_ms: u64,
}

impl Hold {
    pub fn new(settle_ms: u64) -> Self {
        Self {
            settle_ms,
            dragging: false,
            until_ms: 0,
        }
    }

    pub fn touch(&mut self, now_ms: u64) {
        self.until_ms = now_ms + self.settle_ms;
    }

    pub fn drag(&mut self, dragging: bool, now_ms: u64) {
        self.dragging = dragging;
        self.touch(now_ms);
    }

    pub fn held(&self, now_ms: u64) -> bool {
        self.dragging || now_ms < self.until_ms
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Levels {
    pub volume: Option<u8>,
    pub muted: bool,
    pub brightness: Option<u8>,
}

pub fn apply(current: Levels, change: Change, volume_held: bool, brightness_held: bool) -> Levels {
    match change {
        Change::Volume { muted, .. } if volume_held => Levels { muted, ..current },
        Change::Volume { percent, muted } => Levels {
            volume: Some(percent),
            muted,
            ..current
        },
        Change::Brightness { .. } if brightness_held => current,
        Change::Brightness { percent } => Levels {
            brightness: Some(percent),
            ..current
        },
    }
}

pub fn hides_native_osd(wanted: bool, mac: bool, quiet: bool) -> bool {
    wanted && !mac && !quiet
}
