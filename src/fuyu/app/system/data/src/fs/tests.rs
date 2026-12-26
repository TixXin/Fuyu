use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

use app_system_base::{
    Code, files, ledger::InMemory, oneshot::wait, test_dir::TestDir, trace::Trace,
};
use fuyu_system_base::Caller;
use fuyu_system_data::fs::{At, Edit, Fs as Contract, Lasts, Stat, State, Step};

use super::*;

struct FakeBin {
    allowed: PathBuf,
    got: Mutex<Vec<PathBuf>>,
    none: Mutex<bool>,
}

impl Bin for FakeBin {
    fn put(&self, path: &Path) -> Result<()> {
        assert!(path.starts_with(&self.allowed), "not a test file: {path:?}");
        if *self.none.lock().unwrap() {
            return Err(Error::unsupported("no bin here"));
        }
        let mut got = self.got.lock().unwrap();
        fs::rename(path, self.allowed.join(format!("binned-{}", got.len()))).unwrap();
        got.push(path.to_owned());
        Ok(())
    }
}

struct Setup {
    dir: TestDir,
    fs: Fs,
    bin: Arc<FakeBin>,
    seen: Arc<Mutex<Vec<String>>>,
    owed: Arc<InMemory>,
}

impl Setup {
    fn new(name: &str) -> Self {
        let dir = TestDir::new(name);
        let seen = Arc::new(Mutex::new(Vec::new()));
        let heard = Arc::clone(&seen);
        let data = dir.join("data");
        let places = Places::new(
            Arc::new(move |plugin: &str| data.join(plugin)),
            Arc::new(move |trace: Trace| heard.lock().unwrap().push(trace.detail)),
        );
        let blobs = Blobs::new(dir.join("spill"), places.clone());
        let bin = Arc::new(FakeBin {
            allowed: files::real(dir.path()).unwrap(),
            got: Mutex::default(),
            none: Mutex::default(),
        });
        let owed = Arc::new(InMemory::default());
        let wait = Duration::from_secs(10);
        let fs = Fs::build(places, blobs, owed.clone(), bin.clone(), wait);
        fs::create_dir_all(dir.join("data").join("a")).unwrap();
        fs::create_dir_all(dir.join("out")).unwrap();
        Self {
            dir,
            fs,
            bin,
            seen,
            owed,
        }
    }

    fn own(&self, name: &str) -> PathBuf {
        self.dir.join("data").join("a").join(name)
    }

    fn outside(&self, name: &str) -> (PathBuf, String) {
        let path = self.dir.join("out").join(name);
        let written = to_slash(&path);
        (path, written)
    }

    fn noted(&self) -> Vec<String> {
        std::mem::take(&mut *self.seen.lock().unwrap())
    }

    fn binned(&self) -> usize {
        self.bin.got.lock().unwrap().len()
    }
}

fn text(path: &str, content: &str) -> Put {
    Put {
        path: path.into(),
        content: Content::Text(content.into()),
    }
}

fn range(path: &str) -> Range {
    Range {
        path: path.into(),
        ..Range::default()
    }
}

fn link_dir(at: &Path, to: &Path) {
    #[cfg(windows)]
    {
        let made = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .args([at, to])
            .output()
            .unwrap();
        assert!(made.status.success(), "{made:?}");
    }
    #[cfg(unix)]
    std::os::unix::fs::symlink(to, at).unwrap();
}

fn code<T: std::fmt::Debug>(result: Result<T>) -> Code {
    result.unwrap_err().code
}

#[test]
fn files_are_written_appended_and_read_whole_or_in_part() {
    let setup = Setup::new("fs-read");
    let fs = &setup.fs;
    fs.write("a", text("notes.txt", "hello")).unwrap();
    fs.append("a", text("notes.txt", " world")).unwrap();
    fs.append("a", text("log", "new")).unwrap();
    assert_eq!(std::fs::read(setup.own("log")).unwrap(), b"new");
    let all = fs.read("a", &range("notes.txt")).unwrap();
    assert_eq!(all.size, 11);
    assert_eq!(all.content, Content::Bytes(Bytes(b"hello world".to_vec())));
    let part = Range {
        offset: 6,
        length: Some(3),
        ..range("notes.txt")
    };
    let got = fs.read("a", &part).unwrap().content;
    assert_eq!(got, Content::Bytes(Bytes(b"wor".to_vec())));
    let past = Range {
        offset: 99,
        ..range("notes.txt")
    };
    let got = fs.read("a", &past).unwrap().content;
    assert_eq!(got, Content::Bytes(Bytes(Vec::new())));
    assert!(setup.noted().is_empty());

    assert_eq!(code(fs.read("a", &range("none"))), Code::NotFound);
    assert_eq!(code(fs.read("a", &range("."))), Code::Invalid);
    let (_, written) = setup.outside("big");
    let big = vec![7u8; MAX_READ as usize + 1];
    let content = Content::Bytes(Bytes(big.clone()));
    fs.write(
        "a",
        Put {
            path: written.clone(),
            content,
        },
    )
    .unwrap();
    assert_eq!(code(fs.read("a", &range(&written))), Code::Invalid);
    let held = Range {
        blob: true,
        ..range(&written)
    };
    let Content::Blob(id) = fs.read("a", &held).unwrap().content else {
        panic!("not a blob");
    };
    let held = |path: &str| Put {
        path: path.into(),
        content: Content::Blob(id),
    };
    fs.write("a", held("copy")).unwrap();
    assert_eq!(std::fs::read(setup.own("copy")).unwrap(), big);
    fs.append("a", held("log")).unwrap();
    assert_eq!(
        std::fs::metadata(setup.own("log")).unwrap().len(),
        MAX_READ + 4
    );
    let noted = setup.noted();
    assert!(
        noted.iter().all(|path| path.ends_with("out/big")),
        "{noted:?}"
    );
    assert_eq!(noted.len(), 3, "a write and two reads");
}

#[test]
fn writing_refuses_what_it_should_not_replace() {
    let setup = Setup::new("fs-write");
    let fs = &setup.fs;
    assert_eq!(code(fs.write("a", text("no/folder", "x"))), Code::NotFound);
    assert_eq!(code(fs.append("a", text("no/folder", "x"))), Code::NotFound);
    assert_eq!(code(fs.write("a", text(".", "x"))), Code::Invalid);
    assert_eq!(code(fs.write("a", text("", "x"))), Code::Invalid);
    let stolen = Put {
        path: "kept".into(),
        content: Content::Blob(99),
    };
    assert_eq!(code(fs.write("a", stolen)), Code::NotFound);
    assert!(!setup.own("kept").exists());
    link_dir(&setup.own("door"), &setup.dir.join("out"));
    assert_eq!(code(fs.write("a", text("door", "x"))), Code::Invalid);
    assert_eq!(code(fs.append("a", text("door", "x"))), Code::Invalid);
    setup.noted();
    fs.write("a", text("door/through", "x")).unwrap();
    assert!(setup.dir.join("out").join("through").exists());
    assert_eq!(setup.noted().len(), 1);
}

#[test]
fn a_folder_is_made_and_listed_by_name() {
    let setup = Setup::new("fs-list");
    let fs = &setup.fs;
    fs.create_dir("a", "b/deep").unwrap();
    fs.create_dir("a", "b/deep").unwrap();
    fs.write("a", text("b/file", "1234")).unwrap();
    link_dir(&setup.own("b").join("link"), &setup.dir.join("out"));
    let listed = fs.list("a", "b").unwrap();
    assert!(!listed.truncated);
    let found: Vec<_> = listed
        .entries
        .iter()
        .map(|entry| (entry.name.as_str(), entry.kind, entry.size))
        .collect();
    let expected = [
        ("deep", Kind::Dir, 0),
        ("file", Kind::File, 4),
        ("link", Kind::Link, 0),
    ];
    assert_eq!(found, expected);
    assert!(listed.entries[1].modified_ms.unwrap() > 0);
    assert_eq!(code(fs.list("a", "b/file")), Code::Invalid);
    assert_eq!(code(fs.list("a", "none")), Code::NotFound);
    assert_eq!(code(fs.create_dir("a", "b/file")), Code::Invalid);
}

#[test]
fn a_thousand_deep_paths_are_answered_well_within_the_wait() {
    let setup = Setup::new("stat-many");
    let below = setup.dir.join("out/a/b/c/d/e/f");
    let paths: Vec<PathBuf> = (0..1_000)
        .map(|at| below.join(format!("folder{}/file{at}.txt", at / 10)))
        .collect();
    let paths: Vec<String> = paths.iter().map(|path| to_slash(path)).collect();
    let start = std::time::Instant::now();
    let found = setup.fs.stat("a", &paths).unwrap();
    let took = start.elapsed();
    assert!(found.iter().all(|status| status.state == State::Missing));
    assert!(took < Duration::from_secs(1), "{took:?}");
}

#[test]
fn stat_answers_a_batch_and_notes_what_is_outside() {
    let setup = Setup::new("fs-stat");
    let fs = &setup.fs;
    fs.write("a", text("mine", "123")).unwrap();
    let (theirs, written) = setup.outside("theirs");
    std::fs::write(&theirs, "1").unwrap();
    link_dir(&setup.own("door"), &setup.dir.join("out"));
    let paths = ["mine", "none", &written, "door", "mine/below"].map(String::from);
    let found = fs.stat("a", &paths).unwrap();
    let states: Vec<_> = found.iter().map(|status| status.state).collect();
    use State::{Missing, Present};
    assert_eq!(states, [Present, Missing, Present, Present, Missing]);
    assert_eq!((found[0].kind, found[0].size), (Some(Kind::File), 3));
    assert!(found[0].others_can_write.is_some());
    assert_eq!((found[3].kind, found[3].link), (Some(Kind::Dir), true));
    let led = found[3].real.as_deref();
    assert!(led.is_some_and(|real| real.ends_with("/out")), "{led:?}");
    assert!(found.iter().all(|status| !status.remote));
    let noted = setup.noted();
    assert_eq!(noted.len(), 1, "the link itself is inside: {noted:?}");
    let many = vec![String::from("x"); 1_001];
    assert_eq!(code(fs.stat("a", &many)), Code::Invalid);
    assert_eq!(code(fs.stat("a", &[String::new()])), Code::Invalid);
}

#[test]
fn the_trail_tells_reading_writing_and_deleting_apart() {
    let setup = Setup::new("fs-trail");
    let fs = &setup.fs;
    let noted = || -> Vec<String> {
        let short = |detail: &String| {
            let (verb, path) = detail.split_once(' ').unwrap();
            format!("{verb} {}", path.rsplit('/').next().unwrap())
        };
        setup.noted().iter().map(short).collect()
    };
    let (_, folder) = setup.outside("");
    let out = |name: &str| setup.outside(name).1;
    let rename = |from: &str, to: &str| {
        let request = Rename {
            from: from.into(),
            to: to.into(),
            replace: false,
        };
        fs.rename("a", &request).unwrap();
        noted()
    };

    fs.write("a", text(&out("one"), "1")).unwrap();
    fs.append("a", text(&out("one"), "2")).unwrap();
    assert_eq!(noted(), ["write one", "write one"]);
    fs.read("a", &range(&out("one"))).unwrap();
    fs.stat("a", &[out("one")]).unwrap();
    fs.list("a", folder.trim_end_matches('/')).unwrap();
    assert_eq!(noted(), ["read one", "read one", "read out"]);
    fs.create_dir("a", &out("made")).unwrap();
    assert_eq!(noted(), ["write made"]);

    assert_eq!(
        rename(&out("one"), &out("two")),
        ["delete one", "write two"]
    );
    assert_eq!(rename(&out("two"), "mine"), ["delete two", "read two"]);
    assert_eq!(rename("mine", &out("back")), ["write back"]);

    fs.trash("a", &out("back")).unwrap();
    assert_eq!(noted(), ["delete back"]);
    let remove = Remove {
        path: out("made"),
        recursive: false,
        permanent: true,
    };
    fs.remove("a", &remove).unwrap();
    assert_eq!(noted(), ["delete made"]);
}

#[test]
fn moving_does_not_overwrite_unless_asked() {
    let setup = Setup::new("fs-rename");
    let fs = &setup.fs;
    fs.write("a", text("one", "1")).unwrap();
    fs.write("a", text("two", "2")).unwrap();
    let rename = |from: &str, to: &str, replace| {
        let request = Rename {
            from: from.into(),
            to: to.into(),
            replace,
        };
        fs.rename("a", &request)
    };
    assert_eq!(code(rename("one", "two", false)), Code::Invalid);
    assert_eq!(std::fs::read(setup.own("two")).unwrap(), b"2");
    rename("one", "two", true).unwrap();
    assert_eq!(std::fs::read(setup.own("two")).unwrap(), b"1");
    rename("two", "Two", false).unwrap();
    assert_eq!(fs.list("a", ".").unwrap().entries[0].name, "Two");
    let (moved, written) = setup.outside("moved");
    rename("Two", &written, false).unwrap();
    assert!(moved.exists());
    assert_eq!(setup.noted().len(), 1);
    assert_eq!(code(rename("none", "other", false)), Code::NotFound);
    fs.create_dir("a", "folder").unwrap();
    assert_eq!(
        code(rename("folder", "folder/inside", false)),
        Code::Invalid
    );
}

#[test]
fn a_whole_drive_is_never_taken_for_a_file() {
    let drives: &[&str] = if cfg!(windows) {
        &[r"C:\", r"\\server\share\"]
    } else {
        &["/"]
    };
    for drive in drives {
        assert_eq!(
            code(not_a_drive(Path::new(drive))),
            Code::Invalid,
            "{drive}"
        );
    }
    assert!(not_a_drive(&std::env::temp_dir()).is_ok());
}

#[test]
fn what_is_removed_outside_goes_to_the_bin() {
    let setup = Setup::new("fs-remove");
    let fs = &setup.fs;
    let remove = |path: &str, recursive, permanent| {
        let request = Remove {
            path: path.into(),
            recursive,
            permanent,
        };
        fs.remove("a", &request)
    };
    fs.write("a", text("mine", "x")).unwrap();
    remove("mine", false, false).unwrap();
    assert!(!setup.own("mine").exists());
    assert_eq!(setup.binned(), 0);

    let (kept, written) = setup.outside("kept");
    std::fs::write(&kept, "x").unwrap();
    remove(&written, false, false).unwrap();
    assert_eq!(setup.binned(), 1);
    std::fs::write(&kept, "x").unwrap();
    remove(&written, false, true).unwrap();
    assert!(!kept.exists());
    assert_eq!(setup.binned(), 1);
    assert_eq!(setup.noted().len(), 2);

    fs.create_dir("a", "full").unwrap();
    fs.write("a", text("full/in", "x")).unwrap();
    assert_eq!(code(remove("full", false, false)), Code::Invalid);
    assert!(setup.own("full").exists());
    remove("full", true, false).unwrap();
    assert!(!setup.own("full").exists());

    std::fs::write(&kept, "x").unwrap();
    link_dir(&setup.own("door"), &setup.dir.join("out"));
    remove("door", true, false).unwrap();
    assert!(!setup.own("door").exists() && kept.exists());

    let request = Remove {
        path: written.clone(),
        ..Remove::default()
    };
    fs.remove("", &request).unwrap();
    assert_eq!(
        setup.binned(),
        2,
        "the main program's removals can be taken back"
    );
    assert_eq!(code(remove("none", false, false)), Code::NotFound);
}

#[test]
fn trash_keeps_the_file_where_there_is_no_bin() {
    let setup = Setup::new("fs-trash");
    let fs = &setup.fs;
    fs.write("a", text("mine", "x")).unwrap();
    let (kept, written) = setup.outside("kept");
    std::fs::write(&kept, "x").unwrap();
    *setup.bin.none.lock().unwrap() = true;
    assert_eq!(code(fs.trash("a", "mine")), Code::Unsupported);
    let remove = Remove {
        path: written.clone(),
        ..Remove::default()
    };
    assert_eq!(code(fs.remove("a", &remove)), Code::Unsupported);
    assert!(setup.own("mine").exists() && kept.exists());
    *setup.bin.none.lock().unwrap() = false;
    fs.trash("a", "mine").unwrap();
    fs.trash("a", &written).unwrap();
    assert_eq!(setup.binned(), 2);
    assert_eq!(code(fs.trash("a", "mine")), Code::NotFound);
}

#[test]
fn the_folders_below_a_given_home_have_the_names_of_the_system() {
    let known = under(Path::new("/home/me"));
    let videos = if cfg!(target_os = "macos") {
        "/home/me/Movies"
    } else {
        "/home/me/Videos"
    };
    assert_eq!(known.videos.as_deref(), Some(videos));
    assert_eq!(known.pictures.as_deref(), Some("/home/me/Pictures"));
}

#[test]
fn known_folders_are_full_paths_and_the_data_folder_is_the_callers() {
    let setup = Setup::new("fs-known");
    let known = setup.fs.known_dirs("a").unwrap();
    for folder in [&known.home, &known.desktop, &known.downloads, &known.temp] {
        assert!(Path::new(folder.as_deref().unwrap()).is_absolute());
    }
    assert!(known.data.unwrap().ends_with("data/a"));
    assert_eq!(setup.fs.known_dirs("").unwrap().data, None);
}

#[test]
fn plugins_call_it_through_the_contract() {
    let setup = Setup::new("fs-service");
    let service = FsService(setup.fs.clone());
    let me = || Caller::of(&Arc::from("a"));
    let at = |path: &str| At { path: path.into() };
    wait(service.create_dir(me(), at("d"))).unwrap();
    wait(service.write(me(), text("d/f", "a"))).unwrap();
    wait(service.append(me(), text("d/f", "b"))).unwrap();
    assert_eq!(wait(service.read(me(), range("d/f"))).unwrap().size, 2);
    assert_eq!(wait(service.list(me(), at("d"))).unwrap().entries.len(), 1);
    let paths = vec!["d/f".into()];
    let found = wait(service.stat(me(), Stat { paths })).unwrap();
    assert_eq!(found[0].state, State::Present);
    let rename = Rename {
        from: "d/f".into(),
        to: "d/g".into(),
        replace: false,
    };
    wait(service.rename(me(), rename)).unwrap();
    wait(service.trash(me(), at("d/g"))).unwrap();
    let folder = Remove {
        path: "d".into(),
        ..Remove::default()
    };
    wait(service.remove(me(), folder)).unwrap();
    assert!(wait(service.known_dirs(me(), ())).unwrap().home.is_some());
    let refused = wait(service.read(me(), range("d/g"))).unwrap_err();
    assert_eq!(refused.code, "not-found");
}

fn hooked(path: &str, content: &str) -> Edit {
    Edit {
        path: path.into(),
        content: content.into(),
        undo: vec![Step::CutItems {
            under: vec!["hooks".into()],
            words: "/h/fuyu".into(),
        }],
        lasts: Lasts::UntilOff,
        from: None,
    }
}

const OURS: &str = r#"{"a":1,"hooks":{"Stop":[{"command":"/h/fuyu stop"}]}}"#;

#[test]
fn an_edit_is_owed_until_it_is_undone() {
    let setup = Setup::new("fs-edit");
    let fs = &setup.fs;
    let (path, written) = setup.outside("settings.json");
    std::fs::write(&path, "{ \"a\": 1 }\r\n").unwrap();
    fs.edit("a", &hooked(&written, OURS)).unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), OURS);
    let rows = setup.owed.rows();
    assert_eq!((rows.len(), &*rows[0].0, rows[0].2), (1, "a", true));
    fs.edit("a", &hooked(&written, OURS)).unwrap();
    assert_eq!(setup.owed.rows().len(), 1);
    assert!(!fs.undo("b", &written).unwrap(), "that is not b's edit");
    assert!(fs.undo("a", &written).unwrap());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "{ \"a\": 1 }\r\n");
    assert!(setup.owed.rows().is_empty() && !fs.undo("a", &written).unwrap());
}

#[test]
fn an_edit_made_from_text_the_file_no_longer_holds_is_refused() {
    let setup = Setup::new("fs-edit-stale");
    let fs = &setup.fs;
    let (path, written) = setup.outside("settings.json");
    let edit = |from: &str| Edit { from: Some(from.into()), ..hooked(&written, OURS) };
    std::fs::write(&path, "{\"a\":2}").unwrap();
    for stale in ["{\"a\":1}", ""] {
        assert_eq!(fs.edit("a", &edit(stale)).unwrap_err().code, Code::Busy);
    }
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "{\"a\":2}");
    assert!(setup.owed.rows().is_empty());
    fs.edit("a", &edit("{\"a\":2}")).unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), OURS);
}

#[test]
fn the_text_is_looked_at_again_just_before_the_new_file_takes_its_place() {
    let setup = Setup::new("fs-edit-late");
    let (path, _) = setup.outside("settings.json");
    std::fs::write(&path, "outside").unwrap();
    let late =
        super::edit::write(&path, "ours", Some("read earlier"), &Call::default()).unwrap_err();
    assert_eq!(late.code, Code::Busy);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "outside");
    assert_eq!(
        std::fs::read_dir(path.parent().unwrap()).unwrap().count(),
        1
    );
    super::edit::write(&path, "ours", Some("outside"), &Call::default()).unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "ours");
}

#[test]
fn a_file_and_folder_made_for_an_edit_go_away_with_it() {
    let setup = Setup::new("fs-edit-made");
    let fs = &setup.fs;
    let (path, written) = setup.outside("tool/settings.json");
    let bare = OURS.replace("\"a\":1,", "");
    fs.edit("a", &hooked(&written, &bare)).unwrap();
    let row = setup.owed.rows().remove(0);
    fs.put_back(&row.0, &row.1, &row.3).unwrap();
    assert!(!path.parent().unwrap().exists());
    fs.put_back(&row.0, &row.1, &row.3).unwrap();
    fs.edit("a", &hooked(&written, &bare)).unwrap();
    std::fs::write(path.with_file_name("theirs"), "x").unwrap();
    assert!(fs.undo("a", &written).unwrap());
    assert!(!path.exists() && path.with_file_name("theirs").exists());
}

#[test]
fn an_edit_that_fails_owes_nothing() {
    let setup = Setup::new("fs-edit-fails");
    let fs = &setup.fs;
    let (path, written) = setup.outside("settings.json");
    assert_eq!(code(fs.edit("a", &hooked(&written, "{ no"))), Code::Invalid);
    assert!(!path.exists());
    std::fs::write(&path, [0xff, 0xfe]).unwrap();
    assert_eq!(code(fs.edit("a", &hooked(&written, OURS))), Code::Invalid);
    assert_eq!(std::fs::read(&path).unwrap(), [0xff, 0xfe]);
    assert!(setup.owed.rows().is_empty());
    std::fs::write(&path, "{}").unwrap();
    fs.edit("a", &hooked(&written, OURS)).unwrap();
    std::fs::write(&path, "{ broken by hand").unwrap();
    assert_eq!(code(fs.undo("a", &written)), Code::Invalid);
    assert_eq!(setup.owed.rows().len(), 1, "it is still owed");
}

#[test]
fn stale_restoration_of_an_identical_edit_leaves_the_new_edit_owed() {
    let setup = Setup::new("fs-edit-revision");
    let (path, written) = setup.outside("settings.json");
    let before = r#"{"a":1}"#;
    fs::write(&path, before).unwrap();
    let edit = hooked(&written, OURS);
    setup.fs.edit("a", &edit).unwrap();
    let old = setup.owed.rows().remove(0);
    assert!(setup.fs.undo("a", &written).unwrap());
    setup.fs.edit("a", &edit).unwrap();
    setup.fs.put_back(&old.0, &old.1, &old.3).unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), OURS);
    assert!(setup.fs.undo("a", &written).unwrap());
    assert_eq!(fs::read_to_string(path).unwrap(), before);
}

#[test]
fn moving_across_volumes_does_not_remove_a_replacement_source() {
    let setup = Setup::new("fs-move-changed");
    let path = setup.own("source");
    fs::write(&path, b"one").unwrap();
    let file = File::open(&path).unwrap();
    let original = files::file_identity(&file).unwrap();
    fs::rename(&path, setup.own("previous")).unwrap();
    fs::write(&path, b"two").unwrap();
    let found = fs::metadata(&path).unwrap();
    assert!(remove_original(&path, original, &found, &Call::default()).is_err());
    assert_eq!(fs::read(path).unwrap(), b"two");
}

#[test]
fn a_different_directory_with_the_same_folded_name_uses_the_bin() {
    let setup = Setup::new("fs-case-volume");
    let other = setup.dir.join("data").join("A");
    match fs::create_dir(&other) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
            let alias = other.join("file");
            fs::write(&alias, "mine").unwrap();
            let remove = Remove {
                path: to_slash(&alias),
                ..Remove::default()
            };
            setup.fs.remove("a", &remove).unwrap();
            assert_eq!(setup.binned(), 0);
            return;
        }
        Err(error) => panic!("{error}"),
    }
    let path = other.join("file");
    fs::write(&path, "keep").unwrap();
    let remove = Remove {
        path: to_slash(&path),
        ..Remove::default()
    };
    setup.fs.remove("a", &remove).unwrap();
    assert_eq!(setup.binned(), 1);
}

#[test]
fn releasing_a_plugin_stops_a_write_delayed_while_resolving_its_destination() {
    use std::sync::mpsc;

    let dir = TestDir::new("fs-release-write");
    let path = dir.join("outside");
    fs::write(&path, b"original").unwrap();
    let data = dir.join("data");
    let (ready, reached) = mpsc::channel();
    let (resume, paused) = mpsc::channel();
    let paused = Mutex::new(paused);
    let places = Places::new(
        Arc::new(move |owner| data.join(owner)),
        Arc::new(move |_| {
            ready.send(()).unwrap();
            paused.lock().unwrap().recv().unwrap();
        }),
    );
    let blobs = Blobs::new(dir.join("spill"), places.clone());
    let service = FsService(Fs::new(places, blobs, Arc::new(InMemory::default())));
    let pending = service.write(Caller::of(&Arc::from("a")), text(&to_slash(&path), "late"));
    reached.recv_timeout(Duration::from_secs(10)).unwrap();
    service.0.release("a");
    resume.send(()).unwrap();
    assert_eq!(wait(pending).unwrap_err().code, "gone");
    assert_eq!(fs::read(path).unwrap(), b"original");
}
