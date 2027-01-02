use std::{
    fs,
    sync::{Arc, Mutex},
};

use super::*;
use crate::{
    Code,
    confine::{Confine, USER_HOME},
    path::to_slash,
    test_dir::TestDir,
    trace::{Trace, What},
};

fn places(dir: &TestDir) -> (Places, Arc<Mutex<Vec<String>>>) {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let heard = Arc::clone(&seen);
    let folder = dir.join("data");
    let places = Places::new(
        Arc::new(move |plugin: &str| folder.join(plugin)),
        Arc::new(move |trace: Trace| {
            assert_eq!(trace.what, What::OutsideFile);
            heard
                .lock()
                .unwrap()
                .push(format!("{} {}", trace.plugin, trace.detail));
        }),
    );
    (places, seen)
}

#[cfg(windows)]
fn link_dir(at: &Path, to: &Path) {
    let made = std::process::Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .args([at, to])
        .output()
        .unwrap();
    assert!(made.status.success(), "{made:?}");
}

#[cfg(unix)]
fn link_dir(at: &Path, to: &Path) {
    std::os::unix::fs::symlink(to, at).unwrap();
}

#[test]
fn only_what_is_outside_the_data_folder_is_written_down() {
    let dir = TestDir::new("place-outside");
    let (places, seen) = places(&dir);
    let other = dir.join("other");
    fs::create_dir_all(&other).unwrap();
    let real_other = files::real(&other).unwrap();

    let own = places.reach("a", "notes/x.txt", Touch::Read).unwrap();
    assert!(
        !own.outside && own.path.ends_with("data/a/notes/x.txt"),
        "{own:?}"
    );
    let full = places
        .reach("a", &to_slash(&own.path), Touch::Read)
        .unwrap();
    assert!(!full.outside);
    assert!(seen.lock().unwrap().is_empty());

    fs::write(other.join("y"), "").unwrap();
    let absent = places.reach("a", "../../other/none", Touch::Read).unwrap();
    assert!(absent.outside);
    assert!(seen.lock().unwrap().is_empty());
    let climbed = places.reach("a", "../../other/y", Touch::Read).unwrap();
    assert!(climbed.outside, "{climbed:?}");
    let theirs = places.reach("a", "../b/z", Touch::Write).unwrap();
    assert!(theirs.outside);
    link_dir(&dir.join("data").join("a").join("door"), &other);
    let through = places.reach("a", "door/y", Touch::Delete).unwrap();
    assert_eq!(
        (through.outside, &through.path),
        (true, &real_other.join("y"))
    );
    let link = places.reach("a", "door", Touch::Read).unwrap();
    assert!(!link.outside, "the link itself is in the folder");
    let followed = places.follow("a", "door", Touch::Read).unwrap();
    assert_eq!(
        (followed.outside, followed.path),
        (true, real_other.clone())
    );
    assert_eq!(
        seen.lock().unwrap().last().unwrap(),
        &format!("a read {}", to_slash(&real_other))
    );
    assert_eq!(seen.lock().unwrap().len(), 4);

    assert!(
        !places
            .reach("", &to_slash(&other), Touch::Write)
            .unwrap()
            .outside
    );
    assert_eq!(seen.lock().unwrap().len(), 4);
}

#[test]
fn a_path_that_means_nothing_is_refused() {
    let dir = TestDir::new("place-bad");
    let (places, _) = places(&dir);
    for (owner, path) in [("a", ""), ("a", "x\0y"), ("", "relative")] {
        assert_eq!(
            places.reach(owner, path, Touch::Read).unwrap_err().code,
            Code::Invalid,
            "{path:?}"
        );
    }
    if cfg!(windows) {
        for path in ["/no/drive", "C:drive-relative"] {
            assert_eq!(
                places.reach("a", path, Touch::Read).unwrap_err().code,
                Code::Invalid,
                "{path}"
            );
        }
    }
}

#[test]
fn a_drive_stays_a_drive_when_looked_up() {
    let dir = TestDir::new("place-drive");
    let (places, _) = places(&dir);
    let drive = if cfg!(windows) { "C:/" } else { "/" };
    assert_eq!(
        places
            .reach("a", drive, Touch::Read)
            .unwrap()
            .path
            .file_name(),
        None
    );
}

#[test]
fn a_confined_place_reads_anything_and_changes_only_its_own() {
    let dir = TestDir::new("place-confined");
    let (places, seen) = places(&dir);
    let other = dir.join("other");
    fs::create_dir_all(&other).unwrap();
    let theirs = to_slash(&other.join("settings.json"));
    let home = dir.join("home");
    let given = home.clone();
    let confine = Confine::read(
        move |name| (name == USER_HOME).then(|| given.clone().into_os_string()),
        false,
    );
    let places = places.confined(confine);

    fs::write(other.join("settings.json"), "").unwrap();
    places.reach("one", &theirs, Touch::Read).expect("read");
    for touch in [Touch::Write, Touch::Delete] {
        let refused = places.reach("one", &theirs, touch).expect_err("theirs");
        assert!(refused.to_string().contains(USER_HOME), "{refused}");
    }
    assert_eq!(seen.lock().unwrap().len(), 1, "only the read is written down");
    places.reach("one", "kept.json", Touch::Write).expect("its own");
    let under = to_slash(&home.join(".claude").join("settings.json"));
    places.reach("one", &under, Touch::Write).expect("the given home");
    places.reach("", &theirs, Touch::Write).expect("the main program");
}

#[cfg(not(windows))]
#[test]
fn a_path_written_with_disk_is_that_path_and_not_a_name_in_the_data_folder() {
    let dir = TestDir::new("place-disk");
    let (places, seen) = places(&dir);
    let theirs = files::real(dir.path()).unwrap().join("theirs");
    let written = format!("disk:{}", to_slash(&theirs));
    let reached = places.reach("a", &written, Touch::Write).unwrap();
    assert_eq!((reached.path, reached.outside), (theirs, true));
    assert_eq!(seen.lock().unwrap().len(), 1);
}

#[test]
fn climbing_past_a_missing_folder_behind_a_link_still_reaches_outside() {
    let dir = TestDir::new("place-link-climb");
    let (places, seen) = places(&dir);
    let other = dir.join("other");
    fs::create_dir_all(&other).unwrap();
    let real_other = files::real(&other).unwrap();
    fs::write(other.join("a.pdf"), "secret").unwrap();
    let data = places.data_folder("a").unwrap();
    link_dir(&data.join("door"), &other);

    assert_eq!(
        resolved(&data.join("door").join("no_dir").join("..")),
        real_other
    );

    let through = places
        .reach("a", "door/no_dir/../a.pdf", Touch::Delete)
        .unwrap();
    assert_eq!(
        (through.outside, &through.path),
        (true, &real_other.join("a.pdf"))
    );
    assert_eq!(seen.lock().unwrap().len(), 1);

    let parent = places.reach("a", "door/no_dir/..", Touch::Delete).unwrap();
    if cfg!(windows) {
        assert_eq!((parent.outside, &parent.path), (false, &data.join("door")));
    } else {
        assert_eq!((parent.outside, &parent.path), (true, &real_other));
        assert_eq!(seen.lock().unwrap().len(), 2);
    }
}
