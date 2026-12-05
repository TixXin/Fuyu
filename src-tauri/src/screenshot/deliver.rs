use std::path::{Path, PathBuf};

use tauri::{AppHandle, Emitter};

use super::clipboard::put_on_clipboard;
use super::output::{self, Picture};

const TAKEN_EVENT: &str = "screenshot-taken";

pub(super) enum Delivery {
    Copy,
    Save { folder: Option<String>, name: String },
}

#[derive(Clone, Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct Taken {
    path: String,
    thumbnail: Option<String>,
    saved: bool,
    source: Option<super::source::Source>,
}

pub(super) fn deliver(app: &AppHandle, picture: &Picture, png: Option<&[u8]>, delivery: Delivery) -> Result<Option<PathBuf>, String> {
    let encoded;
    let png = match png {
        Some(png) => png,
        None => {
            encoded = output::encode_png(picture)?;
            &encoded
        }
    };
    match delivery {
        Delivery::Copy => {
            let file = keep(app, png);
            put_on_clipboard(picture, png, file.as_deref())?;
            if let Some(path) = &file {
                announce(app, picture, path, false);
            }
            Ok(file)
        }
        Delivery::Save { folder, name } => {
            let path = output::save_png(png, folder.as_deref(), &name)?;
            keep(app, png);
            announce(app, picture, &path, true);
            Ok(Some(path))
        }
    }
}

pub(super) fn keep(app: &AppHandle, png: &[u8]) -> Option<PathBuf> {
    match output::keep_png(app, png) {
        Ok(path) => {
            let _ = app.emit(super::HISTORY_EVENT, ());
            Some(path)
        }
        Err(error) => {
            eprintln!("screenshot not kept in the history: {error}");
            None
        }
    }
}

fn announce(app: &AppHandle, picture: &Picture, path: &Path, saved: bool) {
    let taken = Taken { path: path.display().to_string(), thumbnail: output::thumbnail(picture), saved, source: super::source::current() };
    let _ = app.emit_to(crate::island::WINDOW_LABEL, TAKEN_EVENT, taken);
}
