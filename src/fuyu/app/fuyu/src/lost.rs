use std::{path::PathBuf, time::Duration};

use app_kernel::home::{POINTER, Source};

use crate::places::{Located, Missing, Places};

const PAUSE: Duration = Duration::from_millis(500);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Lost {
    Folder(PathBuf),
    Note(PathBuf),
}

fn holds_data(places: &Places) -> bool {
    places.engine().is_dir() || places.data.join(app_market::backup::FOLDER).is_dir()
}

fn lost(located: &Located) -> Option<Lost> {
    let data = &located.places.data;
    match located.source {
        Source::Pointed if !holds_data(&located.places) => Some(Lost::Folder(data.clone())),
        Source::AppData => {
            let note = data.join(POINTER);
            note.symlink_metadata().is_ok().then_some(Lost::Note(note))
        }
        _ => None,
    }
}

pub fn find(look: impl Fn() -> Result<Located, Missing>, mut patience: Duration, mut again: impl FnMut(&Lost) -> bool) -> Result<Option<Places>, Missing> {
    loop {
        let located = look()?;
        let Some(lost) = lost(&located) else {
            return Ok(Some(located.places));
        };
        if patience.is_zero() {
            if !again(&lost) {
                return Ok(None);
            }
        } else {
            let pause = patience.min(PAUSE);
            std::thread::sleep(pause);
            patience -= pause;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{ffi::OsString, fs, path::Path};

    use super::*;

    fn look(above: &Path) -> impl Fn() -> Result<Located, Missing> {
        let above = above.to_owned();
        move || Places::locate(|name| matches!(name, "APPDATA" | "HOME").then(|| OsString::from(&above)), None)
    }

    fn usual(above: &Path) -> PathBuf {
        look(above)().unwrap().places.data
    }

    #[test]
    fn a_disk_that_is_not_there_is_asked_about_and_nothing_is_made() {
        let home = tempfile::tempdir().unwrap();
        let (usual, away) = (usual(home.path()), home.path().join("away"));
        fs::create_dir_all(usual.join("engine")).unwrap();
        fs::write(usual.join(POINTER), serde_json::json!({ "home": away }).to_string()).unwrap();
        let mut asked = Vec::new();
        let gave_up = find(look(home.path()), Duration::ZERO, |lost| {
            asked.push(lost.clone());
            asked.len() < 3
        });
        assert_eq!(gave_up, Ok(None));
        assert_eq!(asked, vec![Lost::Folder(away.clone()); 3]);
        assert!(!away.exists());

        fs::create_dir_all(&away).unwrap();
        assert_eq!(find(look(home.path()), Duration::ZERO, |_| false), Ok(None), "an empty folder is not the data");
        let back = find(look(home.path()), Duration::ZERO, |_| fs::create_dir_all(away.join("engine")).is_ok());
        assert_eq!(back.unwrap().unwrap().data, away);
    }

    #[test]
    fn a_restore_that_stopped_halfway_goes_on() {
        let home = tempfile::tempdir().unwrap();
        let (usual, away) = (usual(home.path()), home.path().join("away"));
        fs::create_dir_all(&usual).unwrap();
        fs::create_dir_all(away.join("backups/.restoring/old/engine")).unwrap();
        fs::write(usual.join(POINTER), serde_json::json!({ "home": away }).to_string()).unwrap();
        assert_eq!(find(look(home.path()), Duration::ZERO, |_| panic!("asked")).unwrap().unwrap().data, away);
    }

    #[test]
    fn a_note_that_cannot_be_read_does_not_open_the_old_folder() {
        let home = tempfile::tempdir().unwrap();
        let usual = usual(home.path());
        fs::create_dir_all(usual.join("engine")).unwrap();
        let note = usual.join(POINTER);
        fs::write(&note, "{ broken").unwrap();
        let mut asked = None;
        assert_eq!(find(look(home.path()), Duration::ZERO, |lost| { asked = Some(lost.clone()); false }), Ok(None));
        assert_eq!(asked, Some(Lost::Note(note.clone())));
        fs::remove_file(&note).unwrap();
        assert_eq!(find(look(home.path()), Duration::ZERO, |_| false).unwrap().unwrap().data, usual);
    }

    #[test]
    fn a_new_computer_is_asked_nothing_and_a_slow_disk_is_waited_for() {
        let home = tempfile::tempdir().unwrap();
        let first = find(look(home.path()), Duration::ZERO, |_| panic!("asked"));
        let usual = first.unwrap().unwrap().data;
        assert!(!usual.exists());
        let late = home.path().join("late");
        fs::create_dir_all(&usual).unwrap();
        fs::write(usual.join(POINTER), serde_json::json!({ "home": late }).to_string()).unwrap();
        let comes = late.join("engine");
        let disk = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(200));
            fs::create_dir_all(comes).unwrap();
        });
        let found = find(look(home.path()), Duration::from_secs(30), |_| panic!("asked"));
        disk.join().unwrap();
        assert_eq!(found.unwrap().unwrap().data, late);
    }
}
