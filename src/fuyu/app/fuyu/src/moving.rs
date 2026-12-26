use std::{
    ffi::OsString,
    path::{Path, PathBuf},
};

use app_kernel::home::Source;
use app_market::moving::{Moves, Trouble, Turned};

use crate::{backup::{self, Said}, disk, parting, places::Places, words::Word};

fn why(trouble: &Trouble) -> Word {
    match trouble {
        Trouble::NoRoom { .. } => Word::DiskIsFull,
        Trouble::InUse => Word::FolderInUse,
        Trouble::Network => Word::OnTheNetwork,
        Trouble::Failed(_) => Word::SeeLog,
        _ => Word::FolderWillNotDo,
    }
}

fn theirs(read: impl Fn(&str) -> Option<OsString>, beside: Option<&Path>) -> Vec<PathBuf> {
    let names = ["SYSTEMROOT", "PROGRAMFILES", "PROGRAMFILES(X86)", "PROGRAMDATA"];
    let known = names.iter().filter_map(|name| read(name)).map(PathBuf::from);
    let mac = ["/System", "/Library", "/Applications", "/usr", "/bin", "/sbin", "/private/etc"];
    let mac = mac.iter().filter(|_| cfg!(target_os = "macos")).map(PathBuf::from);
    let beside = beside.map(Path::to_owned);
    known.chain(mac).chain(beside).filter(|path| path.is_absolute()).collect()
}

fn with_moves<T>(
    places: &Places,
    read: impl Fn(&str) -> Option<OsString>,
    beside: Option<&Path>,
    work: impl FnOnce(&Moves<'_>) -> T,
) -> Result<T, Trouble> {
    let located = Places::locate(&read, beside).map_err(|_| Trouble::Fixed)?;
    let notes = Places::usual(&read).ok_or(Trouble::Fixed)?;
    if located.places.data != places.data {
        return Err(Trouble::InUse);
    }
    let moves = Moves {
        data: &places.data,
        notes: &notes,
        is_fixed: matches!(located.source, Source::Asked | Source::Portable),
        not_these: &parting::collect_protected_roots(&read, beside),
        not_inside: &theirs(&read, beside),
        disk: &disk::kind,
        room: &backup::room,
        beat: &|_| {},
    };
    Ok(work(&moves))
}

#[allow(dead_code)]
pub fn request(places: &Places, target: Option<(&Path, app_market::moving::Agreed)>) -> Result<(), Trouble> {
    let program = std::env::current_exe().map_err(|error| Trouble::Failed(error.to_string()))?;
    with_moves(places, |name| std::env::var_os(name), program.parent(), |moves| match target {
        Some((path, agreed)) => moves.ask(path, agreed),
        None => moves.cancel(),
    })?
}

fn turn(places: &Places, read: impl Fn(&str) -> Option<OsString>, beside: Option<&Path>) -> Option<Result<Turned, Trouble>> {
    with_moves(places, read, beside, |moves| moves.before_opening()).ok().flatten()
}

pub enum Opening {
    Here(Option<Said>),
    Again,
}

pub fn before_opening(places: &Places, beside: Option<&Path>) -> Opening {
    let begun = std::time::Instant::now();
    match turn(places, |name| std::env::var_os(name), beside) {
        None => Opening::Here(None),
        Some(Ok(Turned::Arrived)) => {
            log::info!("the data is in its new folder now");
            Opening::Here(Some(Said { title: Word::Moved, body: None }))
        }
        Some(Ok(Turned::OpenAgain)) => {
            log::info!("the data was copied to its new folder in {} ms", begun.elapsed().as_millis());
            Opening::Again
        }
        Some(Err(trouble)) => {
            log::error!("the data stays in its folder: {trouble}");
            Opening::Here(Some(Said { title: Word::NotMoved, body: Some(why(&trouble)) }))
        }
    }
}

#[cfg(test)]
mod tests {
    use app_kernel::home::POINTER;
    use app_market::moving::Agreed;

    use super::*;
    use crate::places::HOME;

    #[test]
    fn the_folder_changes_at_a_start_and_the_next_one_finds_it() {
        let home = tempfile::tempdir().unwrap();
        let chosen = home.path().join("chosen");
        let above = home.path().to_owned();
        let read = |name: &str| matches!(name, "APPDATA" | "HOME").then(|| above.clone().into_os_string());
        let find = || Places::find(read, None).unwrap();
        let usual = find();
        assert_eq!(Places::usual(read), Some(usual.data.clone()));
        std::fs::create_dir_all(usual.engine()).unwrap();
        std::fs::write(usual.settings(), "{}").unwrap();
        assert_eq!(turn(&usual, read, None), None);
        let moves = Moves { data: &usual.data, notes: &usual.data, is_fixed: false, not_these: &[], not_inside: &[], disk: &disk::kind, room: &backup::room, beat: &|_| {} };
        moves.ask(&chosen, Agreed { may_be_unplugged: true, ..Agreed::default() }).unwrap();
        assert_eq!(turn(&usual, read, None), Some(Ok(Turned::OpenAgain)));
        assert!(usual.data.join(POINTER).is_file() && usual.settings().is_file());
        let now = find();
        assert_eq!(now.data, chosen);
        assert_eq!(std::fs::read_to_string(now.settings()).unwrap(), "{}");
        assert_eq!(turn(&now, read, None), Some(Ok(Turned::Arrived)));
        assert_eq!(turn(&now, read, None), None);
    }

    #[test]
    fn a_folder_given_from_outside_does_not_move() {
        let home = tempfile::tempdir().unwrap();
        let given = home.path().join("given");
        std::fs::create_dir_all(&given).unwrap();
        let above = home.path().to_owned();
        let read = |name: &str| match name {
            HOME => Some(given.clone().into_os_string()),
            "APPDATA" | "HOME" => Some(above.clone().into_os_string()),
            _ => None,
        };
        let places = Places::find(read, None).unwrap();
        let notes = Places::usual(read).unwrap();
        let moves = Moves { data: &places.data, notes: &notes, is_fixed: false, not_these: &[], not_inside: &[], disk: &disk::kind, room: &backup::room, beat: &|_| {} };
        moves.ask(&home.path().join("chosen"), Agreed { may_be_unplugged: true, ..Agreed::default() }).unwrap();
        assert_eq!(turn(&places, read, None), Some(Err(Trouble::Fixed)));
        assert!(!home.path().join("chosen").exists());
    }
}
