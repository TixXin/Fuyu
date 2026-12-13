use std::path::PathBuf;

use tauri::{AppHandle, Manager, Runtime};

use crate::home_dir::fuyu_home;
use crate::user_error::UserError;
pub use fuyu_kernel::voice_input::model::*;

pub(crate) fn root_dir<R: Runtime>(app: &AppHandle<R>) -> Result<PathBuf, UserError> {
    fuyu_home(app.path())
        .map(|home| fuyu_kernel::voice_input::model::ROOT_DIR.iter().fold(home, |dir, part| dir.join(part)))
        .map_err(|error| UserError::new("voiceInput.noDataDir", "Could not find the island's data folder.").detail(error))
}
