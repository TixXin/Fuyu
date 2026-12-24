use std::{
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
    time::{Duration, Instant},
};

use app_system_base::{
    Code,
    flow::{Heard, begin},
    path::to_slash,
    test_dir::TestDir,
    trace::{Trace, Tracer},
};
use fuyu_system_base::Parts;
use zip::ZipArchive;

use super::*;

const OWNER: &str = "@a/first";

struct Setup {
    dir: TestDir,
    places: Places,
    traced: Arc<Mutex<Vec<Trace>>>,
}

fn setup(name: &str) -> Setup {
    let dir = TestDir::new(name);
    let traced: Arc<Mutex<Vec<Trace>>> = Arc::default();
    let tracer: Tracer = {
        let traced = Arc::clone(&traced);
        Arc::new(move |trace| {
            traced
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(trace);
        })
    };
    let data = dir.join("data");
    let places = Places::new(Arc::new(move |owner: &str| data.join(owner)), tracer);
    Setup {
        dir,
        places,
        traced,
    }
}

impl Setup {
    fn put(&self, name: &str, content: &[u8]) -> String {
        let path = self.dir.join(name);
        fs::create_dir_all(path.parent().expect("a folder")).expect("folders");
        fs::write(&path, content).expect("a file");
        to_slash(&path)
    }

    fn path(&self, name: &str) -> String {
        to_slash(&self.dir.join(name))
    }

    fn pack(&self, paths: &[&str], to: &str) -> Result<Vec<Progress>> {
        let request = Create {
            paths: paths.iter().map(|path| (*path).to_owned()).collect(),
            to: self.path(to),
        };
        let mut told = Vec::new();
        create(
            &self.places,
            OWNER,
            &request,
            &AtomicBool::new(false),
            |progress| {
                told.push(progress);
                Ok(())
            },
        )?;
        Ok(told)
    }

    fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(self.dir.path())
            .expect("the folder")
            .map(|entry| {
                let entry = entry.expect("an entry");
                entry.file_name().to_string_lossy().into_owned()
            })
            .collect();
        names.sort();
        names
    }
}

fn inside(path: &Path) -> Vec<(String, String)> {
    let mut zip = ZipArchive::new(File::open(path).expect("a zip")).expect("readable");
    (0..zip.len())
        .map(|index| {
            let mut entry = zip.by_index(index).expect("an entry");
            let name = entry.name().expect("a name").into_owned();
            let mut content = String::new();
            entry.read_to_string(&mut content).expect("whole");
            (name, content)
        })
        .collect()
}

fn pair(name: &str, content: &str) -> (String, String) {
    (name.to_owned(), content.to_owned())
}

fn sources(paths: &[PathBuf]) -> Vec<gather::Source> {
    let source = |path: &PathBuf| gather::Source {
        name: name::of(&to_slash(path)),
        path: path.clone(),
    };
    paths.iter().map(source).collect()
}

#[cfg(windows)]
fn link_folder(to: &Path, link: &Path) {
    let written = |path: &Path| path.to_string_lossy().replace('/', "\\");
    let made = std::process::Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(written(link))
        .arg(written(to))
        .output()
        .expect("mklink");
    assert!(made.status.success());
}

#[cfg(unix)]
fn link_folder(to: &Path, link: &Path) {
    std::os::unix::fs::symlink(to, link).expect("a link");
}

#[test]
fn files_and_folders_go_in_whole_with_their_names() {
    let setup = setup("archive-whole");
    let report = setup.put("报告/一月.txt", "第一页".as_bytes());
    setup.put("报告/附件/图.txt", b"picture");
    fs::create_dir(setup.dir.join("报告/空的")).expect("a folder");
    let note = setup.put("note.txt", b"note");
    let folder = setup.path("报告");
    let told = setup
        .pack(&[&folder, &note, &report], "包.zip")
        .expect("packed");
    assert_eq!(
        inside(&setup.dir.join("包.zip")),
        [
            pair("报告/一月.txt", "第一页"),
            pair("报告/空的/", ""),
            pair("报告/附件/图.txt", "picture"),
            pair("note.txt", "note"),
            pair("一月.txt", "第一页"),
        ]
    );
    let (first, last) = (&told[0], &told[told.len() - 1]);
    assert_eq!((first.files, first.of_files, first.bytes), (0, 4, 0));
    assert_eq!((last.files, last.of_files), (4, 4));
    assert_eq!((last.bytes, last.of_bytes), (29, 29));
    assert!(last.left_out.is_empty() && last.of_left_out == 0);
    let traced = setup.traced.lock().expect("the trail");
    assert_eq!(traced.len(), 4);
}

#[test]
fn two_of_the_same_name_both_go_in() {
    let setup = setup("archive-names");
    let paths = [
        setup.put("a/Read.me.txt", b"1"),
        setup.put("b/read.me.txt", b"2"),
        setup.put("c/read.me (1).txt", b"3"),
        setup.put("d/.env", b"4"),
        setup.put("e/.env", b"5"),
        setup.put("f/v1.2/x", b"6"),
        setup.put("g/v1.2/x", b"7"),
    ];
    let folders = [setup.path("f/v1.2"), setup.path("g/v1.2")];
    let mut given: Vec<&str> = paths[..5].iter().map(String::as_str).collect();
    given.extend(folders.iter().map(String::as_str));
    setup.pack(&given, "out.zip").expect("packed");
    let names: Vec<String> = inside(&setup.dir.join("out.zip"))
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    assert_eq!(
        names,
        [
            "Read.me.txt",
            "read.me (1).txt",
            "read.me (1) (1).txt",
            ".env",
            ".env (1)",
            "v1.2/x",
            "v1.2 (1)/x"
        ]
    );
}

#[test]
fn links_inside_are_left_out_and_a_link_that_was_picked_is_followed() {
    let setup = setup("archive-links");
    setup.put("secret/key.txt", b"key");
    setup.put("work/a.txt", b"a");
    link_folder(&setup.dir.join("secret"), &setup.dir.join("work/out"));
    link_folder(&setup.dir.join("work"), &setup.dir.join("picked"));
    let picked = setup.path("picked");
    let missing = setup.path("gone.txt");
    let told = setup.pack(&[&missing, &picked], "out.zip").expect("packed");
    assert_eq!(
        inside(&setup.dir.join("out.zip")),
        [pair("picked/a.txt", "a")]
    );
    let last = &told[told.len() - 1];
    assert_eq!(last.left_out, ["gone.txt", "picked/out"]);
    assert_eq!(last.of_left_out, 2);
}

#[test]
fn only_the_first_few_left_out_are_named() {
    let setup = setup("archive-left-out");
    let there = setup.put("there.txt", b"x");
    let mut paths: Vec<String> = (0..5).map(|n| setup.path(&format!("gone-{n}"))).collect();
    paths.push(there);
    let paths: Vec<&str> = paths.iter().map(String::as_str).collect();
    let told = setup.pack(&paths, "out.zip").expect("packed");
    let last = &told[told.len() - 1];
    assert_eq!(last.left_out, ["gone-0", "gone-1", "gone-2"]);
    assert_eq!(last.of_left_out, 5);
}

#[test]
fn nothing_is_written_over_and_nothing_to_pack_leaves_nothing() {
    let setup = setup("archive-refused");
    let note = setup.put("note.txt", b"note");
    setup.put("taken.zip", b"mine");
    let before = setup.names();
    let refused = setup.pack(&[&note], "taken.zip").expect_err("taken");
    assert_eq!(refused.code, Code::Invalid);
    assert_eq!(
        fs::read(setup.dir.join("taken.zip")).expect("kept"),
        b"mine"
    );
    let empty = setup.pack(&[], "out.zip").expect_err("nothing");
    assert_eq!(empty.code, Code::Invalid);
    let gone = setup.path("gone.txt");
    let nothing = setup.pack(&[&gone], "out.zip").expect_err("gone");
    assert_eq!(nothing.code, Code::NotFound);
    let nowhere = setup
        .pack(&[&note], "no/such/out.zip")
        .expect_err("no folder");
    assert_eq!(nowhere.code, Code::NotFound);
    assert_eq!(setup.names(), before);
}

#[test]
fn a_zip_that_appeared_meanwhile_is_kept() {
    let setup = setup("archive-race");
    let note = PathBuf::from(setup.put("note.txt", b"note"));
    let to = setup.dir.join("out.zip");
    let go = AtomicBool::new(false);
    let plan = gather::gather(sources(&[note]), LIMITS, &go).expect("gathered");
    fs::write(&to, b"theirs").expect("theirs");
    let refused = pack::pack(&to, plan, MAX_BYTES, &go, |_| Ok(())).expect_err("taken");
    assert_eq!(refused.code, Code::Invalid);
    assert_eq!(fs::read(&to).expect("kept"), b"theirs");
    assert_eq!(setup.names(), ["note.txt", "out.zip"]);
}

#[test]
fn too_much_is_refused_before_anything_is_written() {
    let setup = setup("archive-limits");
    setup.put("in/a", b"12345");
    setup.put("in/b/c/d", b"12345");
    let root = [setup.dir.join("in")];
    let go = AtomicBool::new(false);
    let refused = |limits: Limits| {
        let gathered = gather::gather(sources(&root), limits, &go);
        gathered.err().map(|error| error.code)
    };
    let fits = Limits {
        files: 2,
        folders: 3,
        bytes: 10,
        depth: 3,
    };
    assert_eq!(refused(fits), None);
    for limits in [
        Limits { files: 1, ..fits },
        Limits { folders: 2, ..fits },
        Limits { bytes: 9, ..fits },
        Limits { depth: 2, ..fits },
    ] {
        assert_eq!(refused(limits), Some(Code::Invalid));
    }
}

#[test]
fn a_file_that_grew_past_the_limit_or_went_away_leaves_no_half_archive() {
    let setup = setup("archive-changed");
    let grown = PathBuf::from(setup.put("grown", b"1"));
    let gone = PathBuf::from(setup.put("gone", b"22"));
    let to = setup.dir.join("out.zip");
    let go = AtomicBool::new(false);
    let plan = || gather::gather(sources(&[grown.clone(), gone.clone()]), LIMITS, &go);
    let (first, second) = (plan().expect("one"), plan().expect("two"));
    fs::remove_file(&gone).expect("removed");
    let mut last = Progress::default();
    pack::pack(&to, first, MAX_BYTES, &go, |progress| {
        last = progress;
        Ok(())
    })
    .expect("the rest is packed");
    assert_eq!((last.files, last.of_files, last.of_bytes), (1, 1, 1));
    assert_eq!(last.left_out, ["gone"]);
    fs::remove_file(&to).expect("removed");
    fs::write(&grown, vec![7; 300_000]).expect("grown");
    let refused = pack::pack(&to, second, 200_000, &go, |_| Ok(())).expect_err("too big");
    assert_eq!(refused.code, Code::Invalid);
    assert_eq!(setup.names(), ["grown"]);
}

#[test]
fn a_dropped_call_stops_and_leaves_nothing() {
    let setup = setup("archive-dropped");
    for n in 0..40 {
        let noise: Vec<u8> = (0..200_000u32)
            .map(|at| (at.wrapping_mul(2_654_435_761 ^ n) >> 13) as u8)
            .collect();
        setup.put(&format!("in/{n}"), &noise);
    }
    let service = ArchiveService::new(setup.places.clone());
    let request = Create {
        paths: vec![setup.path("in")],
        to: setup.path("out.zip"),
    };
    let (began, begins) = std::sync::mpsc::channel();
    let out = Out::new(Parts::new(Arc::new(move |_| {
        let _ = began.send(());
        thread::sleep(Duration::from_millis(100));
    })));
    let mut call: app_system_base::flow::Flow = {
        let service = Arc::new(service);
        Box::pin(async move { service.create(Caller::default(), request, out).await })
    };
    assert!(begin(&mut call).is_pending());
    begins
        .recv_timeout(Duration::from_secs(20))
        .expect("it began");
    assert_eq!(setup.names().len(), 2);
    drop(call);
    let until = Instant::now() + Duration::from_secs(20);
    while setup.names() != ["in"] {
        assert!(Instant::now() < until, "{:?}", setup.names());
        thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn a_call_is_answered_and_told_how_far_it_is() {
    let setup = setup("archive-service");
    let note = setup.put("note.txt", b"note");
    let service = ArchiveService::new(setup.places.clone());
    let heard = Heard::default();
    let request = Create {
        paths: vec![note],
        to: setup.path("out.zip"),
    };
    let caller = Caller::of(&Arc::from(OWNER));
    let done = oneshot::wait(service.create(caller, request, heard.out()));
    done.expect("packed");
    let told = heard.take();
    assert_eq!(told.len(), 2);
    assert_eq!(told[1]["ofFiles"], 1);
    assert!(setup.dir.join("out.zip").is_file());
}
