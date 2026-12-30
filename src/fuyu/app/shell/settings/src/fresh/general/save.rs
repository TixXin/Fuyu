use std::{path::PathBuf, sync::Arc};

use app_kernel::Preferences;
use app_kit::form::Value;
use app_shell_core::settings::Language;

use super::{Known, SHOW};
use crate::{AtLogin, GeneralSave, SaveOutcome, SaveTarget, Source, Word, language, startup};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::fresh) enum Setting {
    Login(AtLogin),
    Show(bool),
    Language(Language),
}

impl Setting {
    pub(in crate::fresh) fn from_field(key: &str, value: &Value) -> Option<Self> {
        match (key, value) {
            (startup::KEY, Value::Flag(on)) => Some(Self::Login(if *on { AtLogin::On } else { AtLogin::Off })),
            (SHOW, Value::Flag(on)) => Some(Self::Show(*on)),
            (language::KEY, value) => language::read(value).map(Self::Language),
            _ => None,
        }
    }

    pub(in crate::fresh) fn key(self) -> &'static str {
        match self {
            Self::Login(_) => startup::KEY,
            Self::Show(_) => SHOW,
            Self::Language(_) => language::KEY,
        }
    }

    pub(in crate::fresh) fn title(self) -> Word {
        match self {
            Self::Login(_) => Word::AtLogin,
            Self::Show(_) => Word::ShowFuyu,
            Self::Language(_) => Word::AppLanguage,
        }
    }

    pub(in crate::fresh) fn current(self, known: &Known) -> Option<Self> {
        match self {
            Self::Login(_) => known.facts.at_login.map(Self::Login),
            Self::Show(_) => known.visibility_error.is_none().then_some(Self::Show(!known.island_off)),
            Self::Language(_) => known.language_error.is_none().then_some(Self::Language(known.language)),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::fresh) struct Change {
    pub from: Setting,
    pub to: Setting,
    pub undo: bool,
}

impl Change {
    pub(in crate::fresh) fn target(self) -> Option<SaveTarget> {
        match (self.from, self.to) {
            (Setting::Language(original), Setting::Language(proposed)) => Some(SaveTarget::Language { original, proposed }),
            (Setting::Show(original), Setting::Show(proposed)) => Some(SaveTarget::IslandShown { original, proposed }),
            (Setting::Login(_), Setting::Login(_)) => Some(SaveTarget::AtLogin),
            _ => None,
        }
    }

    pub(super) fn retry(self, source: &dyn Source, kept: &Preferences) -> Receipt {
        let now = match self.from {
            Setting::Language(_) => match source.language() {
                (value, None) => Some(Setting::Language(value)),
                _ => None,
            },
            Setting::Show(_) => kept.get::<bool>("island_off").ok().map(|_| Setting::Show(!source.island_off())),
            Setting::Login(_) => None,
        };
        if now == Some(self.from) {
            return self.run(source, kept);
        }
        let result = if now.is_some() { Outcome::Changed } else { Outcome::Unread };
        Receipt { now: now.ok_or_else(String::new), result }
    }

    pub(in crate::fresh) fn reverse(self) -> Option<Self> {
        if self.undo || self.from == self.to || matches!(self.from, Setting::Login(AtLogin::Blocked | AtLogin::Elsewhere)) {
            return None;
        }
        Some(Self { from: self.to, to: self.from, undo: true })
    }

    pub(super) fn run(self, source: &dyn Source, _kept: &Preferences) -> Receipt {
        match (self.from, self.to) {
            (Setting::Language(from), Setting::Language(to)) => {
                self.preference(source.set_language_from(from, to), Setting::Language)
            }
            (Setting::Show(from), Setting::Show(to)) => {
                self.preference(source.set_island_shown_from(from, to), Setting::Show)
            }
            (Setting::Login(_), Setting::Login(to)) if source.login_saves().is_none() => self.legacy_login(source, to),
            _ => Receipt { now: Err(String::new()), result: Outcome::Unread },
        }
    }

    fn preference<T>(self, saved: GeneralSave<T>, setting: fn(T) -> Setting) -> Receipt {
        let (now, result) = match saved {
            GeneralSave::Saved => (Some(self.to), Outcome::Saved(None)),
            GeneralSave::Changed(value) => (Some(setting(value)), Outcome::Changed),
            GeneralSave::Unread => (None, Outcome::Unread),
            GeneralSave::Failed(value) => (value.map(setting), Outcome::Failed(String::new())),
        };
        Receipt { now: now.ok_or_else(String::new), result }
    }

    fn legacy_login(self, source: &dyn Source, to: AtLogin) -> Receipt {
        let read = || source.facts().at_login.map(Setting::Login).ok_or_else(String::new);
        let now = read();
        if now.is_err() {
            return Receipt { now, result: Outcome::Unread };
        }
        if now != Ok(self.from) {
            return Receipt { now, result: Outcome::Changed };
        }
        let saved = match to {
            AtLogin::On => source.set_at_login(true),
            AtLogin::Off => source.set_at_login(false),
            AtLogin::Blocked | AtLogin::Elsewhere => Err(String::new()),
        };
        let now = read();
        let result = match saved {
            Err(why) => Outcome::Failed(why),
            Ok(()) if now.is_err() => Outcome::Unread,
            Ok(()) if now == Ok(self.to) => Outcome::Saved(None),
            Ok(()) if now == Ok(Setting::Login(AtLogin::Blocked)) => Outcome::Pending,
            Ok(()) => Outcome::Failed(String::new()),
        };
        Receipt { now, result }
    }
}

#[derive(Debug)]
pub(super) enum Outcome {
    Unread,
    Unchanged,
    Changed,
    Failed(String),
    Pending,
    Saved(Option<PathBuf>),
}

pub(super) struct Receipt {
    pub now: Result<Setting, String>,
    pub result: Outcome,
}

impl Receipt {
    pub(super) fn outcome(&self, change: Change) -> SaveOutcome {
        match &self.result {
            Outcome::Saved(_) if self.now == Ok(change.to) => SaveOutcome::Saved,
            Outcome::Failed(_) if !matches!(change.from, Setting::Login(_)) && self.now == Ok(change.from) => {
                SaveOutcome::NotWritten
            }
            _ => SaveOutcome::NeedsCheck,
        }
    }

    pub(super) fn apply(self, target: Setting, known: &mut Known) -> Outcome {
        match self.now {
            Ok(Setting::Login(now)) => Arc::make_mut(&mut known.facts).at_login = Some(now),
            Ok(Setting::Show(on)) => {
                known.island_off = !on;
                known.visibility_error = None;
            }
            Ok(Setting::Language(lang)) => {
                known.language = lang;
                known.language_error = None;
            }
            Err(why) => match target {
                Setting::Login(_) => Arc::make_mut(&mut known.facts).at_login = None,
                Setting::Show(_) => known.visibility_error = Some(why),
                Setting::Language(_) => known.language_error = Some(why),
            },
        }
        self.result
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, mpsc};

    use super::super::General;
    use super::*;
    use crate::{Desk, tests::source::Told};

    fn language_change() -> Change {
        Change {
            from: Setting::Language(Language::System),
            to: Setting::Language(Language::English),
            undo: false,
        }
    }

    #[test]
    fn unsupported_edits_use_neither_legacy_setters_nor_local_preferences() {
        let home = tempfile::tempdir().unwrap();
        let kept = Preferences::open(home.path().join("settings.json")).0;
        let source = Told::default();
        source.saves_no_language.store(true, std::sync::atomic::Ordering::Relaxed);
        let hide = Change { from: Setting::Show(true), to: Setting::Show(false), undo: false };
        for change in [language_change(), hide] {
            let receipt = change.run(&source, &kept);
            assert!(matches!(receipt.result, Outcome::Failed(_)));
            assert_eq!(receipt.now, Ok(change.from));
        }
        assert!(source.take().is_empty());
        assert_eq!(kept.get::<Language>("language").unwrap(), None);
        assert_eq!(kept.get::<bool>("island_off").unwrap(), None);
    }

    #[test]
    fn another_write_during_notification_prevents_a_saved_receipt() {
        let home = tempfile::tempdir().unwrap();
        let kept = Preferences::open(home.path().join("settings.json")).0;
        let desk = Arc::new(Desk::new(kept.clone()));
        let other = Arc::downgrade(&desk);
        kept.on_change(move |part| {
            if part == "language" {
                let _ = other.upgrade().unwrap().set_language_from(Language::English, Language::Chinese);
            }
        });
        let change = language_change();
        let receipt = change.run(desk.as_ref(), &kept);
        assert!(matches!(receipt.result, Outcome::Changed));
        let mut known = Known::default();
        let mut general = General::default();
        general.received(change, receipt, &mut known);
        assert_eq!(known.language, Language::Chinese);
        assert!(general.undo.is_none());
    }

    #[test]
    fn an_unreadable_switch_after_saving_does_not_confirm_the_default() {
        let home = tempfile::tempdir().unwrap();
        let kept = Preferences::open(home.path().join("settings.json")).0;
        let desk = Desk::new(kept.clone());
        kept.set("island_off", &true).unwrap();
        let other = std::sync::Mutex::new(Some(kept.clone()));
        kept.on_change(move |part| {
            let writer = other.lock().unwrap().take();
            if let Some(writer) = writer {
                writer.set(part, &"unknown").unwrap();
            }
        });
        let restore = Change { from: Setting::Show(false), to: Setting::Show(true), undo: false };
        let receipt = restore.run(&desk, &kept);
        assert!(matches!(receipt.result, Outcome::Unread));
        assert!(receipt.now.unwrap_err().is_empty());
        assert_eq!(kept.get::<String>("island_off").unwrap().as_deref(), Some("unknown"));
    }

    #[test]
    fn a_tray_change_before_undo_clears_the_old_undo_without_a_second_write() {
        let home = tempfile::tempdir().unwrap();
        let kept = Preferences::open(home.path().join("settings.json")).0;
        let desk = Desk::new(kept.clone());
        kept.set("island_off", &true).unwrap();
        let mut known = Known::read(&desk);
        let mut general = General::default();
        let restore = Change { from: Setting::Show(false), to: Setting::Show(true), undo: false };
        general.received(restore, restore.run(&desk, &kept), &mut known);
        assert!(!known.island_off);
        let undo = general.undo.unwrap();
        kept.set("island_off", &true).unwrap();
        let (send, heard) = mpsc::channel();
        kept.on_change(move |part| send.send(part.to_owned()).unwrap());
        let receipt = undo.run(&desk, &kept);
        assert!(matches!(receipt.result, Outcome::Changed));
        general.received(undo, receipt, &mut known);
        assert!(known.island_off);
        assert!(general.undo.is_none());
        assert!(heard.try_recv().is_err());
    }
}
