#[cfg_attr(windows, path = "backup/win.rs")]
#[cfg_attr(target_os = "macos", path = "backup/mac.rs")]
mod os;
mod busy;
mod desk;

pub use busy::while_busy;
pub use desk::{Doors, serve};
pub use os::room;

use app_market::backup::{Backup, Backups, Opening, Stuck, Trouble};

use crate::{places::Places, words::{Lang, Word}};

const VERSION: &str = env!("CARGO_PKG_VERSION");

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

pub fn before_opening(places: &Places) -> Result<Vec<Said>, Stuck> {
    let begun = std::time::Instant::now();
    let opening = Backups::new(&places.data, &os::room).before_opening(VERSION)?;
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
    Ok(said(&opening))
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert_eq!(before_opening(&places), Ok(Vec::new()));
        assert!(Backups::new(&places.data, &os::room).list().is_empty());
        std::fs::remove_dir_all(places.data.join("backups")).unwrap();
        std::fs::create_dir_all(places.engine()).unwrap();
        std::fs::write(places.settings(), "{}").unwrap();
        for _ in 0..2 {
            assert_eq!(before_opening(&places), Ok(Vec::new()));
            assert_eq!(Backups::new(&places.data, &os::room).list().len(), 1);
        }
    }
}
