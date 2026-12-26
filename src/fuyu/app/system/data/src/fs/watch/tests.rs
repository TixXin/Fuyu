use std::{
    sync::Arc,
    task::Poll,
    thread,
    time::{Duration, Instant},
};

use app_system_base::{
    Code,
    blob::Blobs,
    flow::{Heard, begin},
    ledger::InMemory,
    place::Places,
    test_dir::TestDir,
    trace::silent,
};

use super::*;

const LIMIT: Duration = Duration::from_secs(10);

fn files(dir: &TestDir) -> Fs {
    let data = dir.join("data");
    let places = Places::new(Arc::new(move |plugin: &str| data.join(plugin)), silent());
    let blobs = Blobs::new(dir.join("spill"), places.clone());
    fs::create_dir_all(dir.join("data").join("a")).unwrap();
    Fs::new(places, blobs, Arc::new(InMemory::default()))
}

fn until(mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + LIMIT;
    while !done() {
        assert!(Instant::now() < deadline, "it did not happen");
        thread::sleep(Duration::from_millis(5));
    }
}

fn subscribe(fs: &Fs, path: &str, recursive: bool, heard: &Heard) -> Flow {
    let ready = || fs.watches().values().filter(|one| one.ready).count();
    let before = ready();
    let watch = Watch {
        path: path.into(),
        recursive,
    };
    let mut flow = fs.watch("a", watch, heard.out());
    assert!(begin(&mut flow).is_pending());
    until(|| ready() > before);
    flow
}

#[derive(Default)]
struct Told {
    changes: Vec<(String, ChangeKind, bool)>,
    gone: bool,
}

impl Told {
    fn take(&mut self, heard: &Heard) {
        for value in heard.take() {
            let changed: Changed = serde_json::from_value(value).unwrap();
            self.gone |= changed.gone;
            let all = changed.changes.into_iter();
            self.changes
                .extend(all.map(|change| (change.path, change.kind, change.dir)));
        }
    }

    fn wait_for(&mut self, heard: &Heard, path: &str, kind: ChangeKind) {
        until(|| {
            self.take(heard);
            self.changes
                .iter()
                .any(|(found, what, _)| found == path && *what == kind)
        });
    }
}

#[test]
fn a_watch_says_which_file_changed_and_how() {
    let dir = TestDir::new("watch-folder");
    let fs = files(&dir);
    let root = dir.join("data").join("a");
    fs::create_dir_all(root.join("sub")).unwrap();
    fs::write(root.join("old"), "1").unwrap();
    let (heard, mut told) = (Heard::default(), Told::default());
    let flow = subscribe(&fs, ".", true, &heard);

    fs::write(root.join("new"), "1").unwrap();
    told.wait_for(&heard, "new", ChangeKind::Created);
    fs::write(root.join("old"), "22").unwrap();
    told.wait_for(&heard, "old", ChangeKind::Modified);
    fs::write(root.join("sub").join("deep"), "1").unwrap();
    told.wait_for(&heard, "sub/deep", ChangeKind::Created);
    fs::rename(root.join("new"), root.join("renamed")).unwrap();
    told.wait_for(&heard, "renamed", ChangeKind::Created);
    told.wait_for(&heard, "new", ChangeKind::Removed);
    fs::remove_file(root.join("sub").join("deep")).unwrap();
    fs::remove_dir(root.join("sub")).unwrap();
    told.wait_for(&heard, "sub", ChangeKind::Removed);
    assert!(
        told.changes
            .contains(&("sub".into(), ChangeKind::Removed, true))
    );
    let folder_touched = told
        .changes
        .iter()
        .any(|(path, kind, _)| path == "sub" && *kind == ChangeKind::Modified);
    assert!(!folder_touched, "a folder is never merely modified");
    drop(flow);
    assert!(fs.watches().is_empty());
}

#[test]
fn a_burst_of_changes_is_told_together() {
    let dir = TestDir::new("watch-burst");
    let fs = files(&dir);
    let root = dir.join("data").join("a");
    let heard = Heard::default();
    let _flow = subscribe(&fs, ".", false, &heard);

    for index in 0..40 {
        fs::write(root.join(format!("{index}")), "1").unwrap();
    }
    let (mut messages, mut changes) = (0, 0);
    until(|| {
        for value in heard.take() {
            let changed: Changed = serde_json::from_value(value).unwrap();
            messages += 1;
            changes += changed
                .changes
                .iter()
                .filter(|change| change.kind == ChangeKind::Created)
                .count();
        }
        changes == 40
    });
    assert!(messages < 10, "{messages} messages for one burst");
}

#[test]
fn one_file_can_be_watched_before_it_exists() {
    let dir = TestDir::new("watch-file");
    let fs = files(&dir);
    let root = dir.join("data").join("a");
    let (heard, mut told) = (Heard::default(), Told::default());
    let written = to_slash(&root.join("wanted"));
    let _flow = subscribe(&fs, &written, false, &heard);

    fs::write(root.join("other"), "1").unwrap();
    fs::write(root.join("wanted"), "1").unwrap();
    told.wait_for(&heard, &written, ChangeKind::Created);
    fs::remove_file(root.join("wanted")).unwrap();
    told.wait_for(&heard, &written, ChangeKind::Removed);
    assert!(told.changes.iter().all(|(path, ..)| *path == written));
}

#[cfg(not(windows))]
#[test]
fn a_watch_asked_with_disk_names_the_changes_as_it_was_asked() {
    let dir = TestDir::new("watch-disk");
    let fs = files(&dir);
    let root = dir.join("data").join("a");
    let (heard, mut told) = (Heard::default(), Told::default());
    let written = format!("disk:{}", to_slash(&root));
    let _flow = subscribe(&fs, &written, false, &heard);

    fs::write(root.join("new"), "1").unwrap();
    told.wait_for(&heard, &format!("{written}/new"), ChangeKind::Created);
}

#[test]
fn only_the_first_level_is_watched_unless_asked_and_a_lost_folder_ends_it() {
    let dir = TestDir::new("watch-gone");
    let fs = files(&dir);
    let root = dir.join("data").join("a").join("w");
    fs::create_dir_all(root.join("sub")).unwrap();
    let (heard, mut told) = (Heard::default(), Told::default());
    let mut flow = subscribe(&fs, "w/", false, &heard);

    fs::write(root.join("sub").join("deep"), "1").unwrap();
    fs::write(root.join("near"), "1").unwrap();
    told.wait_for(&heard, "w/near", ChangeKind::Created);
    assert!(!told.changes.iter().any(|(path, ..)| path.ends_with("deep")));
    fs::remove_file(root.join("sub").join("deep")).unwrap();
    fs::remove_dir(root.join("sub")).unwrap();
    fs::remove_file(root.join("near")).unwrap();
    fs::remove_dir(&root).unwrap();
    until(|| {
        told.take(&heard);
        told.gone
    });
    until(|| fs.watches().is_empty());
    until(|| match begin(&mut flow) {
        Poll::Ready(result) => {
            result.unwrap();
            true
        }
        Poll::Pending => false,
    });
    assert!(
        told.changes
            .contains(&("w/near".into(), ChangeKind::Removed, false))
    );
}

#[test]
fn a_change_the_system_never_reported_is_found_by_listing_again() {
    let dir = TestDir::new("watch-deaf");
    let root = dir.join("w");
    fs::create_dir_all(&root).unwrap();
    let heard = Heard::default();
    let target = Target::of(&root, false).unwrap();
    let stop = Stop::new().unwrap();
    let listener = Listener {
        stop: stop.clone(),
        scans: Scans::default(),
        seen: target
            .scan(&Seen::new(), &stop, |p| fs::read_dir(p))
            .unwrap(),
        target,
        asked: "w".into(),
        cost: Duration::ZERO,
        out: heard.out(),
    };
    let ears = Ears::deaf(&stop);
    let running = thread::spawn(move || listener.run(ears, Duration::from_millis(20)));
    fs::write(root.join("quiet"), "1").unwrap();
    Told::default().wait_for(&heard, "w/quiet", ChangeKind::Created);
    stop.set();
    running.join().unwrap().unwrap();
}

#[test]
fn watches_that_cannot_be_kept_are_refused_and_stopping_a_plugin_ends_them() {
    let dir = TestDir::new("watch-refused");
    let fs = files(&dir);
    let heard = Heard::default();
    let watch = Watch {
        path: "no/such/place".into(),
        recursive: false,
    };
    let mut flow = fs.watch("a", watch.clone(), heard.out());
    let mut refused = None;
    until(|| match begin(&mut flow) {
        Poll::Ready(answer) => {
            refused = answer.err();
            true
        }
        Poll::Pending => false,
    });
    assert_eq!(refused.unwrap().code, Code::NotFound.as_str());
    drop(flow);
    assert!(fs.watches().is_empty());

    let flows: Vec<Flow> = (0..MAX_WATCHES)
        .map(|_| subscribe(&fs, ".", false, &heard))
        .collect();
    let mut extra = fs.watch("a", watch, heard.out());
    let Poll::Ready(Err(full)) = begin(&mut extra) else {
        panic!("not refused at once");
    };
    assert_eq!(full.code, Code::Busy.as_str());
    fs.release("b");
    assert_eq!(fs.watches().len(), MAX_WATCHES);
    fs.release("a");
    assert!(fs.watches().is_empty());
    drop(flows);
}

#[test]
fn a_folder_that_grew_too_large_is_not_told_as_files_going_away() {
    let dir = TestDir::new("watch-grown");
    let make = |name: &str| fs::write(dir.join(name), name).unwrap();
    make("x");
    make("y");
    let mut target = Target::of(dir.path(), false).unwrap();
    target.most = 2;
    let heard = Heard::default();
    let stop = Stop::new().unwrap();
    let mut listener = Listener {
        scans: Scans::default(),
        asked: "folder".into(),
        seen: target
            .scan(&Seen::new(), &stop, |p| fs::read_dir(p))
            .unwrap(),
        stop,
        target,
        cost: Duration::ZERO,
        out: heard.out(),
    };
    for name in ["a", "b", "c", "d"] {
        make(name);
    }
    assert_eq!(listener.look().unwrap_err().code, Code::Busy);
    assert!(heard.take().is_empty());
    for name in ["b", "c", "d", "x"] {
        fs::remove_file(dir.join(name)).unwrap();
    }
    assert!(listener.look().unwrap());
    let mut told = Told::default();
    told.take(&heard);
    told.changes.sort_by(|one, two| one.0.cmp(&two.0));
    let expected = [
        ("folder/a".to_owned(), ChangeKind::Created, false),
        ("folder/x".to_owned(), ChangeKind::Removed, false),
    ];
    assert_eq!(told.changes, expected);
}

#[test]
fn an_unreadable_subtree_keeps_its_snapshot_while_other_changes_are_reported() {
    let dir = TestDir::new("watch-unreadable");
    fs::create_dir(dir.join("sub")).unwrap();
    fs::write(dir.join("sub/old"), "old").unwrap();
    let target = Target::of(dir.path(), true).unwrap();
    let stop = Stop::new().unwrap();
    let before = target
        .scan(&Seen::new(), &stop, |p| fs::read_dir(p))
        .unwrap();
    fs::write(dir.join("new"), "new").unwrap();
    let after = target
        .scan(&before, &stop, |path| {
            if path.ends_with("sub") {
                Err(io::ErrorKind::PermissionDenied.into())
            } else {
                fs::read_dir(path)
            }
        })
        .unwrap();
    let mut changes = Vec::new();
    differences(&before, &after, &stop, |path, kind, _| {
        changes.push((path.to_owned(), kind));
        Ok(())
    })
    .unwrap();
    assert_eq!(changes, [(PathBuf::from("new"), ChangeKind::Created)]);
}

#[test]
fn stopping_during_a_scan_prevents_descent_and_late_delivery() {
    let dir = TestDir::new("watch-stop-scan");
    fs::create_dir(dir.join("sub")).unwrap();
    fs::write(dir.join("sub/child"), "x").unwrap();
    let target = Target::of(dir.path(), true).unwrap();
    let stop = Stop::new().unwrap();
    let heard = Heard::default();
    let seen = target
        .scan(&Seen::new(), &stop, |path| {
            assert!(!path.ends_with("sub"));
            stop.set();
            fs::read_dir(path)
        })
        .unwrap();
    assert!(seen.is_empty());
    let mut listener = Listener {
        stop,
        scans: Scans::default(),
        asked: "folder".into(),
        seen,
        target,
        cost: Duration::ZERO,
        out: heard.out(),
    };
    listener.tell(Vec::new(), true).unwrap();
    assert!(!listener.look().unwrap());
    assert!(heard.take().is_empty());
}
