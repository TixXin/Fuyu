use serde::Serialize;

pub const FOREGROUND_FULLSCREEN_CHANGED_EVENT: &str = "foreground-fullscreen-changed";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ForegroundFullscreen {
    pub active: bool,
    pub on_island_monitor: bool,
}

impl ForegroundFullscreen {
    pub fn active(&self) -> bool {
        self.active
    }

    pub fn covers_island(&self) -> bool {
        self.active && self.on_island_monitor
    }
}
