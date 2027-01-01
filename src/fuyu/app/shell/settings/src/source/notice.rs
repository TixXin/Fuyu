use std::collections::BTreeMap;

use app_shell_core::arbiter::notices::Mode;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NoticeSourceEdit {
    pub enabled: Option<Option<bool>>,
    pub mode: Option<Option<Mode>>,
    pub glow: Option<bool>,
    pub tint: Option<bool>,
    pub flash: Option<bool>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NoticeSwitchEdit {
    pub interrupts: Option<bool>,
    pub lights: Option<bool>,
    pub busy: Option<bool>,
    pub holds: Option<bool>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NoticeEdit {
    pub mode: Option<Mode>,
    pub panel_seconds: Option<u8>,
    pub paused: Option<bool>,
    pub quiet_button: Option<bool>,
    pub pulse: Option<bool>,
    pub waits: Option<bool>,
    pub missed: Option<bool>,
    pub merges: Option<bool>,
    pub brief: Option<bool>,
    pub tide: Option<bool>,
    pub edge: Option<bool>,
    pub sources: BTreeMap<(String, String), NoticeSourceEdit>,
    pub switches: BTreeMap<String, NoticeSwitchEdit>,
    pub order: Option<Vec<String>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoticeSave {
    Saved,
    Unchanged,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoticeSaveError {
    Conflict,
    InvalidData,
    WriteFailed,
    Unavailable,
}
