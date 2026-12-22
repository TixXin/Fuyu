use windows::Win32::UI::Shell::{
    SHQueryUserNotificationState, QUNS_BUSY, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN,
};

use crate::fullscreen_match::FullscreenReport;

pub fn fullscreen_report() -> FullscreenReport {
    match unsafe { SHQueryUserNotificationState() } {
        Ok(state) if state == QUNS_BUSY => FullscreenReport::Busy,
        Ok(state) if state == QUNS_RUNNING_D3D_FULL_SCREEN => FullscreenReport::Exclusive,
        Ok(state) if state == QUNS_PRESENTATION_MODE => FullscreenReport::Presenting,
        _ => FullscreenReport::Nothing,
    }
}

pub fn fullscreen_app_in_front() -> bool {
    fullscreen_report() != FullscreenReport::Nothing
}

pub fn exclusive_fullscreen_in_front() -> bool {
    fullscreen_report() == FullscreenReport::Exclusive
}
