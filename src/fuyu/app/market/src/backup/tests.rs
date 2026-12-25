use std::{
    cell::Cell,
    collections::BTreeMap,
    fs, io,
    panic::{AssertUnwindSafe, catch_unwind, resume_unwind},
    path::{Path, PathBuf},
};

use rusqlite::Connection;
use tempfile::TempDir;

use super::{store::Manifest, *};

const DAY: i64 = 86_400_000;
const NOW: i64 = 1_800_000_000_000;
type Tree = BTreeMap<String, Vec<u8>>;

struct World {
    home: TempDir,
}

fn plenty(_: &Path) -> io::Result<u64> {
    Ok(u64::MAX / 4)
}

fn silent(_: &'static str) {}

fn walk(folder: &Path, under: &str, tree: &mut Tree) {
    for entry in fs::read_dir(folder).unwrap().flatten() {
        let path = format!("{under}{}", entry.file_name().to_string_lossy());
        if path == FOLDER {
            continue;
        }
        if entry.file_type().unwrap().is_dir() {
            walk(&entry.path(), &format!("{path}/"), tree);
        } else {
            tree.insert(path, fs::read(entry.path()).unwrap());
        }
    }
}

impl World {
    fn new(files: &[(&str, &str)]) -> Self {
        let world = Self {
            home: tempfile::tempdir().unwrap(),
        };
        world.fill(files);
        world
    }

    fn data(&self) -> &Path {
        self.home.path()
    }

    fn at(&self, path: &str) -> PathBuf {
        self.data().join(path)
    }

    fn fill(&self, files: &[(&str, &str)]) {
        for (path, text) in files {
            let path = self.at(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
    }

    fn tree(&self) -> Tree {
        let mut tree = Tree::new();
        walk(self.data(), "", &mut tree);
        tree
    }

    fn backups(&self) -> Backups<'_> {
        self.backups_on(NOW)
    }

    fn backups_on(&self, now_ms: i64) -> Backups<'_> {
        Backups {
            data: self.data(),
            root: self.at(FOLDER),
            room: &plenty,
            now_ms,
            beat: &silent,
        }
    }

    fn make(&self) -> String {
        self.backups().make("1", Reason::Asked, None).unwrap()
    }

    fn open(&self) -> Opening {
        self.backups().before_opening("2").unwrap()
    }

    fn stop_at(&self, wanted: usize, at: &dyn Fn(&'static str) -> bool) -> bool {
        let passed = Cell::new(0);
        let beat = |name: &'static str| {
            if at(name) {
                passed.set(passed.get() + 1);
                if passed.get() > wanted {
                    resume_unwind(Box::new(name));
                }
            }
        };
        let backups = Backups {
            beat: &beat,
            ..self.backups()
        };
        catch_unwind(AssertUnwindSafe(|| backups.before_opening("2"))).is_err()
    }

    fn whole(&self, name: &str) -> Manifest {
        let backups = self.backups();
        let manifest = backups.manifest(name).unwrap();
        backups.verify(&manifest).unwrap();
        manifest
    }

    fn sum_in(&self, name: &str, path: &str) -> Option<String> {
        let files = self.whole(name).files.into_iter();
        let mut found = files.filter(|file| file.path == path);
        found.next().map(|file| file.sha256)
    }

    fn contents(&self) -> usize {
        let mut tree = Tree::new();
        let folder = self.at(FOLDER).join("contents");
        if folder.is_dir() {
            walk(&folder, "", &mut tree);
        }
        tree.len()
    }

    fn passing(&self) -> Vec<String> {
        let inside = fs::read_dir(self.at(FOLDER)).unwrap().flatten();
        let names = inside.map(|entry| entry.file_name().to_string_lossy().into_owned());
        names
            .filter(|name| name.starts_with('.') || name == "swap.json" || name == "wanted.json")
            .collect()
    }
}

const BEFORE: [(&str, &str); 4] = [
    ("engine/settings.json", "one"),
    ("engine/data/@a/x/only-then.txt", "kept"),
    ("engine/data/@a/x/same.txt", "same"),
    ("logs/fuyu.log", "log"),
];
const AFTER: [(&str, &str); 4] = [
    ("engine/settings.json", "two"),
    ("engine/data/@a/x/only-now.txt", "new"),
    ("engine/undo.json", "hooks"),
    ("logs/fuyu.log", "longer log"),
];

fn changed() -> (World, String, Tree, Tree) {
    let world = World::new(&BEFORE);
    let name = world.make();
    fs::remove_file(world.at("engine/data/@a/x/only-then.txt")).unwrap();
    world.fill(&AFTER);
    let now = world.tree();
    let mut wanted = now.clone();
    wanted.insert("engine/settings.json".into(), b"one".to_vec());
    wanted.insert("engine/data/@a/x/only-then.txt".into(), b"kept".to_vec());
    wanted.remove("engine/data/@a/x/only-now.txt");
    (world, name, now, wanted)
}

#[test]
fn a_backup_holds_what_is_ours_and_changes_nothing() {
    let world = World::new(&BEFORE);
    world.fill(&[("holiday.jpg", "mine"), ("engine/trash/1", "gone")]);
    let before = world.tree();
    let name = world.make();
    assert_eq!(world.tree(), before);
    let paths: Vec<String> = world
        .whole(&name)
        .files
        .into_iter()
        .map(|file| file.path)
        .collect();
    assert_eq!(
        paths,
        [
            "engine/data/@a/x/only-then.txt",
            "engine/data/@a/x/same.txt",
            "engine/settings.json"
        ]
    );
    let [backup] = world.backups().list().try_into().unwrap();
    assert_eq!((backup.name, backup.files, backup.bytes), (name, 3, 11));
    assert!(world.passing().is_empty());
}

#[test]
fn what_did_not_change_is_kept_once() {
    let world = World::new(&BEFORE);
    let first = world.make();
    let kept = world.contents();
    world.fill(&[("engine/settings.json", "two")]);
    let second = world
        .backups_on(NOW + 1)
        .make("1", Reason::Asked, None)
        .unwrap();
    assert_ne!(first, second);
    assert_eq!(world.contents(), kept + 1);
}

#[test]
fn two_backups_of_one_moment_get_two_names() {
    let world = World::new(&BEFORE);
    assert_ne!(world.make(), world.make());
    assert_eq!(world.backups().list().len(), 2);
}

#[test]
fn a_damaged_copy_is_made_again_instead_of_trusted() {
    let world = World::new(&BEFORE);
    let first = world.make();
    let sum = world.sum_in(&first, "engine/settings.json").unwrap();
    fs::write(world.backups().content(&sum), "bad").unwrap();
    let second = world.make();
    world.whole(&second);
    world.whole(&first);
}

#[test]
fn caches_that_every_version_names_are_left_out() {
    let about = |more: &str| {
        format!(
            "id = \"@a/x\"\nversion = \"1.0.0\"\nlicense = \"MIT\"\nicon = \"i.svg\"\n{more}\n[title]\nzh = \"甲\"\nen = \"A\"\n[summary]\nzh = \"甲\"\nen = \"A\"\n"
        )
    };
    let world = World::new(&BEFORE);
    world.fill(&[
        ("engine/data/@a/x/thumbs/1.png", "picture"),
        (
            "engine/packages/@a/x/one/plugin.toml",
            &about("cache = [\"thumbs/\"]"),
        ),
    ]);
    let cached = "engine/data/@a/x/thumbs/1.png";
    assert_eq!(world.sum_in(&world.make(), cached), None);
    world.fill(&[("engine/packages/@a/x/two/plugin.toml", &about(""))]);
    assert!(world.sum_in(&world.make(), cached).is_some());
}

#[test]
fn without_room_nothing_is_written_and_what_is_short_is_told() {
    let world = World::new(&BEFORE);
    let little = |_: &Path| Ok(1);
    let backups = Backups {
        room: &little,
        ..world.backups()
    };
    let made = backups.make("1", Reason::Asked, None);
    assert!(matches!(made, Err(Trouble::NoRoom { short }) if short > 0));
    assert_eq!((world.contents(), world.backups().list().len()), (0, 0));
}

#[test]
fn five_stay_and_young_ones_up_to_ten() {
    let world = World::new(&BEFORE);
    let make = |now: i64| {
        world.fill(&[("engine/settings.json", &now.to_string())]);
        world
            .backups_on(now)
            .make("1", Reason::Asked, None)
            .unwrap()
    };
    let old: Vec<String> = (0..7).map(|day| make(NOW + day * DAY)).collect();
    assert_eq!(world.backups().list().len(), 7);
    let later = make(NOW + 100 * DAY);
    let left: Vec<String> = world
        .backups()
        .list()
        .into_iter()
        .map(|one| one.name)
        .collect();
    assert_eq!(
        left,
        [&later, &old[6], &old[5], &old[4], &old[3]].map(Clone::clone)
    );
    for name in &left {
        world.whole(name);
    }
    assert_eq!(world.contents(), 5 + 2);
    for minute in 0..12 {
        make(NOW + 100 * DAY + minute * 60_000 + 1);
    }
    assert_eq!(world.backups().list().len(), 10);
}

#[test]
fn what_others_put_beside_the_backups_stays() {
    let world = World::new(&BEFORE);
    world.fill(&[("backups/pre-update-0.4.2-1/manifest.json", "{}")]);
    for day in 0..8 {
        let backups = world.backups_on(NOW + day * 20 * DAY);
        backups.make("1", Reason::Asked, None).unwrap();
    }
    assert_eq!(world.backups().list().len(), 5);
    assert!(
        world
            .at("backups/pre-update-0.4.2-1/manifest.json")
            .is_file()
    );
}

#[test]
fn a_restore_puts_everything_back_and_keeps_what_was_there() {
    let (world, name, now, wanted) = changed();
    world.backups().ask_restore(&name).unwrap();
    assert_eq!(world.tree(), now, "nothing happens while it runs");
    assert_eq!(world.open().restored, Some(Ok(name.clone())));
    assert_eq!(world.tree(), wanted);
    let before = world.backups().list().into_iter();
    let mut before = before.filter(|backup| backup.reason == Reason::BeforeRestore);
    let before = before.next().unwrap().name;
    assert!(world.passing().is_empty());
    assert_eq!(world.open(), Opening::default());
    world.backups().ask_restore(&before).unwrap();
    assert_eq!(world.open().restored, Some(Ok(before)));
    assert_eq!(world.tree(), now);
}

#[test]
fn stopped_anywhere_the_next_start_ends_with_the_old_or_the_new_and_never_a_mix() {
    for step in 0.. {
        let (world, name, now, wanted) = changed();
        world.backups().ask_restore(&name).unwrap();
        if !world.stop_at(step, &|_| true) {
            assert!(step > 15, "only {step} places to stop at");
            break;
        }
        let opening = world.open();
        let after = world.tree();
        match &opening.restored {
            Some(Ok(_)) => assert_eq!(after, wanted, "stopped at {step}"),
            other => {
                assert!(
                    after == now || after == wanted,
                    "stopped at {step}: {other:?}"
                );
                assert!(other.is_none(), "stopped at {step}: {other:?}");
            }
        }
        assert_eq!(after, wanted, "stopped at {step}");
        assert!(world.passing().is_empty(), "stopped at {step}");
        world.whole(&name);
        let backups = world.backups().list();
        assert!(backups.iter().any(|one| {
            one.reason == Reason::BeforeRestore
                && world
                    .sum_in(&one.name, "engine/data/@a/x/only-now.txt")
                    .is_some()
        }));
    }
}

#[test]
fn a_backup_stopped_anywhere_leaves_the_data_and_is_made_the_next_time() {
    for step in 0.. {
        let world = World::new(&BEFORE);
        let before = world.tree();
        if !world.stop_at(step, &|_| true) {
            assert!(step > 5, "only {step} places to stop at");
            break;
        }
        assert_eq!(world.tree(), before);
        let made = world.open().made;
        let backups = world.backups().list();
        assert!(!backups.is_empty(), "stopped at {step}: {made:?}");
        backups
            .iter()
            .for_each(|backup| drop(world.whole(&backup.name)));
        assert_eq!(world.tree(), before);
        assert!(world.passing().is_empty(), "stopped at {step}");
    }
}

#[test]
fn a_restore_that_stops_twice_is_given_up() {
    let (world, name, now, _) = changed();
    world.backups().ask_restore(&name).unwrap();
    for _ in 0..2 {
        assert!(world.stop_at(0, &|at| at == "stage"));
        assert_eq!(world.tree(), now);
    }
    assert!(matches!(
        world.open().restored,
        Some(Err(Trouble::Failed(_)))
    ));
    assert_eq!(world.tree(), now);
    assert_eq!(world.open().restored, None);
}

#[test]
fn nothing_is_touched_when_what_is_there_cannot_be_saved_first() {
    let (world, name, now, _) = changed();
    world.backups().ask_restore(&name).unwrap();
    let asked = Cell::new(0);
    let room = |_: &Path| {
        asked.set(asked.get() + 1);
        Ok(if asked.get() == 1 { u64::MAX / 4 } else { 1 })
    };
    let backups = Backups {
        room: &room,
        ..world.backups()
    };
    let opening = backups.before_opening("1").unwrap();
    assert!(matches!(
        opening.restored,
        Some(Err(Trouble::NoRoom { .. }))
    ));
    assert_eq!(world.tree(), now);
    assert!(!world.at("backups/swap.json").exists());
}

#[test]
fn what_was_saved_first_is_checked_before_anything_moves() {
    let (world, name, now, _) = changed();
    world.backups().ask_restore(&name).unwrap();
    let spoil = |at: &'static str| {
        if at == "name" {
            let sum = files::sum_of(b"two");
            fs::write(world.backups().content(&sum), "bad").unwrap();
        }
    };
    let backups = Backups {
        beat: &spoil,
        ..world.backups()
    };
    let opening = backups.before_opening("1").unwrap();
    assert!(matches!(opening.restored, Some(Err(Trouble::Damaged(_)))));
    assert_eq!(world.tree(), now);
}

#[test]
fn one_wrong_byte_and_none_of_it_is_restored() {
    let (world, name, now, _) = changed();
    world.backups().ask_restore(&name).unwrap();
    let sum = world
        .sum_in(&name, "engine/data/@a/x/only-then.txt")
        .unwrap();
    fs::write(world.backups().content(&sum), "kepT").unwrap();
    let why = Trouble::Damaged("engine/data/@a/x/only-then.txt".into());
    assert_eq!(world.open().restored, Some(Err(why)));
    assert_eq!(world.tree(), now);
    assert_eq!(world.open().restored, None);
}

fn rewrite(world: &World, name: &str, change: impl Fn(&mut serde_json::Value)) {
    let path = world.at(FOLDER).join(name).join("manifest.json");
    let mut value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    change(&mut value);
    fs::write(&path, value.to_string()).unwrap();
}

#[test]
fn a_list_that_was_changed_or_leads_elsewhere_is_not_followed() {
    let (world, name, now, _) = changed();
    rewrite(&world, &name, |list| {
        list["files"][0]["path"] = "engine/other.txt".into()
    });
    assert!(matches!(
        world.backups().ask_restore(&name),
        Err(Trouble::Damaged(_))
    ));
    for path in [
        "../out.txt",
        "C:/out.txt",
        "/out.txt",
        "engine/../../out.txt",
        "engine/nul",
    ] {
        rewrite(&world, &name, |list| list["files"][0]["path"] = path.into());
        let refused = world.backups().ask_restore(&name);
        assert!(
            matches!(refused, Err(Trouble::Refused(_))),
            "{path}: {refused:?}"
        );
    }
    rewrite(&world, &name, |list| {
        list["files"][0]["path"] = "ENGINE/settings.json".into()
    });
    assert!(matches!(
        world.backups().ask_restore(&name),
        Err(Trouble::Refused(_))
    ));
    rewrite(&world, &name, |list| list["format"] = 2.into());
    assert!(matches!(
        world.backups().ask_restore(&name),
        Err(Trouble::Refused(_))
    ));
    for other in ["../x", "nothing", "20270115T080000123Z-9"] {
        assert_eq!(world.backups().ask_restore(other), Err(Trouble::Missing));
    }
    world.fill(&[("backups/wanted.json", &format!("{{\"name\":\"{name}\"}}"))]);
    assert!(matches!(
        world.open().restored,
        Some(Err(Trouble::Refused(_)))
    ));
    assert_eq!(world.tree(), now);
}

fn intrude(world: &World, name: &str, path: &str) -> Result<Opening, Stuck> {
    world.backups().ask_restore(name).unwrap();
    let first = Cell::new(true);
    let beat = |at: &'static str| {
        if at == "phase" && first.replace(false) {
            world.fill(&[(path, "in the way")]);
        }
    };
    let backups = Backups {
        beat: &beat,
        ..world.backups()
    };
    backups.before_opening("1")
}

#[test]
fn something_in_the_way_puts_everything_back() {
    let (world, name, mut now, _) = changed();
    let path = "engine/data/@a/x/only-then.txt";
    let opening = intrude(&world, &name, path).unwrap();
    assert!(matches!(opening.restored, Some(Err(Trouble::Failed(_)))));
    now.insert(path.into(), b"in the way".to_vec());
    assert_eq!(world.tree(), now);
    assert!(!world.at("backups/swap.json").exists());
}

#[test]
fn a_new_file_that_someone_takes_away_costs_nothing_that_was_there() {
    for wanted in ["journal", "phase"] {
        let (world, name, now, _) = changed();
        world.backups().ask_restore(&name).unwrap();
        let first = Cell::new(true);
        let beat = |at: &'static str| {
            if at == wanted && first.replace(false) {
                let fresh = world.at("backups/.restoring/new");
                fs::remove_file(fresh.join("engine/settings.json")).unwrap();
                if wanted == "journal" {
                    fs::remove_file(world.at("engine/data/@a/x/same.txt")).unwrap();
                }
            }
        };
        let backups = Backups {
            beat: &beat,
            ..world.backups()
        };
        let opening = backups.before_opening("1").unwrap();
        assert!(matches!(opening.restored, Some(Err(Trouble::Failed(_)))));
        let mut left = now.clone();
        if wanted == "journal" {
            left.remove("engine/data/@a/x/same.txt");
        }
        assert_eq!(world.tree(), left, "{wanted}");
    }
}

#[test]
fn half_changed_data_is_never_opened_and_is_put_right_later() {
    let (world, name, now, _) = changed();
    let path = "engine/settings.json";
    assert!(intrude(&world, &name, path).is_err());
    assert!(world.backups().before_opening("1").is_err());
    fs::remove_file(world.at(path)).unwrap();
    let opening = world.backups().before_opening("1").unwrap();
    assert!(matches!(opening.restored, Some(Err(_))));
    assert_eq!(world.tree(), now);
}

#[cfg(windows)]
pub(crate) fn link(from: &Path, to: &Path) {
    let made = std::process::Command::new("cmd")
        .args(["/c", "mklink", "/J"])
        .args([from, to].map(|path| path.components().collect::<PathBuf>()))
        .output();
    assert!(made.unwrap().status.success());
}

#[cfg(unix)]
pub(crate) fn link(from: &Path, to: &Path) {
    std::os::unix::fs::symlink(to, from).unwrap();
}

#[test]
fn a_link_is_neither_followed_out_nor_written_through() {
    let world = World::new(&BEFORE);
    let outside = World::new(&[("secret.txt", "outside")]);
    let name = world.make();
    link(&world.at("engine/data/@a/linked"), outside.data());
    let second = world.make();
    let list = world.whole(&second);
    assert_eq!(list.left_out, ["engine/data/@a/linked"]);
    assert!(list.files.iter().all(|file| !file.path.contains("linked")));
    fs::rename(world.at("engine/data/@a/x"), world.at("engine/data/@a/y")).unwrap();
    link(&world.at("engine/data/@a/x"), outside.data());
    world.backups().ask_restore(&name).unwrap();
    assert!(matches!(
        world.open().restored,
        Some(Err(Trouble::Refused(_)))
    ));
    assert_eq!(outside.tree().len(), 1);
    assert!(world.at("engine/data/@a/y/same.txt").is_file());
}

fn rows(path: &Path) -> i64 {
    let database = Connection::open(path).unwrap();
    let count = database.query_row("SELECT count(*) FROM notes", [], |row| row.get(0));
    count.unwrap()
}

#[test]
fn a_database_comes_back_with_what_is_still_in_its_log() {
    let world = World::new(&BEFORE);
    let path = world.at("engine/data/@a/x/notes.db");
    let open = Connection::open(&path).unwrap();
    open.execute_batch(
        "PRAGMA journal_mode=WAL; PRAGMA wal_autocheckpoint=0; CREATE TABLE notes(id INTEGER);
         INSERT INTO notes VALUES (1), (2), (3);",
    )
    .unwrap();
    assert!(
        fs::metadata(world.at("engine/data/@a/x/notes.db-wal"))
            .unwrap()
            .len()
            > 0
    );
    let cold = world.make();
    let copy = |from: &Path, to: &Path| {
        let to = to.to_string_lossy();
        let source = Connection::open(from).map_err(io::Error::other)?;
        let made = source.execute("VACUUM INTO ?", [to.as_ref()]);
        made.map(drop).map_err(io::Error::other)
    };
    let live = world
        .backups_on(NOW + 1)
        .make("1", Reason::Asked, Some(&copy))
        .unwrap();
    assert!(
        world
            .sum_in(&live, "engine/data/@a/x/notes.db-wal")
            .is_none()
    );
    assert!(
        world
            .sum_in(&cold, "engine/data/@a/x/notes.db-wal")
            .is_some()
    );
    open.execute_batch("DELETE FROM notes").unwrap();
    drop(open);
    for name in [cold, live] {
        world.backups().ask_restore(&name).unwrap();
        assert_eq!(world.open().restored, Some(Ok(name)));
        assert_eq!(rows(&path), 3);
        Connection::open(&path)
            .unwrap()
            .execute("DELETE FROM notes", [])
            .unwrap();
    }
}

#[test]
fn the_first_start_of_another_version_makes_one_backup() {
    let world = World::new(&[]);
    assert_eq!(
        world.backups().before_opening("1").unwrap(),
        Opening::default()
    );
    world.fill(&BEFORE);
    assert_eq!(
        world.backups().before_opening("1").unwrap(),
        Opening::default()
    );
    let made = world.backups().before_opening("2").unwrap().made;
    assert!(matches!(made, Some(Ok(_))));
    assert_eq!(
        world.backups().before_opening("2").unwrap(),
        Opening::default()
    );
    assert_eq!(world.backups().list().len(), 1);
}

#[test]
fn a_backup_that_fails_twice_is_not_tried_at_every_start() {
    let world = World::new(&BEFORE);
    let little = |_: &Path| Ok(1);
    let backups = Backups {
        room: &little,
        ..world.backups()
    };
    for _ in 0..2 {
        assert!(matches!(
            backups.before_opening("2").unwrap().made,
            Some(Err(_))
        ));
    }
    assert_eq!(backups.before_opening("2").unwrap(), Opening::default());
    assert!(matches!(
        backups.before_opening("3").unwrap().made,
        Some(Err(_))
    ));
}
