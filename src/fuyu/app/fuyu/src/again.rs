use std::{
    process::{Command, Stdio},
    sync::{Mutex, MutexGuard, PoisonError},
};

use app_shell_settings::{Level, Reopen};

use crate::start::{self, Asks, RESTARTED};

#[derive(Default)]
pub struct Again(Mutex<Option<Reopen>>);

fn safely(how: Reopen) -> Option<Level> {
    match how {
        Reopen::Usual => None,
        Reopen::Safe(level) => Some(level),
    }
}

fn words(safe: Option<Level>, asks: &Asks) -> Vec<&str> {
    let asked = asks.words().map(String::as_str);
    [RESTARTED].into_iter().chain(safe.map(start::safely)).chain(asked).collect()
}

pub fn open(safe: Option<Level>, asks: &Asks) {
    let opened = std::env::current_exe()
        .and_then(|program| Command::new(program).args(words(safe, asks)).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn());
    if let Err(error) = opened {
        log::error!("Fuyu could not start again: {error}");
    }
}

pub fn once_more() -> bool {
    let opened = std::env::current_exe()
        .and_then(|program| Command::new(program).args(std::env::args_os().skip(1)).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn());
    opened.inspect_err(|error| log::error!("Fuyu could not start again: {error}")).is_ok()
}

impl Again {
    fn kept(&self) -> MutexGuard<'_, Option<Reopen>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn want(&self, how: Option<Reopen>) {
        *self.kept() = how;
    }

    pub fn is_wanted(&self) -> bool {
        self.kept().is_some()
    }

    fn take(&self) -> Option<Reopen> {
        self.kept().take()
    }

    pub fn open_if_wanted(&self) {
        if let Some(how) = self.take() {
            open(safely(how), &Asks::default());
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::start::{Start, Why, read};

    #[test]
    fn the_next_start_reads_how_it_was_wanted() {
        for (how, safe) in [
            (Reopen::Usual, None),
            (Reopen::Safe(Level::Official), Some(Level::Official)),
            (Reopen::Safe(Level::Nothing), Some(Level::Nothing)),
        ] {
            for asks in [Asks::default(), Asks { links: vec!["fuyu://one".into()], ..Asks::default() }] {
                let read = read(words(safely(how), &asks).into_iter().map(str::to_owned), Path::new(""));
                assert_eq!(read, Start::Main { why: Why::Restarted, safe, asks, watched: false });
            }
        }
    }

    #[test]
    fn it_opens_once_however_often_the_goodbye_is_said() {
        let again = Again::default();
        assert!(!again.is_wanted() && again.take().is_none());
        again.want(Some(Reopen::Safe(Level::Official)));
        assert!(again.is_wanted());
        assert_eq!((again.take(), again.take()), (Some(Reopen::Safe(Level::Official)), None));
        again.want(Some(Reopen::Safe(Level::Nothing)));
        assert_eq!(again.take(), Some(Reopen::Safe(Level::Nothing)));
        again.want(Some(Reopen::Usual));
        again.want(None);
        assert!(!again.is_wanted());
    }
}
