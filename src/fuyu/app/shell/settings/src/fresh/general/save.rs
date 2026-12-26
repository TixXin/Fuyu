use std::path::PathBuf;

use app_kernel::Preferences;
use app_kit::form::Value;
use app_shell_core::settings::Language;

use super::{Known, SHOW};
use crate::{AtLogin, Source, Word, language, startup};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Setting {
    Login(AtLogin),
    Show(bool),
    Language(Language),
}

impl Setting {
    pub(super) fn from_field(key: &str, value: &Value) -> Option<Self> {
        match (key, value) {
            (startup::KEY, Value::Flag(on)) => Some(Self::Login(if *on { AtLogin::On } else { AtLogin::Off })),
            (SHOW, Value::Flag(on)) => Some(Self::Show(*on)),
            (language::KEY, value) => language::read(value).map(Self::Language),
            _ => None,
        }
    }

    pub(super) fn key(self) -> &'static str {
        match self {
            Self::Login(_) => startup::KEY,
            Self::Show(_) => SHOW,
            Self::Language(_) => language::KEY,
        }
    }

    pub(super) fn title(self) -> Word {
        match self {
            Self::Login(_) => Word::AtLogin,
            Self::Show(_) => Word::ShowFuyu,
            Self::Language(_) => Word::AppLanguage,
        }
    }

    pub(super) fn current(self, known: &Known) -> Option<Self> {
        match self {
            Self::Login(_) => known.facts.at_login.map(Self::Login),
            Self::Show(_) => known.visibility_error.is_none().then_some(Self::Show(!known.island_off)),
            Self::Language(_) => known.language_error.is_none().then_some(Self::Language(known.language)),
        }
    }

    fn read(self, source: &dyn Source, kept: &Preferences) -> Result<Self, String> {
        match self {
            Self::Login(_) => source.facts().at_login.map(Self::Login).ok_or_else(String::new),
            Self::Show(_) => {
                kept.get::<bool>("island_off")?;
                Ok(Self::Show(!source.island_off()))
            }
            Self::Language(_) => match source.language() {
                (lang, None) => Ok(Self::Language(lang)),
                (_, Some(why)) => Err(why),
            },
        }
    }

    fn write(self, source: &dyn Source) -> Result<Option<PathBuf>, String> {
        match self {
            Self::Login(AtLogin::On) => source.set_at_login(true).map(|()| None),
            Self::Login(AtLogin::Off) => source.set_at_login(false).map(|()| None),
            Self::Login(_) => Err(String::new()),
            Self::Show(show) => source.set_island_off(!show).map(|()| None),
            Self::Language(lang) => source.set_language(lang),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Change {
    pub from: Setting,
    pub to: Setting,
    pub undo: bool,
}

impl Change {
    pub(super) fn reverse(self) -> Option<Self> {
        if self.undo || matches!(self.from, Setting::Login(AtLogin::Blocked | AtLogin::Elsewhere)) {
            return None;
        }
        Some(Self { from: self.to, to: self.from, undo: true })
    }

    pub(super) fn run(self, source: &dyn Source, kept: &Preferences) -> Receipt {
        let now = self.from.read(source, kept);
        if now.is_err() {
            return Receipt { now, result: Outcome::Unread };
        }
        if now != Ok(self.from) {
            return Receipt { now, result: Outcome::Changed };
        }
        let saved = self.to.write(source);
        let now = self.to.read(source, kept);
        let result = match saved {
            Err(why) => Outcome::Failed(why),
            Ok(_) if now.is_err() => Outcome::Unread,
            Ok(aside) if now == Ok(self.to) => Outcome::Saved(aside),
            Ok(_) if now == Ok(Setting::Login(AtLogin::Blocked)) => Outcome::Pending,
            Ok(_) => Outcome::Failed(String::new()),
        };
        Receipt { now, result }
    }
}

#[derive(Debug)]
pub(super) enum Outcome {
    Unread,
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
    pub(super) fn apply(self, target: Setting, known: &mut Known) -> Outcome {
        match self.now {
            Ok(Setting::Login(now)) => known.facts.at_login = Some(now),
            Ok(Setting::Show(on)) => {
                known.island_off = !on;
                known.visibility_error = None;
            }
            Ok(Setting::Language(lang)) => {
                known.language = lang;
                known.language_error = None;
            }
            Err(why) => match target {
                Setting::Login(_) => known.facts.at_login = None,
                Setting::Show(_) => known.visibility_error = Some(why),
                Setting::Language(_) => known.language_error = Some(why),
            },
        }
        self.result
    }
}
