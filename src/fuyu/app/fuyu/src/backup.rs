#[cfg_attr(windows, path = "backup/win.rs")]
#[cfg_attr(target_os = "macos", path = "backup/mac.rs")]
mod os;
mod busy;
mod desk;

pub use busy::while_busy;
pub use desk::{Doors, serve};
pub use os::room;

use std::{
    path::PathBuf,
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use app_market::backup::{Backup, Backups, Opening, Trouble};
use app_migrate::{backup as legacy_backup, history, old::Install, rollback};
use tokio::runtime::Handle;

use crate::{old, places::{self, Places}, words::{Lang, Word}};

const VERSION: &str = env!("CARGO_PKG_VERSION");
const LEGACY_RETURN: &str = "backups/legacy-return";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Said {
    pub title: Word,
    pub body: Option<Word>,
}

fn why(trouble: &Trouble) -> Word {
    match trouble {
        Trouble::NoRoom { .. } => Word::DiskIsFull,
        Trouble::Damaged(_) | Trouble::Refused(_) | Trouble::Missing => Word::BackupIsDamaged,
        Trouble::Failed(_) => Word::SeeLog,
    }
}

fn said(opening: &Opening) -> Vec<Said> {
    let restored = opening.restored.as_ref().map(|restored| match restored {
        Ok(_) => Said { title: Word::Restored, body: None },
        Err(trouble) => Said { title: Word::NotRestored, body: Some(why(trouble)) },
    });
    let failed = opening.made.as_ref().and_then(|made| made.as_ref().err());
    let failed = failed.map(|trouble| Said { title: Word::NotBackedUp, body: Some(why(trouble)) });
    restored.into_iter().chain(failed).collect()
}

pub fn question(backup: &Backup, lang: Lang) -> String {
    let at = jiff::Timestamp::from_millisecond(backup.made_ms).unwrap_or_default();
    let at = at.to_zoned_datetime(jiff::tz::TimeZone::system()).strftime("%Y-%m-%d %H:%M").to_string();
    Word::GoBack.text(lang).replacen("{}", &at, 1).replacen("{}", &backup.version, 1)
}

#[derive(Debug, PartialEq, Eq)]
pub struct Startup {
    pub notices: Vec<Said>,
    pub may_move: bool,
}

pub fn before_opening(places: &Places) -> Result<Startup, (Word, String)> {
    opening(places, &old::current())
}

fn opening(places: &Places, install: &Install) -> Result<Startup, (Word, String)> {
    let begun = std::time::Instant::now();
    let opening = Backups::new(&places.data, &os::room).before_opening(VERSION)
        .map_err(|stuck| (Word::HalfRestored, stuck.0))?;
    if let Some(restored) = &opening.restored {
        app_market::update::record_restore(&places.data.join("update"), restored);
        match restored {
            Ok(name) => log::info!("the data is back as it was in {name}"),
            Err(trouble) => log::error!("the data was not restored and stays as it is: {trouble}"),
        }
    }
    if let Some(made) = &opening.made {
        match made {
            Ok(name) => log::info!("the data is backed up as {name}"),
            Err(trouble) => log::error!("the data was not backed up: {trouble}"),
        }
    }
    if opening != Opening::default() {
        log::info!("the backup took {} ms", begun.elapsed().as_millis());
    }
    let mut may_move = opening.restored.is_none() && !matches!(opening.made, Some(Err(_)));
    let mut notices = said(&opening);
    if matches!(opening.restored, Some(Err(_))) && Backups::new(&places.data, &os::room).restoring()
        .map_err(|error| (Word::HalfRestored, error.to_string()))?
    {
        return Err((Word::NotRestored, "the pending restore must finish before migration".into()));
    }
    let needs_copy = install.self_contained() && !history::portable_saved(&places.data);
    match history::record(install, &places.data) {
        Ok(changed) if !changed.is_empty() => {
            log::warn!("{} legacy sources changed; both copies are kept", changed.len());
            notices.push(Said { title: Word::OldChanged, body: None });
        }
        Err(error) if needs_copy => {
            return Err((Word::NotOpenedNoBackup, error.to_string()));
        }
        Err(error) => {
            log::warn!("legacy data could not be checked: {error}");
            notices.push(Said { title: Word::OldUnchecked, body: Some(Word::SeeLog) });
        }
        _ => {}
    }
    if let Some(home) = install.home() {
        match rollback::review_return(&places.data.join(LEGACY_RETURN), &home, &places.data) {
            Ok(Some(review)) if !review.changed.is_empty() => {
                log::warn!("changes since rollback: {:?}, both copies changed: {:?}", review.changed, review.both);
                if !notices.iter().any(|said| said.title == Word::OldChanged) {
                    notices.push(Said { title: Word::OldChanged, body: None });
                }
            }
            Err(error) => {
                log::warn!("could not compare the rollback copy: {error}");
                if !notices.iter().any(|said| said.title == Word::OldUnchecked) {
                    notices.push(Said { title: Word::OldUnchecked, body: Some(Word::SeeLog) });
                }
            }
            _ => {}
        }
    }
    if let Some(home) = install.home()
        && let Err(error) = legacy_backup::available(&home)
        && error.kind() == std::io::ErrorKind::AlreadyExists
    {
        may_move = false;
        notices.push(Said { title: Word::OldRestoring, body: None });
    }
    if opening.restored.is_none() && !matches!(opening.made, Some(Err(_)))
        && (install.home().is_some() || install.web_data.as_ref().is_some_and(|path| path.is_dir()))
    {
        old::before_display(places.settings(), install);
    }
    Ok(Startup { notices, may_move })
}

pub struct Return {
    home: PathBuf,
    data: PathBuf,
    destination: PathBuf,
    busy: Mutex<()>,
}

impl Return {
    pub fn start(places: &Places, runtime: &Handle) -> Option<Arc<Self>> {
        if places::BESIDE_THE_INSTALLED {
            return None;
        }
        let work = Arc::new(Self {
            home: old::home()?,
            data: places.data.clone(),
            destination: places.data.join(LEGACY_RETURN),
            busy: Mutex::new(()),
        });
        let daily = Arc::downgrade(&work);
        runtime.spawn(async move {
            while let Some(today) = daily.upgrade() {
                let delay = tokio::task::spawn_blocking(move || today.save(false)).await.unwrap_or_else(|error| {
                    log::warn!("daily rollback backup stopped: {error}");
                    Duration::from_secs(60 * 60)
                });
                tokio::time::sleep(delay).await;
            }
        });
        Some(work)
    }

    fn prepare_at(&self, now: jiff::Timestamp, now_ms: u64) -> std::io::Result<rollback::Prepared> {
        let snapshot = legacy_backup::taken_for(&self.home, VERSION)?;
        let keys = snapshot.map(|(_, keys)| keys).unwrap_or_default();
        let plan = rollback::Plan {
            old_version: &legacy_backup::old_version(&self.home, VERSION),
            new_version: VERSION,
            now_ms,
            exported_at: &now.to_string(),
            upgrade_day: &keys,
        };
        rollback::stage_current(&self.home, &self.data, &self.destination, &plan)
    }

    #[allow(dead_code)]
    pub fn prepare(&self) -> std::io::Result<rollback::Prepared> {
        let _turn = self.busy.lock().unwrap_or_else(PoisonError::into_inner);
        let now = jiff::Timestamp::now();
        self.prepare_at(now, now.as_millisecond().max(0) as u64)
    }

    pub fn save(&self, leaving: bool) -> Duration {
        let _turn = self.busy.lock().unwrap_or_else(PoisonError::into_inner);
        let now = jiff::Timestamp::now();
        let now_ms = now.as_millisecond().max(0) as u64;
        if !leaving {
            let remaining = legacy_backup::remaining_ms(&self.destination, now_ms);
            if remaining > 0 {
                return Duration::from_millis(remaining);
            }
        }
        let staged = self.prepare_at(now, now_ms);
        match staged {
            Ok(_) => Duration::from_secs(24 * 60 * 60),
            Err(error) => {
                log::warn!("could not prepare a rollback copy: {error}");
                Duration::from_secs(60 * 60)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_portable_start_cannot_migrate_before_the_legacy_copy_is_safe() {
        let program = tempfile::tempdir().unwrap();
        let data = program.path().join("data");
        std::fs::create_dir_all(data.join("backups")).unwrap();
        std::fs::write(program.path().join("fuyu-portable.txt"), "").unwrap();
        std::fs::write(data.join("todos.json"), "[]").unwrap();
        let blocked = data.join("backups/legacy-sources");
        std::fs::write(&blocked, "blocked").unwrap();
        let places = Places { data, plugins: None };
        let install = Install { program: Some(program.path().to_owned()), knows_portable: true, ..Install::default() };
        assert_eq!(opening(&places, &install).unwrap_err().0, Word::NotOpenedNoBackup);
        std::fs::remove_file(&blocked).unwrap();
        opening(&places, &install).unwrap();
        assert!(blocked.join("sources.json").is_file());
    }

    #[test]
    fn the_first_window_uses_the_restored_language_ahead_of_the_old_language() {
        use app_shell_core::settings::Language;
        use app_market::backup::Reason;
        let folder = tempfile::tempdir().unwrap();
        let home = tempfile::tempdir().unwrap();
        let places = Places { data: folder.path().to_path_buf(), plugins: None };
        let install = Install { asked: Some(home.path().to_string_lossy().into_owned()), ..Install::default() };
        let mut document = app_migrate::settings::Document::empty("");
        document.set("fuyu-locale", "en");
        let old = home.path().join("settings.json");
        let bytes = document.to_bytes().unwrap();
        std::fs::write(&old, &bytes).unwrap();
        opening(&places, &install).unwrap();
        assert_eq!(crate::tastes::language_in(&places.settings()), Language::English);
        std::fs::write(places.settings(), r#"{"language":"chinese"}"#).unwrap();
        let backups = Backups::new(&places.data, &os::room);
        let name = backups.make(VERSION, Reason::Asked, None).unwrap();
        backups.ask_restore(&name).unwrap();
        std::fs::write(places.settings(), "{}").unwrap();
        opening(&places, &install).unwrap();
        assert_eq!(crate::tastes::language_in(&places.settings()), Language::Chinese);
        assert_eq!(std::fs::read(&old).unwrap(), bytes);
    }

    #[test]
    fn restoring_a_backup_without_a_language_keeps_the_system_language() {
        use app_shell_core::settings::Language;
        use app_market::backup::Reason;
        let folder = tempfile::tempdir().unwrap();
        let home = tempfile::tempdir().unwrap();
        let places = Places { data: folder.path().to_path_buf(), plugins: None };
        let install = Install { asked: Some(home.path().to_string_lossy().into_owned()), ..Install::default() };
        let mut document = app_migrate::settings::Document::empty("");
        document.set("fuyu-locale", "en");
        let old = home.path().join("settings.json");
        let bytes = document.to_bytes().unwrap();
        std::fs::write(&old, &bytes).unwrap();
        std::fs::create_dir_all(places.engine()).unwrap();
        std::fs::write(places.settings(), "{}").unwrap();
        let backups = Backups::new(&places.data, &os::room);
        let name = backups.make(VERSION, Reason::Asked, None).unwrap();
        backups.ask_restore(&name).unwrap();
        std::fs::write(places.settings(), r#"{"language":"english"}"#).unwrap();
        opening(&places, &install).unwrap();
        assert_eq!(crate::tastes::language_in(&places.settings()), Language::System);
        assert_eq!(std::fs::read(&old).unwrap(), bytes);
    }

    #[test]
    fn repeated_legacy_warnings_do_not_block_a_pending_move() {
        let old = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let places = Places { data: data.path().to_owned(), plugins: None };
        let install = Install { asked: Some(old.path().display().to_string()), ..Install::default() };
        let todo = old.path().join("todos.json");
        std::fs::write(&todo, "[1]").unwrap();
        opening(&places, &install).unwrap();
        std::fs::write(todo, "[2]").unwrap();
        for _ in 0..2 {
            let start = opening(&places, &install).unwrap();
            assert!(start.may_move && start.notices.iter().any(|note| note.title == Word::OldChanged));
        }
        std::fs::write(places.data.join("backups/legacy-sources/sources.json"), "{").unwrap();
        let start = opening(&places, &install).unwrap();
        assert!(start.may_move && start.notices.iter().any(|note| note.title == Word::OldUnchecked));
    }

    #[test]
    fn daily_and_exit_copies_stay_out_of_the_old_restore_queue() {
        let home = tempfile::tempdir().unwrap();
        let destination = tempfile::tempdir().unwrap();
        let work = Return {
            home: home.path().to_owned(),
            data: destination.path().to_owned(),
            destination: destination.path().to_owned(),
            busy: Mutex::new(()),
        };
        let _ = work.save(false);
        let now = jiff::Timestamp::now().as_millisecond() as u64;
        assert!(legacy_backup::remaining_ms(destination.path(), now) > 0);
        std::fs::write(home.path().join("settings.json"), r#"{"app":"fuyu","version":1,"keys":{"fuyu-locale":"en"}}"#).unwrap();
        let _ = work.save(true);
        let backups = std::fs::read_dir(destination.path().join("backups")).unwrap();
        assert!(backups.flatten().any(|entry| std::fs::read_to_string(entry.path().join("files/settings.json"))
            .is_ok_and(|text| text.contains("fuyu-locale"))));
        assert!(!home.path().join("backups").exists());
    }

    #[test]
    fn a_usual_start_says_nothing_and_trouble_says_why() {
        assert_eq!(said(&Opening::default()), []);
        let well = Opening { restored: None, made: Some(Ok("x".into())) };
        assert_eq!(said(&well), []);
        let well = Opening { restored: Some(Ok("x".into())), made: None };
        assert_eq!(said(&well), [Said { title: Word::Restored, body: None }]);
        let odd = Opening { restored: Some(Err(Trouble::Damaged("a".into()))), made: Some(Err(Trouble::NoRoom { short: 1 })) };
        let restored = Said { title: Word::NotRestored, body: Some(Word::BackupIsDamaged) };
        assert_eq!(said(&odd), [restored, Said { title: Word::NotBackedUp, body: Some(Word::DiskIsFull) }]);
    }

    #[test]
    fn there_is_some_room_here_and_a_missing_folder_is_an_error() {
        let folder = tempfile::tempdir().unwrap();
        assert!(os::room(folder.path()).unwrap() > 0);
        assert!(os::room(&folder.path().join("nowhere")).is_err());
    }

    #[test]
    fn a_new_folder_opens_without_a_word_and_data_of_before_is_backed_up_once() {
        let folder = tempfile::tempdir().unwrap();
        let places = Places { data: folder.path().to_owned(), plugins: None };
        assert_eq!(opening(&places, &Install::default()), Ok(Startup { notices: Vec::new(), may_move: true }));
        assert!(Backups::new(&places.data, &os::room).list().is_empty());
        std::fs::remove_dir_all(places.data.join("backups")).unwrap();
        std::fs::create_dir_all(places.engine()).unwrap();
        std::fs::write(places.settings(), "{}").unwrap();
        for _ in 0..2 {
            assert_eq!(opening(&places, &Install::default()), Ok(Startup { notices: Vec::new(), may_move: true }));
            assert_eq!(Backups::new(&places.data, &os::room).list().len(), 1);
        }
    }
}
