use std::fmt::Display;

use crate::user_error::UserError;

pub(super) fn off() -> UserError {
    UserError::new("screenshot.off", "Screenshots are turned off in Settings.")
}

pub(super) fn closed() -> UserError {
    UserError::new("screenshot.closed", "No screenshot is open.")
}

pub(super) fn nothing_selected() -> UserError {
    UserError::new("screenshot.nothingSelected", "Nothing is selected.")
}

pub(super) fn pin_closed() -> UserError {
    UserError::new("screenshot.pinClosed", "This pin is closed.")
}

pub(super) fn save_folder(folder: &str, example: &str) -> UserError {
    UserError::new("screenshot.saveFolder", format!("The save folder must be a full path such as {example}, not {folder}."))
        .arg("folder", folder)
        .arg("example", example)
}

pub(super) fn failed(detail: impl Display) -> UserError {
    UserError::new("screenshot.failed", "The screenshot could not be finished.").detail(detail)
}

pub(super) fn history_gone() -> UserError {
    UserError::new("screenshot.historyGone", "This screenshot is no longer in the history.")
}
