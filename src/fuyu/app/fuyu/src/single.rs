use std::{
    fs::{self, File, OpenOptions, TryLockError},
    io::{self, Read, Write},
    path::Path,
    sync::{Arc, atomic::{AtomicBool, Ordering}},
    time::{Duration, Instant},
};

use crate::{
    goodbye::Step,
    places::Places,
    start::{self, Asks, Start, Why},
};

#[cfg_attr(windows, path = "line/win.rs")]
#[cfg_attr(target_os = "macos", path = "line/mac.rs")]
mod line;

pub use line::{OldName, hear_the_old};

const LONGEST: u64 = 256 * 1024;
const PAUSE: Duration = Duration::from_millis(50);
const OLD_IDENTITY: &str = "com.tixxin.fuyu";

pub type Handed = Arc<dyn Fn(Asks) + Send + Sync>;

#[derive(Debug)]
pub enum Turn {
    Mine(File),
    Handed,
    Taken,
}

fn try_lock(data: &Path) -> io::Result<Option<File>> {
    fs::create_dir_all(data)?;
    let file = OpenOptions::new().create(true).truncate(false).write(true).open(data.join("fuyu.lock"))?;
    match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(error)) => Err(error),
    }
}

pub fn take_turn(places: &Places, asks: Option<&Asks>, patience: Duration) -> io::Result<Turn> {
    let begun = Instant::now();
    loop {
        if let Some(file) = try_lock(&places.data)? {
            return Ok(Turn::Mine(file));
        }
        if let Some(asks) = asks
            && serde_json::to_vec(asks).map_err(io::Error::other).and_then(|bytes| line::call(places)?.write_all(&bytes)).is_ok()
        {
            return Ok(Turn::Handed);
        }
        if begun.elapsed() >= patience {
            return Ok(Turn::Taken);
        }
        std::thread::sleep(PAUSE);
    }
}

pub enum Old {
    Gone(Option<line::Kept>),
    StillOpen,
}

pub fn old_name(identity: &str) -> Option<line::OldName> {
    (identity == OLD_IDENTITY).then(|| line::old_name(identity))
}

pub fn is_free(name: &OldName) -> bool {
    !matches!(line::claim(name), Ok(None))
}

pub fn wait_out_the_old(name: &line::OldName, patience: Duration) -> Old {
    let begun = Instant::now();
    loop {
        match line::claim(name) {
            Ok(Some(kept)) => return Old::Gone(Some(kept)),
            Ok(None) if begun.elapsed() >= patience => return Old::StillOpen,
            Ok(None) => std::thread::sleep(PAUSE),
            Err(error) => {
                log::warn!("an old version started later will not be kept out: {error}");
                return Old::Gone(None);
            }
        }
    }
}

fn asks_of_the_old<'a>(from: &str, words: impl Iterator<Item = &'a str>) -> Option<Asks> {
    match start::read(words.skip(1).map(str::to_owned), Path::new(from)) {
        Start::Main { why: Why::Asked, asks, .. } => Some(asks),
        _ => None,
    }
}

fn hear(caller: impl Read, handed: &Handed) {
    let mut bytes = Vec::new();
    if caller.take(LONGEST + 1).read_to_end(&mut bytes).is_err() || bytes.len() as u64 > LONGEST {
        return log::warn!("a second start said something unreadable");
    }
    match serde_json::from_slice(&bytes) {
        Ok(asks) => handed(asks),
        Err(error) => log::warn!("a second start said something unreadable: {error}"),
    }
}

pub fn answer_the_door(places: &Places, handed: Handed) -> io::Result<Step> {
    let mut door = line::Door::open(places)?;
    let shut = Arc::new(AtomicBool::new(false));
    let is_shut = Arc::clone(&shut);
    std::thread::Builder::new().name("door".into()).spawn(move || {
        while !is_shut.load(Ordering::SeqCst) {
            match door.next() {
                Ok(_) if is_shut.load(Ordering::SeqCst) => return,
                Ok(caller) => {
                    let handed = Arc::clone(&handed);
                    drop(std::thread::Builder::new().name("caller".into()).spawn(move || hear(caller, &handed)));
                }
                Err(error) => {
                    log::warn!("the door for a second start is stuck: {error}");
                    std::thread::sleep(Duration::from_secs(1));
                }
            }
        }
    })?;
    let places = places.clone();
    Ok(Box::new(move || {
        shut.store(true, Ordering::SeqCst);
        drop(line::call(&places));
    }))
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use super::*;

    fn asks(link: &str) -> Asks {
        Asks { links: vec![link.to_owned()], ..Asks::default() }
    }

    #[test]
    fn the_second_one_hands_over_what_it_was_asked() {
        let folder = tempfile::tempdir().unwrap();
        let places = Places { data: folder.path().join("data"), plugins: None };
        let mine = take_turn(&places, None, Duration::ZERO).unwrap();
        assert!(matches!(mine, Turn::Mine(_)));
        let (give, take) = mpsc::channel();
        let _shut = answer_the_door(&places, Arc::new(move |asks| drop(give.send(asks)))).unwrap();
        for link in ["fuyu://one", "fuyu://two"] {
            assert!(matches!(take_turn(&places, Some(&asks(link)), Duration::from_secs(5)).unwrap(), Turn::Handed));
            assert_eq!(take.recv_timeout(Duration::from_secs(5)).unwrap(), asks(link));
        }
    }

    #[test]
    fn one_that_is_leaving_lets_the_next_one_take_over() {
        let folder = tempfile::tempdir().unwrap();
        let places = Places { data: folder.path().to_path_buf(), plugins: None };
        let mine = take_turn(&places, None, Duration::ZERO).unwrap();
        let (give, take) = mpsc::channel();
        let shut = answer_the_door(&places, Arc::new(move |asks| drop(give.send(asks)))).unwrap();
        shut();
        take.recv_timeout(Duration::from_secs(5)).unwrap_err();
        assert!(matches!(take_turn(&places, Some(&asks("fuyu://late")), Duration::ZERO).unwrap(), Turn::Taken));
        drop(mine);
        assert!(matches!(take_turn(&places, Some(&asks("fuyu://late")), Duration::ZERO).unwrap(), Turn::Mine(_)));
    }

    #[test]
    fn only_the_released_identity_minds_the_old_version() {
        assert!(old_name(OLD_IDENTITY).is_some());
        for beside in ["com.tixxin.fuyu-next", "com.tixxin.fuyu-next.dev", "com.tixxin.fuyu.lane-1", ""] {
            assert!(old_name(beside).is_none(), "{beside}");
        }
    }

    #[test]
    fn a_caller_who_already_left_is_still_heard() {
        let folder = tempfile::tempdir().unwrap();
        let places = Places { data: folder.path().to_path_buf(), plugins: None };
        let mut door = line::Door::open(&places).unwrap();
        for word in ["first", "second"] {
            line::call(&places).unwrap().write_all(word.as_bytes()).unwrap();
            assert_eq!(io::read_to_string(door.next().unwrap()).unwrap(), word);
        }
    }

    #[test]
    fn one_that_was_reopened_waits_and_then_leaves_quietly() {
        let folder = tempfile::tempdir().unwrap();
        let places = Places { data: folder.path().to_path_buf(), plugins: None };
        let mine = take_turn(&places, None, Duration::ZERO).unwrap();
        assert!(matches!(take_turn(&places, None, Duration::from_millis(120)).unwrap(), Turn::Taken));
        let ends = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(200));
            drop(mine);
        });
        assert!(matches!(take_turn(&places, None, Duration::from_secs(5)).unwrap(), Turn::Mine(_)));
        ends.join().unwrap();
    }

    #[test]
    fn nonsense_at_the_door_is_ignored() {
        let (give, take) = mpsc::channel();
        let handed: Handed = Arc::new(move |asks| drop(give.send(asks)));
        hear(&b"{"[..], &handed);
        hear(io::repeat(b' '), &handed);
        hear(&b"{}"[..], &handed);
        assert_eq!(take.try_iter().collect::<Vec<_>>(), [Asks::default()]);
    }
}
