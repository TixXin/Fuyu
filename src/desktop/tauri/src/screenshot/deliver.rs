use std::path::{Path, PathBuf};

use tauri::{AppHandle, Emitter};

use super::clipboard::put_on_clipboard;
use super::output::{self, Picture};
use super::save_format::SaveFormat;
use crate::user_error::UserError;

const TAKEN_EVENT: &str = "screenshot-taken";

pub(super) enum Delivery {
    Copy,
    Save { folder: Option<String>, name: String, format: SaveFormat, template: Option<String>, with_source: bool, copy: bool },
}

#[derive(Clone, Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct Taken {
    path: String,
    thumbnail: Option<String>,
    saved: bool,
    source: Option<super::source::Source>,
}

pub(super) fn deliver(app: &AppHandle, picture: &Picture, png: Option<&[u8]>, delivery: Delivery) -> Result<Option<PathBuf>, UserError> {
    let encoded;
    let png = match png {
        Some(png) => png,
        None => {
            encoded = output::encode_png(picture).map_err(super::errors::failed)?;
            &encoded
        }
    };
    match delivery {
        Delivery::Copy => {
            let file = keep(app, png);
            put_on_clipboard(picture, png, file.as_deref()).map_err(super::errors::failed)?;
            if let Some(path) = &file {
                announce(app, picture, path, Some(path), false);
            }
            history_changed(app, file.is_some());
            Ok(file)
        }
        Delivery::Save { folder, name, format, template, with_source, copy } => {
            let source = if with_source { super::source::current() } else { None };
            let stem = super::file_name::stem(template.as_deref(), chrono::Local::now(), source.as_ref());
            let path = output::save(picture, png, folder.as_deref(), &name, format, &stem)?;
            let kept = keep(app, png);
            if copy {
                put_on_clipboard(picture, png, kept.as_deref()).map_err(super::errors::failed)?;
            }
            let card = if format == SaveFormat::Png { Some(path.as_path()) } else { kept.as_deref() };
            if let Some(card) = card {
                announce(app, picture, card, kept.as_deref(), true);
            }
            history_changed(app, kept.is_some());
            Ok(Some(path))
        }
    }
}

fn keep(app: &AppHandle, png: &[u8]) -> Option<PathBuf> {
    output::keep_png(app, png).inspect_err(|error| eprintln!("screenshot not kept in the history: {error}")).ok().flatten()
}

fn history_changed(app: &AppHandle, changed: bool) {
    if changed {
        let _ = app.emit(super::HISTORY_EVENT, ());
    }
}

pub(super) fn keep_in_history(app: &AppHandle, png: &[u8]) {
    history_changed(app, keep(app, png).is_some());
}

fn announce(app: &AppHandle, picture: &Picture, path: &Path, kept: Option<&Path>, saved: bool) {
    let thumbnail = output::thumbnail(picture);
    if let (Some(kept), Some(data)) = (kept, &thumbnail) {
        super::history::remember_thumbnail(kept, data);
    }
    let taken = Taken { path: path.display().to_string(), thumbnail, saved, source: super::source::current() };
    let _ = crate::island::entry::tell(app, TAKEN_EVENT, taken);
}
