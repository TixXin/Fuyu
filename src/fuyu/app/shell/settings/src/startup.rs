use app_kit::{
    Lang,
    form::{Control, Field, Section, Value},
};
use gpui::SharedString;

use crate::Word;

pub const KEY: &str = "at-login";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AtLogin {
    Off,
    On,
    Blocked,
    Elsewhere,
}

pub trait LoginItem: Send + Sync + 'static {
    fn now(&self) -> Option<AtLogin>;

    fn set(&self, on: bool) -> Result<(), String>;

    fn open_settings(&self) -> bool {
        false
    }
}

impl AtLogin {
    const fn help(self) -> Word {
        match self {
            Self::Off | Self::On => Word::AtLoginHelp,
            Self::Blocked if cfg!(target_os = "macos") => Word::AtLoginBlockedMac,
            Self::Blocked => Word::AtLoginBlocked,
            Self::Elsewhere => Word::AtLoginElsewhere,
        }
    }
}

pub fn sections(at_login: Option<AtLogin>, lang: Lang) -> Vec<Section> {
    let row = |now: AtLogin| {
        let switch = Control::Toggle(now == AtLogin::On);
        Field::new(KEY, Word::AtLogin.shared(lang), switch)
            .help(now.help().shared(lang))
            .default(Value::Flag(false))
    };
    let made = |now| Section {
        title: SharedString::default(),
        hint: SharedString::default(),
        fields: vec![row(now)],
    };
    at_login.map(made).into_iter().collect()
}
