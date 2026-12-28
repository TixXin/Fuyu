use std::{fs, path::Path, sync::Arc};

use app_system_base::{
    Code, blob::Blobs, ledger::InMemory, path::to_slash, place::Places, test_dir::TestDir,
};
use fuyu_system_data::fs::{Transfer, TransferPhase, TransferProgress};

use super::{Gauge, Instant, remove_sources, survey};
use crate::fs::Fs;

fn files(name: &str) -> (TestDir, Fs) {
    let dir = TestDir::new(name);
    let data = dir.join("data");
    let places = Places::new(
        Arc::new(move |plugin: &str| data.join(plugin)),
        Arc::new(|_| {}),
    );
    let blobs = Blobs::new(dir.join("spill"), places.clone());
    let fs = Fs::new(places, blobs, Arc::new(InMemory::default()));
    (dir, fs)
}

fn tree(root: &Path) {
    fs::create_dir_all(root.join("inner/empty")).unwrap();
    fs::write(root.join("one"), b"first").unwrap();
    fs::write(root.join("inner/two"), vec![7; 3 * 1024 * 1024]).unwrap();
}

fn ask(from: &Path, to: &Path) -> Transfer {
    Transfer::new(to_slash(from), to_slash(to))
}

fn names(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

#[test]
fn a_copy_keeps_the_source_and_never_writes_over_what_is_there() {
    let (dir, fs) = files("transfer-copy");
    let (from, to) = (dir.join("from"), dir.join("to"));
    tree(&from);
    let mut told = Vec::new();
    fs.transfer("a", &ask(&from, &to), &mut |progress| told.push(progress))
        .unwrap();
    assert_eq!(fs::read(to.join("one")).unwrap(), b"first");
    assert_eq!(fs::read(to.join("inner/two")).unwrap().len(), 3 * 1024 * 1024);
    assert!(to.join("inner/empty").is_dir() && from.join("one").exists());
    let last = told.last().unwrap();
    assert_eq!((last.phase, last.files, last.of_files), (TransferPhase::Done, 2, 2));
    fs::write(to.join("one"), b"theirs").unwrap();
    let again = fs.transfer("a", &ask(&from, &to), &mut |_| {}).unwrap_err();
    assert_eq!(again.code, Code::Invalid);
    let onto = ask(&from.join("one"), &to.join("one")).with_delete_source(true);
    assert_eq!(fs.transfer("a", &onto, &mut |_| {}).unwrap_err().code, Code::Invalid);
    assert_eq!(fs::read(to.join("one")).unwrap(), b"theirs");
    assert_eq!(fs::read(from.join("one")).unwrap(), b"first");
    let into = ask(&from, &from.join("inner/again"));
    assert_eq!(fs.transfer("a", &into, &mut |_| {}).unwrap_err().code, Code::Invalid);
}

#[test]
fn a_source_that_changes_while_it_is_copied_is_kept_and_nothing_is_left() {
    let (dir, fs) = files("transfer-changed");
    let (from, out) = (dir.join("from"), dir.join("out"));
    tree(&from);
    fs::create_dir(&out).unwrap();
    let mut change = |progress: TransferProgress| {
        if progress.phase == TransferPhase::Checking {
            fs::write(from.join("later"), b"new").unwrap();
        }
    };
    let failed = fs.transfer("a", &ask(&from, &out.join("to")), &mut change);
    assert_eq!(failed.unwrap_err().code, Code::Busy);
    assert_eq!(names(&out), Vec::<String>::new());
    assert_eq!(names(&from), ["inner", "later", "one"]);
}

#[test]
fn a_move_leaves_what_changed_or_arrived_after_the_copy() {
    let (dir, fs) = files("transfer-remove");
    let from = dir.join("from");
    tree(&from);
    let found = survey(&from, &fs.call).unwrap();
    fs::write(from.join("one"), b"edited since").unwrap();
    fs::write(from.join("inner/arrived"), b"new").unwrap();
    let mut told = |_: TransferProgress| {};
    let mut gauge = Gauge {
        told: &mut told,
        now: TransferProgress::new(TransferPhase::Removing),
        last: Instant::now(),
    };
    let kept = remove_sources(&from, &dir.join("to"), true, &found, &mut gauge);
    assert_eq!(kept.unwrap_err().code, Code::Busy);
    assert_eq!(fs::read(from.join("one")).unwrap(), b"edited since");
    assert_eq!(fs::read(from.join("inner/arrived")).unwrap(), b"new");
    assert!(!from.join("inner/two").exists() && !from.join("inner/empty").exists());
}

#[test]
fn a_move_on_one_drive_is_a_rename() {
    let (dir, fs) = files("transfer-rename");
    let (from, to) = (dir.join("from"), dir.join("to"));
    tree(&from);
    let mut told = Vec::new();
    let moved = ask(&from, &to).with_delete_source(true);
    fs.transfer("a", &moved, &mut |progress| told.push(progress.phase))
        .unwrap();
    assert_eq!(told, [TransferPhase::Done]);
    assert!(!from.exists() && to.join("inner/two").exists());
}
