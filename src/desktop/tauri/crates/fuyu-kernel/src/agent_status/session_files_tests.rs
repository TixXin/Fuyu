use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicUsize, Ordering},
    time::{Duration, Instant, SystemTime},
};

use super::{project_files, ListedFile, TreeListing, FULL_RESCAN, HOT_WINDOW_MS};
use crate::agent_status::snapshot::system_time_to_unix_millis;
use fuyu_platform::platform::tree_watch::TreeWatch;

static LISTED: AtomicUsize = AtomicUsize::new(0);

fn counted_project_files(root: &Path) -> Vec<ListedFile> {
    LISTED.fetch_add(1, Ordering::SeqCst);
    project_files(root)
}

fn temp_root(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("fuyu-session-files-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    root
}

fn write_aged(path: &Path, age: Duration) {
    fs::write(path, "{}\n").unwrap();
    fs::File::options().write(true).open(path).unwrap().set_modified(SystemTime::now() - age).unwrap();
}

fn names(files: &[ListedFile]) -> Vec<String> {
    let mut names: Vec<String> = files.iter().map(|(path, _)| path.file_name().unwrap().to_string_lossy().into_owned()).collect();
    names.sort();
    names
}

#[test]
fn an_unchanged_tree_keeps_its_listing_and_a_due_or_changed_tree_is_listed_again() {
    let root = temp_root("reuse");
    let project = root.join("E--p");
    fs::create_dir_all(&project).unwrap();
    write_aged(&project.join("recent.jsonl"), Duration::from_secs(60));
    write_aged(&project.join("old.jsonl"), Duration::from_secs(3 * 60 * 60));
    let window = 2 * 60 * 60 * 1000;
    let now = || system_time_to_unix_millis(SystemTime::now()).unwrap();
    let start = Instant::now();
    let mut tree = TreeListing::default();
    let mut refresh = |changed: bool, after: Duration| tree.refresh(changed, start + after, &root, counted_project_files, now(), window);

    let first = refresh(false, Duration::ZERO);
    assert_eq!(names(&first), ["recent.jsonl"]);
    assert_eq!(LISTED.load(Ordering::SeqCst), 1);

    write_aged(&project.join("recent.jsonl"), Duration::from_secs(1));
    write_aged(&project.join("new.jsonl"), Duration::ZERO);
    write_aged(&project.join("old.jsonl"), Duration::ZERO);
    let kept = refresh(false, Duration::from_secs(1));
    assert_eq!(LISTED.load(Ordering::SeqCst), 1, "an unchanged tree is not listed again");
    assert_eq!(names(&kept), ["recent.jsonl"]);
    assert!(kept[0].1 > first[0].1, "files in the window are looked at again");

    fs::remove_file(project.join("recent.jsonl")).unwrap();
    assert!(refresh(false, Duration::from_secs(2)).is_empty());

    let due = refresh(false, FULL_RESCAN);
    assert_eq!(LISTED.load(Ordering::SeqCst), 2);
    assert_eq!(names(&due), ["new.jsonl", "old.jsonl"]);

    write_aged(&project.join("other.jsonl"), Duration::ZERO);
    assert_eq!(names(&refresh(false, FULL_RESCAN + Duration::from_secs(1))), ["new.jsonl", "old.jsonl"]);
    assert_eq!(names(&refresh(true, FULL_RESCAN + Duration::from_secs(2))), ["new.jsonl", "old.jsonl", "other.jsonl"]);
    assert_eq!(LISTED.load(Ordering::SeqCst), 3);
    fs::remove_dir_all(&root).ok();
}

#[test]
fn without_a_watch_every_scan_lists_the_tree() {
    let root = temp_root("unwatched");
    let window = 2 * 60 * 60 * 1000;
    let now = system_time_to_unix_millis(SystemTime::now()).unwrap();
    let mut tree = TreeListing::default();
    assert!(tree.recent(&root, project_files, now, window).is_empty());

    let project = root.join("E--p");
    fs::create_dir_all(&project).unwrap();
    write_aged(&project.join("a.jsonl"), Duration::ZERO);
    assert_eq!(names(&tree.recent(&root, project_files, now, window)), ["a.jsonl"]);
    fs::remove_dir_all(&root).ok();
}

#[test]
fn the_tree_watch_reports_a_new_file_deep_in_the_tree() {
    let root = temp_root("watch");
    let project = root.join("E--p");
    fs::create_dir_all(&project).unwrap();
    let mut watch = TreeWatch::new(&root).expect("watch the folder");
    let _ = watch.take_changed();
    write_aged(&project.join("a.jsonl"), Duration::ZERO);
    let deadline = Instant::now() + Duration::from_secs(5);
    while watch.take_changed() != Some(true) {
        assert!(Instant::now() < deadline, "no change reported");
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(TreeWatch::new(&root.join("missing")).is_none());
    drop(watch);
    fs::remove_dir_all(&root).ok();
}

#[test]
fn between_full_listings_only_recently_modified_files_are_looked_at() {
    let root = temp_root("hot-cold");
    let project = root.join("E--p");
    fs::create_dir_all(&project).unwrap();
    let cold_age = Duration::from_millis(HOT_WINDOW_MS as u64 + 60_000);
    write_aged(&project.join("hot.jsonl"), Duration::from_secs(30));
    write_aged(&project.join("cold.jsonl"), cold_age);
    let window = 24 * 60 * 60 * 1000;
    let now = || system_time_to_unix_millis(SystemTime::now()).unwrap();
    let start = Instant::now();
    let mut tree = TreeListing::default();
    let mut refresh = |after: Duration| tree.refresh(false, start + after, &root, project_files, now(), window);

    let first = refresh(Duration::ZERO);
    assert_eq!(names(&first), ["cold.jsonl", "hot.jsonl"]);
    let cold_first = first.iter().find(|(path, _)| path.ends_with("cold.jsonl")).unwrap().1;
    let hot_first = first.iter().find(|(path, _)| path.ends_with("hot.jsonl")).unwrap().1;

    write_aged(&project.join("hot.jsonl"), Duration::ZERO);
    write_aged(&project.join("cold.jsonl"), Duration::ZERO);
    let between = refresh(Duration::from_secs(1));
    assert_eq!(names(&between), ["cold.jsonl", "hot.jsonl"]);
    assert!(between.iter().find(|(path, _)| path.ends_with("hot.jsonl")).unwrap().1 > hot_first, "a hot file is looked at every scan");
    assert_eq!(between.iter().find(|(path, _)| path.ends_with("cold.jsonl")).unwrap().1, cold_first, "a cold file is not looked at between full listings");

    fs::remove_file(project.join("cold.jsonl")).unwrap();
    assert_eq!(names(&refresh(Duration::from_secs(2))), ["cold.jsonl", "hot.jsonl"], "a cold file is not looked at even when it vanishes");

    let full = refresh(FULL_RESCAN);
    assert_eq!(names(&full), ["hot.jsonl"]);
    fs::remove_dir_all(&root).ok();
}

#[test]
fn a_cold_file_that_is_written_again_is_seen_at_the_next_full_listing() {
    let root = temp_root("cold-resumed");
    let project = root.join("E--p");
    fs::create_dir_all(&project).unwrap();
    write_aged(&project.join("old.jsonl"), Duration::from_millis(HOT_WINDOW_MS as u64 + 60_000));
    let window = 24 * 60 * 60 * 1000;
    let now = || system_time_to_unix_millis(SystemTime::now()).unwrap();
    let start = Instant::now();
    let mut tree = TreeListing::default();
    let mut refresh = |after: Duration| tree.refresh(false, start + after, &root, project_files, now(), window);

    let before = refresh(Duration::ZERO)[0].1;
    write_aged(&project.join("old.jsonl"), Duration::ZERO);
    assert_eq!(refresh(Duration::from_secs(1))[0].1, before);
    assert!(refresh(FULL_RESCAN)[0].1 > before);
    fs::remove_dir_all(&root).ok();
}
