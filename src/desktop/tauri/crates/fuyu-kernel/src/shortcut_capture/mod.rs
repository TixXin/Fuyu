use std::{
    sync::atomic::{AtomicI64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

use crate::clipboard_history::shortcut::{MOD_ALT, MOD_SHIFT};

pub const KEY_SPACE: u32 = 0x20;
const CAPTURE_LIMIT_MS: i64 = 60_000;

static CAPTURE_UNTIL: AtomicI64 = AtomicI64::new(0);

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

pub fn set_capturing(enabled: bool) {
    let until = if enabled { now_ms() + CAPTURE_LIMIT_MS } else { 0 };
    CAPTURE_UNTIL.store(until, Ordering::SeqCst);
}

pub fn is_active() -> bool {
    now_ms() < CAPTURE_UNTIL.load(Ordering::SeqCst)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CaptureSpaceStep {
    pub take: bool,
    pub dispatch: Option<u32>,
    pub mask: bool,
    pub swallowing: bool,
}

pub fn capture_system_shortcut(vk_code: u32, ctrl: bool, alt: bool, shift: bool, win: bool) -> Option<u32> {
    if vk_code != KEY_SPACE || !alt || ctrl || win {
        return None;
    }
    let mut modifiers = MOD_ALT;
    if shift {
        modifiers |= MOD_SHIFT;
    }
    Some(modifiers)
}

pub fn capture_space_step(pressed: bool, capture_active: bool, foreground_own_process: bool, modifiers: Option<u32>, swallowing: bool) -> CaptureSpaceStep {
    if !pressed {
        return CaptureSpaceStep { take: swallowing, dispatch: None, mask: false, swallowing: false };
    }
    if !capture_active || !foreground_own_process {
        return CaptureSpaceStep { take: false, dispatch: None, mask: false, swallowing };
    }
    let Some(modifiers) = modifiers else {
        return CaptureSpaceStep { take: false, dispatch: None, mask: false, swallowing };
    };
    CaptureSpaceStep { take: true, dispatch: (!swallowing).then_some(modifiers), mask: !swallowing, swallowing: true }
}

#[cfg(test)]
mod tests {
    use super::{capture_space_step, capture_system_shortcut, CaptureSpaceStep, KEY_SPACE, MOD_ALT, MOD_SHIFT};
    use crate::clipboard_history::shortcut::binding_label;

    #[test]
    fn only_alt_space_and_alt_shift_space_are_captured_as_system_shortcuts() {
        assert_eq!(capture_system_shortcut(KEY_SPACE, false, true, false, false), Some(MOD_ALT));
        assert_eq!(binding_label(MOD_ALT, KEY_SPACE).as_deref(), Some("Alt+Space"));
        assert_eq!(capture_system_shortcut(KEY_SPACE, false, true, true, false), Some(MOD_ALT | MOD_SHIFT));
        assert_eq!(binding_label(MOD_ALT | MOD_SHIFT, KEY_SPACE).as_deref(), Some("Alt+Shift+Space"));
        assert_eq!(capture_system_shortcut(KEY_SPACE, false, false, false, false), None);
        assert_eq!(capture_system_shortcut(KEY_SPACE, true, false, false, false), None);
        assert_eq!(capture_system_shortcut(KEY_SPACE, true, true, false, false), None);
        assert_eq!(capture_system_shortcut(KEY_SPACE, false, true, false, true), None);
        assert_eq!(capture_system_shortcut(u32::from(b'A'), false, true, false, false), None);
    }

    #[test]
    fn space_capture_dispatches_once_ignores_background_apps_and_swallows_matching_release() {
        let step = |take, dispatch, mask, swallowing| CaptureSpaceStep { take, dispatch, mask, swallowing };
        assert_eq!(capture_space_step(true, true, true, Some(MOD_ALT), false), step(true, Some(MOD_ALT), true, true));
        assert_eq!(capture_space_step(true, true, true, Some(MOD_ALT), true), step(true, None, false, true));
        assert_eq!(capture_space_step(false, false, false, None, true), step(true, None, false, false));
        assert_eq!(capture_space_step(false, true, true, None, false), step(false, None, false, false));
        assert_eq!(capture_space_step(true, true, false, Some(MOD_ALT), false), step(false, None, false, false));
        assert_eq!(capture_space_step(true, false, true, Some(MOD_ALT), false), step(false, None, false, false));
        assert_eq!(capture_space_step(true, true, true, None, false), step(false, None, false, false));
    }
}
