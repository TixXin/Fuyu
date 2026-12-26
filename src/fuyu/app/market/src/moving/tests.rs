use std::{
    cell::Cell,
    panic::{AssertUnwindSafe, catch_unwind, resume_unwind},
};

use tempfile::TempDir;

use super::*;

type Tree = BTreeMap<String, Vec<u8>>;

const OURS: [(&str, &str); 5] = [
    ("engine/settings.json", "one"),
    ("engine/undo.json", "hooks"),
    ("engine/data/@a/x/notes.txt", "notes"),
    ("backups/contents/ab/abc", "kept"),
    ("sounds/done.wav", "ding"),
];
const THEIRS: [(&str, &str); 3] = [
    ("photos/cat.jpg", "cat"),
    ("logs/fuyu.log", "log"),
    ("bin/fuyu.exe", "relay"),
];

struct World {
    home: TempDir,
}

fn plenty(_: &Path) -> io::Result<u64> {
    Ok(u64::MAX / 4)
}

fn silent(_: &'static str) {}

fn walk(folder: &Path, under: &str, tree: &mut Tree) {
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = format!("{under}{}", entry.file_name().to_string_lossy());
        if entry.file_type().unwrap().is_dir() {
            walk(&entry.path(), &format!("{path}/"), tree);
        } else {
            tree.insert(path, fs::read(entry.path()).unwrap());
        }
    }
}

fn fill(folder: &Path, files: &[(&str, &str)]) {
    for (path, text) in files {
        let path = folder.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
}

fn tree(folder: &Path) -> Tree {
    let mut tree = Tree::new();
    walk(folder, "", &mut tree);
    tree
}

fn ours() -> Tree {
    let files = OURS.iter();
    files
        .map(|(path, text)| ((*path).to_owned(), text.as_bytes().to_vec()))
        .collect()
}

fn taken_along(folder: &Path) -> Tree {
    let mut tree = tree(folder);
    tree.retain(|path, _| takes(path));
    tree
}

impl World {
    fn new() -> Self {
        let home = tempfile::tempdir().unwrap();
        let world = Self { home };
        fill(&world.old(), &OURS);
        fill(&world.old(), &THEIRS);
        fs::create_dir_all(world.notes()).unwrap();
        world.point(&world.old());
        world
    }

    fn old(&self) -> PathBuf {
        self.home.path().join("old")
    }

    fn new_place(&self) -> PathBuf {
        self.home.path().join("new")
    }

    fn notes(&self) -> PathBuf {
        self.home.path().join("notes")
    }

    fn point(&self, to: &Path) {
        let home = to.to_str().unwrap().to_owned();
        files::write(&self.notes().join(POINTER), &Pointer { home }).unwrap();
    }

    fn data(&self) -> PathBuf {
        let pointer: Option<Pointer> = files::read(&self.notes().join(POINTER)).unwrap();
        pointer.map_or(self.notes(), |pointer| pointer.home.into())
    }

    fn with<T>(&self, act: impl FnOnce(Moves<'_>) -> T) -> T {
        let (data, notes) = (self.data(), self.notes());
        act(Moves {
            data: &data,
            notes: &notes,
            is_fixed: false,
            not_these: &[],
            not_inside: &[],
            disk: &|_| Disk::Fixed,
            room: &plenty,
            beat: &silent,
        })
    }

    fn ask(&self, to: &Path) -> Result<(), Trouble> {
        self.with(|moves| moves.ask(to, Agreed::default()))
    }

    fn open(&self) -> Option<Result<Turned, Trouble>> {
        self.with(|moves| moves.before_opening())
    }

    fn open_with(&self, beat: &dyn Fn(&'static str)) -> Option<Result<Turned, Trouble>> {
        self.with(|moves| Moves { beat, ..moves }.before_opening())
    }

    fn is_noted(&self) -> bool {
        self.notes().join(WANTED).exists()
    }
}

fn is_clean(folder: &Path) -> bool {
    [MARKER, PASSING]
        .iter()
        .all(|name| !folder.join(name).exists())
}

#[test]
fn it_moves_at_the_next_start_and_leaves_the_old_folder_as_it_was() {
    let world = World::new();
    let before = tree(&world.old());
    world.ask(&world.new_place()).unwrap();
    assert!(!world.new_place().exists(), "nothing happens while it runs");
    assert_eq!(world.open(), Some(Ok(Turned::OpenAgain)));
    assert_eq!(world.data(), world.new_place());
    assert_eq!(taken_along(&world.new_place()), ours());
    assert_eq!(world.open(), Some(Ok(Turned::Arrived)));
    assert_eq!(world.open(), None);
    let mut after = tree(&world.old());
    after.remove(LOCAL_LOCK);
    assert_eq!(after, before);
    assert!(is_clean(&world.new_place()));
}

#[test]
fn stopped_anywhere_it_opens_from_a_whole_folder_and_gets_there() {
    for step in 0.. {
        let world = World::new();
        world.ask(&world.new_place()).unwrap();
        let passed = Cell::new(0);
        let beat = |name: &'static str| {
            passed.set(passed.get() + 1);
            if passed.get() > step {
                resume_unwind(Box::new(name));
            }
        };
        if catch_unwind(AssertUnwindSafe(|| world.open_with(&beat))).is_ok() {
            assert!(step > 6, "only {step} places to stop at");
            break;
        }
        assert_eq!(taken_along(&world.data()), ours(), "stopped at {step}");
        assert_eq!(taken_along(&world.old()), ours(), "stopped at {step}");
        while world.open() != Some(Ok(Turned::Arrived)) {
            assert!(world.is_noted(), "stopped at {step}");
        }
        assert_eq!(world.data(), world.new_place());
        assert_eq!(taken_along(&world.new_place()), ours());
        assert!(is_clean(&world.new_place()), "stopped at {step}");
    }
}

#[test]
fn what_an_earlier_try_left_does_not_mix_with_the_data() {
    let world = World::new();
    world.ask(&world.new_place()).unwrap();
    let stop = |name: &'static str| {
        if name == "record" {
            resume_unwind(Box::new(name));
        }
    };
    assert!(catch_unwind(AssertUnwindSafe(|| world.open_with(&stop))).is_err());
    fill(
        &world.new_place(),
        &[("engine/data/@a/x/notes.db-wal", "stale")],
    );
    fill(&world.old(), &[("engine/settings.json", "two")]);
    assert_eq!(world.open(), Some(Ok(Turned::OpenAgain)));
    assert_eq!(taken_along(&world.new_place()), taken_along(&world.old()));
}

#[test]
fn data_that_changes_meanwhile_stops_it_and_the_half_copy_goes() {
    let world = World::new();
    world.ask(&world.new_place()).unwrap();
    let changes = |name: &'static str| {
        if name == "file" {
            fill(&world.old(), &[("engine/data/@a/x/late.txt", "late")]);
        }
    };
    for _ in 0..2 {
        let _ = fs::remove_file(world.old().join("engine/data/@a/x/late.txt"));
        let opened = world.open_with(&changes);
        assert!(
            matches!(opened, Some(Err(Trouble::Failed(_)))),
            "{opened:?}"
        );
        assert_eq!(world.data(), world.old());
        assert!(taken_along(&world.new_place()).is_empty() && is_clean(&world.new_place()));
    }
    assert_eq!(world.open(), None, "it is not tried a third time");
}

#[test]
fn without_room_it_stays_where_it_is() {
    let world = World::new();
    let little = |_: &Path| Ok(1);
    let to = world.new_place();
    let asked = world.with(|moves| {
        Moves {
            room: &little,
            ..moves
        }
        .ask(&to, Agreed::default())
    });
    assert!(matches!(asked, Err(Trouble::NoRoom { short }) if short > 0));
    assert!(!world.is_noted());
    world.ask(&to).unwrap();
    let opened = world.with(|moves| {
        Moves {
            room: &little,
            ..moves
        }
        .before_opening()
    });
    assert!(matches!(opened, Some(Err(Trouble::NoRoom { .. }))));
    assert_eq!(world.data(), world.old());
    assert!(taken_along(&to).is_empty());
}

#[test]
fn folders_that_will_not_do_are_refused() {
    let world = World::new();
    let home = world.home.path();
    let ask = |to: &Path| world.ask(to);
    assert_eq!(ask(Path::new("new")), Err(Trouble::NotAbsolute));
    assert_eq!(ask(&home.join("x/../new")), Err(Trouble::NotAbsolute));
    for to in [world.old(), world.old().join("inside"), home.to_owned()] {
        assert_eq!(ask(&to), Err(Trouble::Overlaps), "{}", to.display());
    }
    fill(
        home,
        &[
            ("full/holiday.jpg", "mine"),
            ("file", "a file"),
            ("fuyu/engine/settings.json", "{}"),
        ],
    );
    assert_eq!(ask(&home.join("full")), Err(Trouble::NotEmpty));
    assert_eq!(ask(&home.join("file")), Err(Trouble::NotEmpty));
    assert_eq!(ask(&home.join("fuyu")), Err(Trouble::HasData));
    let (theirs, to) = ([home.join("system")], home.join("system/new"));
    let inside = world.with(|moves| {
        Moves {
            not_inside: &theirs,
            ..moves
        }
        .ask(&to, Agreed::default())
    });
    assert_eq!(inside, Err(Trouble::System));
    let deep = [home.join("users/me")];
    let above = world.with(|moves| {
        Moves {
            not_these: &deep,
            ..moves
        }
        .ask(&home.join("users"), Agreed::default())
    });
    assert_eq!(above, Err(Trouble::System));
    let fixed = world.with(|moves| {
        Moves {
            is_fixed: true,
            ..moves
        }
        .ask(&world.new_place(), Agreed::default())
    });
    assert_eq!(fixed, Err(Trouble::Fixed));
    assert!(!world.is_noted());
}

#[test]
fn data_that_is_there_is_used_only_when_that_was_asked() {
    let world = World::new();
    let there = world.new_place();
    fill(
        &there,
        &[("engine/settings.json", "theirs"), (RECORD, "{}")],
    );
    world.with(|moves| moves.ask(&there, Agreed { use_data: true, ..Agreed::default() })).unwrap();
    assert_eq!(world.open(), Some(Ok(Turned::OpenAgain)));
    assert_eq!(world.data(), there);
    let kept = fs::read_to_string(there.join("engine/settings.json")).unwrap();
    assert_eq!(kept, "theirs");
    assert_eq!(world.with(|moves| moves.old()), None);
}

#[test]
fn a_folder_that_someone_uses_is_left_alone() {
    let world = World::new();
    world.ask(&world.new_place()).unwrap();
    fs::create_dir_all(world.new_place()).unwrap();
    let held = hold(&world.new_place()).unwrap();
    assert_eq!(world.open(), Some(Err(Trouble::InUse)));
    assert_eq!(world.data(), world.old());
    drop(held);
    assert_eq!(world.open(), Some(Ok(Turned::OpenAgain)));
}

#[test]
fn a_note_about_another_folder_is_dropped() {
    let world = World::new();
    world.ask(&world.new_place()).unwrap();
    world.point(&world.home.path().join("third"));
    assert_eq!(world.open(), None);
    assert!(!world.is_noted() && !world.new_place().exists());
}

#[test]
fn going_to_the_usual_folder_takes_the_pointer_away() {
    let world = World::new();
    world.ask(&world.notes()).unwrap();
    assert_eq!(world.open(), Some(Ok(Turned::OpenAgain)));
    assert!(!world.notes().join(POINTER).exists());
    assert_eq!(world.open(), Some(Ok(Turned::Arrived)));
    assert_eq!(taken_along(&world.notes()), ours());
}

#[test]
fn moving_out_and_back_never_writes_or_deletes_the_legacy_pointer() {
    let world = World::new();
    let legacy = world.notes().join("home.json");
    let original = serde_json::json!({ "home": world.old() }).to_string();
    fs::write(&legacy, &original).unwrap();
    for to in [world.new_place(), world.notes()] {
        world.ask(&to).unwrap();
        assert_eq!(world.open(), Some(Ok(Turned::OpenAgain)));
        assert_eq!(fs::read_to_string(&legacy).unwrap(), original);
        assert_eq!(world.data(), to);
        assert_eq!(world.open(), Some(Ok(Turned::Arrived)));
    }
}

fn moved() -> World {
    let world = World::new();
    world.ask(&world.new_place()).unwrap();
    world.open();
    world.open();
    world
}

#[test]
fn deleting_the_old_takes_only_what_was_copied_and_did_not_change() {
    let world = moved();
    let old = world.with(|moves| moves.old()).unwrap();
    assert_eq!((old.folder, old.bytes), (world.old(), 21));
    fill(&world.old(), &[("engine/settings.json", "changed since")]);
    assert_eq!(world.with(|moves| moves.delete_old()), Ok(1));
    let left = tree(&world.old());
    for (path, _) in THEIRS {
        assert!(left.contains_key(path), "{path}");
    }
    assert!(left.contains_key("engine/settings.json"));
    assert!(!left.contains_key("engine/undo.json") && !world.old().join("sounds").exists());
    assert_eq!(taken_along(&world.new_place()), ours());
}

#[test]
fn the_old_is_not_deleted_while_it_is_the_one_in_use_or_another_folder() {
    let world = moved();
    let before = tree(&world.old());
    let (data, notes) = (world.new_place(), world.notes());
    world.point(&world.old());
    let delete = || {
        world.with(|moves| {
            Moves {
                data: &data,
                notes: &notes,
                ..moves
            }
            .delete_old()
        })
    };
    assert_eq!(delete(), Err(Trouble::Fixed));
    world.point(&data);
    let held = hold(&world.old()).unwrap();
    assert_eq!(delete(), Err(Trouble::InUse));
    drop(held);
    fs::remove_file(world.old().join(LOCAL_LOCK)).unwrap();
    assert_eq!(tree(&world.old()), before);
    let away = world.home.path().join("away");
    fs::rename(world.old(), &away).unwrap();
    crate::backup::link(&world.old(), &away);
    assert_eq!(delete(), Err(Trouble::Linked));
    assert_eq!(tree(&away), before);
}

#[test]
fn a_link_in_the_new_folder_is_not_written_through() {
    let world = World::new();
    let outside = world.home.path().join("outside");
    fs::create_dir_all(&outside).unwrap();
    world.ask(&world.new_place()).unwrap();
    let plant = |name: &'static str| {
        let sounds = world.new_place().join("sounds");
        if name == "file" && !sounds.exists() {
            crate::backup::link(&sounds, &outside);
        }
    };
    assert_eq!(world.open_with(&plant), Some(Err(Trouble::Linked)));
    assert!(tree(&outside).is_empty());
    assert_eq!(world.data(), world.old());
}

#[test]
fn a_network_folder_is_refused_and_a_disk_that_unplugs_needs_a_yes() {
    let world = World::new();
    let to = world.new_place();
    let on = |disk: Disk, agreed: Agreed| world.with(|moves| Moves { disk: &|_| disk, ..moves }.ask(&to, agreed));
    let yes = Agreed {
        may_be_unplugged: true,
        ..Agreed::default()
    };
    assert_eq!(on(Disk::Network, yes), Err(Trouble::Network));
    assert_eq!(on(Disk::Removable, Agreed::default()), Err(Trouble::Removable));
    assert!(!world.is_noted() && !to.exists());
    assert_eq!(on(Disk::Removable, yes), Ok(()));
    let turned = world.with(|moves| Moves { disk: &|_| Disk::Network, ..moves }.before_opening());
    assert_eq!(turned, Some(Err(Trouble::Network)));
    assert!(!world.is_noted() && !to.exists());
    assert_eq!(on(Disk::Removable, yes), Ok(()));
    let turned = world.with(|moves| Moves { disk: &|_| Disk::Removable, ..moves }.before_opening());
    assert_eq!(turned, Some(Ok(Turned::OpenAgain)));
}
