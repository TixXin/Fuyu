use std::path::{Path, PathBuf};

use tauri::{AppHandle, Emitter};

use super::clipboard::put_on_clipboard;
use super::output::{self, Picture};
use super::save_format::SaveFormat;
use crate::user_error::UserError;

const TAKEN_EVENT: &str = "screenshot-taken";
const UNDELIVERED_EVENT: &str = "screenshot-undelivered";

pub(super) enum Delivery {
    Copy,
    Save { folder: Option<String>, name: String, format: SaveFormat, template: Option<String>, with_source: bool, copy: bool, last_chance: bool },
}

#[derive(Clone, Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct Taken {
    path: String,
    thumbnail: Option<String>,
    saved: bool,
    uncopied: bool,
    source: Option<super::source::Source>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum Missed {
    Copy,
    Save,
    CopyAfterSave,
    Text,
}

#[derive(Clone, Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct Undelivered {
    missed: Missed,
    kept: bool,
    text: Option<String>,
}

#[derive(Debug)]
pub(super) struct Failure {
    pub(super) error: UserError,
    pub(super) kept: bool,
}

impl From<UserError> for Failure {
    fn from(error: UserError) -> Self {
        Self { error, kept: false }
    }
}

impl From<Failure> for UserError {
    fn from(failure: Failure) -> Self {
        failure.error
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Outcome {
    pub(super) saved: bool,
    pub(super) uncopied: bool,
}

pub(super) trait Outlets {
    fn save(&self, picture: &Picture, png: &[u8], delivery: &Delivery) -> Result<PathBuf, UserError>;
    fn keep(&self, png: &[u8]) -> Option<PathBuf>;
    fn copy(&self, picture: &Picture, png: &[u8], file: Option<&Path>) -> Result<(), String>;
    fn taken(&self, picture: &Picture, path: &Path, kept: Option<&Path>, outcome: Outcome);
    fn history_changed(&self);
    fn undelivered(&self, missed: Missed, kept: bool);
}

pub(super) fn deliver(outlets: &impl Outlets, picture: &Picture, png: Option<&[u8]>, delivery: Delivery) -> Result<Option<PathBuf>, Failure> {
    let encoded;
    let png = match png {
        Some(png) => png,
        None => {
            encoded = output::encode_png(picture).map_err(super::errors::failed)?;
            &encoded
        }
    };
    let changed = |kept: bool| {
        if kept {
            outlets.history_changed();
        }
        kept
    };
    match &delivery {
        Delivery::Copy => {
            let file = outlets.keep(png);
            outlets.copy(picture, png, file.as_deref()).map_err(|error| Failure { error: super::errors::failed(error), kept: changed(file.is_some()) })?;
            if let Some(path) = &file {
                outlets.taken(picture, path, Some(path), Outcome { saved: false, uncopied: false });
            }
            changed(file.is_some());
            Ok(file)
        }
        Delivery::Save { format, copy, last_chance, .. } => {
            let path = outlets.save(picture, png, &delivery).map_err(|error| Failure { error, kept: *last_chance && changed(outlets.keep(png).is_some()) })?;
            let kept = outlets.keep(png);
            let uncopied = *copy && outlets.copy(picture, png, kept.as_deref()).inspect_err(|error| eprintln!("the saved screenshot was not copied: {error}")).is_err();
            let card = if *format == SaveFormat::Png { Some(path.as_path()) } else { kept.as_deref() };
            if let Some(card) = card {
                outlets.taken(picture, card, kept.as_deref(), Outcome { saved: true, uncopied });
            }
            changed(kept.is_some());
            if uncopied {
                outlets.undelivered(Missed::CopyAfterSave, kept.is_some());
            }
            Ok(Some(path))
        }
    }
}

impl Outlets for AppHandle {
    fn save(&self, picture: &Picture, png: &[u8], delivery: &Delivery) -> Result<PathBuf, UserError> {
        let Delivery::Save { folder, name, format, template, with_source, .. } = delivery else {
            return Err(super::errors::failed("Nothing to save."));
        };
        let source = if *with_source { super::source::current() } else { None };
        let stem = super::file_name::stem(template.as_deref(), chrono::Local::now(), source.as_ref());
        output::save(picture, png, folder.as_deref(), name, *format, &stem)
    }

    fn keep(&self, png: &[u8]) -> Option<PathBuf> {
        output::keep_png(self, png).inspect_err(|error| eprintln!("screenshot not kept in the history: {error}")).ok().flatten()
    }

    fn copy(&self, picture: &Picture, png: &[u8], file: Option<&Path>) -> Result<(), String> {
        put_on_clipboard(picture, png, file)
    }

    fn taken(&self, picture: &Picture, path: &Path, kept: Option<&Path>, outcome: Outcome) {
        let thumbnail = output::thumbnail(picture);
        if let (Some(kept), Some(data)) = (kept, &thumbnail) {
            super::history::remember_thumbnail(kept, data);
        }
        let taken = Taken { path: path.display().to_string(), thumbnail, saved: outcome.saved, uncopied: outcome.uncopied, source: super::source::current() };
        let _ = crate::island::entry::tell(self, TAKEN_EVENT, taken);
    }

    fn history_changed(&self) {
        let _ = self.emit(super::HISTORY_EVENT, ());
    }

    fn undelivered(&self, missed: Missed, kept: bool) {
        let _ = crate::island::entry::tell(self, UNDELIVERED_EVENT, Undelivered { missed, kept, text: None });
    }
}

pub(super) fn text_not_copied(app: &AppHandle, text: String) {
    let _ = crate::island::entry::tell(app, UNDELIVERED_EVENT, Undelivered { missed: Missed::Text, kept: false, text: Some(text) });
}

pub(super) fn keep_in_history(app: &AppHandle, png: &[u8]) {
    if app.keep(png).is_some() {
        app.history_changed();
    }
}

#[cfg(test)]
mod tests {
    use std::{cell::RefCell, path::{Path, PathBuf}};

    use super::{deliver, Delivery, Missed, Outcome, Outlets};
    use crate::{screenshot::{errors, output::Picture, save_format::SaveFormat}, user_error::UserError};

    #[derive(Default)]
    struct Desk {
        disk_full: bool,
        clipboard_busy: bool,
        log: RefCell<Vec<String>>,
    }

    impl Desk {
        fn note(&self, line: impl Into<String>) {
            self.log.borrow_mut().push(line.into());
        }

        fn run(&self, delivery: Delivery) -> Result<Option<PathBuf>, bool> {
            deliver(self, &Picture { width: 1, height: 1, rgba: vec![0; 4] }, Some(b"png"), delivery).map_err(|failure| failure.kept)
        }
    }

    impl Outlets for Desk {
        fn save(&self, _: &Picture, _: &[u8], _: &Delivery) -> Result<PathBuf, UserError> {
            if self.disk_full { Err(errors::failed("full")) } else { Ok("saved.png".into()) }
        }

        fn keep(&self, _: &[u8]) -> Option<PathBuf> {
            self.note("kept");
            Some("kept.png".into())
        }

        fn copy(&self, _: &Picture, _: &[u8], _: Option<&Path>) -> Result<(), String> {
            if self.clipboard_busy { Err("busy".into()) } else { Ok(()) }
        }

        fn taken(&self, _: &Picture, path: &Path, _: Option<&Path>, outcome: Outcome) {
            self.note(format!("card {} saved={} uncopied={}", path.display(), outcome.saved, outcome.uncopied));
        }

        fn history_changed(&self) {
            self.note("history");
        }

        fn undelivered(&self, missed: Missed, kept: bool) {
            self.note(format!("missed {missed:?} kept={kept}"));
        }
    }

    fn save(copy: bool, last_chance: bool) -> Delivery {
        Delivery::Save { folder: None, name: String::new(), format: SaveFormat::Png, template: None, with_source: false, copy, last_chance }
    }

    #[test]
    fn a_long_picture_that_cannot_be_saved_stays_in_the_history() {
        let desk = Desk { disk_full: true, ..Desk::default() };
        assert_eq!(desk.run(save(false, true)), Err(true));
        assert_eq!(*desk.log.borrow(), ["kept", "history"]);
    }

    #[test]
    fn a_failed_save_that_can_be_tried_again_is_not_kept_each_time() {
        let desk = Desk { disk_full: true, ..Desk::default() };
        assert_eq!(desk.run(save(false, false)), Err(false));
        assert!(desk.log.borrow().is_empty());
    }

    #[test]
    fn a_copy_that_fails_says_the_picture_is_in_the_history() {
        let desk = Desk { clipboard_busy: true, ..Desk::default() };
        assert_eq!(desk.run(Delivery::Copy), Err(true));
        assert_eq!(*desk.log.borrow(), ["kept", "history"]);
    }

    #[test]
    fn a_saved_picture_counts_as_saved_even_when_it_could_not_be_copied_too() {
        let desk = Desk { clipboard_busy: true, ..Desk::default() };
        assert_eq!(desk.run(save(true, false)), Ok(Some("saved.png".into())));
        assert_eq!(*desk.log.borrow(), ["kept", "card saved.png saved=true uncopied=true", "history", "missed CopyAfterSave kept=true"]);
    }
}
