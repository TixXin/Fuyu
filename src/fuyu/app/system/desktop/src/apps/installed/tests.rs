use std::sync::atomic::{AtomicUsize, Ordering};

use app_system_base::{
    Code,
    contract::{Caller, Failure},
    flow::{Heard as Told, begin},
    oneshot,
    test_dir::TestDir,
    trace::{Trace, silent},
};
use fuyu_system_desktop::apps::{Activate, Apps as Contract, Launch, Source};

use super::{tidy::walk, *};
use crate::apps::{Apps, AppsService, System};

const FAST: Pace = Pace {
    quiet: Duration::from_millis(40),
    longest: Duration::from_millis(400),
    shows: Duration::from_millis(200),
    look: Duration::from_millis(5),
};
const PATIENCE: Duration = Duration::from_secs(10);

#[derive(Default)]
struct Fake {
    found: Mutex<Vec<Found>>,
    ring: Mutex<Option<Ring>>,
    listed: AtomicUsize,
    launched: Mutex<Vec<Target>>,
    handed: Mutex<Vec<PathBuf>>,
    seen: Mutex<Vec<Seen>>,
    raised: Mutex<Vec<u64>>,
}

struct Unwatched(Arc<Fake>);

impl Drop for Unwatched {
    fn drop(&mut self) {
        *self.0.ring.lock().unwrap() = None;
    }
}

struct Shared(Arc<Fake>);

impl Shelf for Shared {
    fn found(&self) -> Result<Vec<Found>> {
        self.0.listed.fetch_add(1, Ordering::SeqCst);
        Ok(self.0.found.lock().unwrap().clone())
    }

    fn order(&self, name: &str) -> Vec<u8> {
        name.to_lowercase().into_bytes()
    }

    fn launch(&self, target: &Target, files: &[PathBuf]) -> Result<()> {
        self.0.launched.lock().unwrap().push(target.clone());
        self.0.handed.lock().unwrap().extend_from_slice(files);
        Ok(())
    }

    fn seek(&self, _: &Target) -> Result<Seen> {
        let mut seen = self.0.seen.lock().unwrap();
        Ok(if seen.len() > 1 { seen.remove(0) } else { seen[0] })
    }

    fn raise(&self, window: u64) -> Result<()> {
        self.0.raised.lock().unwrap().push(window);
        Ok(())
    }

    fn watch(&self, ring: Ring) -> Box<dyn Any> {
        *self.0.ring.lock().unwrap() = Some(ring);
        Box::new(Unwatched(Arc::clone(&self.0)))
    }
}

impl Fake {
    fn library(self: &Arc<Self>, trace: Tracer) -> Arc<Library> {
        let mut library = Library::new(Arc::new(Shared(Arc::clone(self))), trace);
        library.pace = FAST;
        Arc::new(library)
    }

    fn ring(&self) {
        let ring = self.ring.lock().unwrap().clone();
        ring.expect("someone listens")();
    }

    fn listed(&self) -> usize {
        self.listed.load(Ordering::SeqCst)
    }

    fn is_watched(&self) -> bool {
        self.ring.lock().unwrap().is_some()
    }
}

fn wait_until(what: &str, check: impl Fn() -> bool) {
    let began = Instant::now();
    while !check() {
        assert!(began.elapsed() < PATIENCE, "{what}");
        thread::sleep(Duration::from_millis(5));
    }
}

fn link(name: &str, folder: &str, root: &str) -> Found {
    Found {
        name: name.into(),
        path: format!("{root}/{folder}/{name}.lnk"),
        folder: folder.into(),
        source: Source::StartMenu,
        file: name.into(),
        program: None,
        same: None,
    }
}

fn runs(found: Found, same: &str) -> Found {
    Found {
        same: Some(same.into()),
        ..found
    }
}

fn names(found: Vec<Found>) -> Vec<String> {
    let kept = tidy(found, |name| name.to_lowercase().into_bytes());
    kept.into_iter().map(|one| one.name).collect()
}

#[test]
fn uninstallers_help_and_licences_are_left_out_but_programs_named_like_them_stay() {
    let noise = [
        "Uninstall Foo",
        "Foo Uninstall",
        "卸载 Foo",
        "Foo 卸载",
        "ReadMe",
        "Foo Read Me first",
        "Help and Support",
        "Help File",
        "Foo Help",
        "帮助中心",
        "Foo 帮助",
        "License",
        "Licence terms",
        "Foo License Agreement",
        "Foo Website",
        "Foo 网站",
    ];
    let programs = [
        "Geek Uninstaller",
        "HelpNDoc",
        "Helpful",
        "网站助手",
        "Licensed Player",
        "Website Builder",
        "Spreadme",
    ];
    let all = noise.iter().chain(&programs);
    let mut kept = names(all.map(|name| link(name, "", "a")).collect());
    let mut wanted = programs.map(str::to_owned);
    kept.sort();
    wanted.sort();
    assert_eq!(kept, wanted);
    let translated = Found {
        file: "Uninstall".into(),
        ..link("移除", "Foo", "a")
    };
    assert!(names(vec![translated]).is_empty());
    let store = Found {
        source: Source::Store,
        ..link("Get Help", "", "a")
    };
    assert_eq!(names(vec![store]), ["Get Help"]);
}

#[test]
fn a_program_is_listed_once_and_its_other_names_are_kept_to_find_it_by() {
    let store = Found {
        name: "计算器".into(),
        path: r"shell:AppsFolder\Calc_1234567890abc!App".into(),
        source: Source::Store,
        file: "Calculator".into(),
        ..runs(link("", "", ""), "Calc_1234567890abc!App")
    };
    let word = Found {
        program: Some("WINWORD".into()),
        ..runs(link("Word", "", "all"), "C:\\WinWord.exe\0")
    };
    let kept = tidy(
        vec![
            store.clone(),
            word,
            runs(link("Calc", "Tools", "all"), "calc_1234567890abc!app"),
            runs(link("Word 2024", "Office", "mine"), "c:\\winword.exe\0"),
            runs(
                link("Word Safe", "Office", "mine"),
                "c:\\winword.exe\0/safe",
            ),
        ],
        |name| name.to_lowercase().into_bytes(),
    );
    let seen: Vec<_> = kept
        .iter()
        .map(|one| (one.name.as_str(), one.path.as_str(), one.aliases.join(",")))
        .collect();
    assert_eq!(
        seen,
        [
            ("Word", "all//Word.lnk", "WINWORD,Word 2024".to_owned()),
            ("Word Safe", "mine/Office/Word Safe.lnk", String::new()),
            ("计算器", store.path.as_str(), "Calculator,Calc".to_owned()),
        ]
    );
}

#[test]
fn the_same_name_is_kept_once_a_folder_and_again_in_another() {
    let found = vec![
        runs(link("Foo", "Suite", "all"), "1"),
        runs(link("foo", "suite", "mine"), "2"),
        runs(link("Foo", "Other", "mine"), "3"),
    ];
    let kept = tidy(found, |name| name.to_lowercase().into_bytes());
    let paths: Vec<_> = kept.iter().map(|one| one.path.as_str()).collect();
    assert_eq!(paths, ["mine/Other/Foo.lnk", "all/Suite/Foo.lnk"]);
}

#[test]
fn folders_are_searched_three_deep_for_the_right_kind_of_entry() {
    let dir = TestDir::new("apps-walk");
    std::fs::create_dir_all(dir.join("A/B/C")).unwrap();
    std::fs::create_dir_all(dir.join("Fake.lnk")).unwrap();
    std::fs::create_dir_all(dir.join("A/Bundle.app/Inner.app")).unwrap();
    let files = [
        "Top.LNK",
        "A/one.lnk",
        "A/B/two.url",
        "A/B/C/three.lnk",
        ".hidden.lnk",
        ".lnk",
        "note.txt",
    ];
    for file in files {
        std::fs::write(dir.join(file), "").unwrap();
    }
    let seen: Vec<_> = walk(dir.path(), &["lnk", "url"], false)
        .into_iter()
        .map(|one| (one.stem, one.folder))
        .collect();
    let wanted = [("Top", ""), ("one", "A"), ("two", "A / B")];
    assert_eq!(seen, wanted.map(|(a, b)| (a.to_owned(), b.to_owned())));
    let bundles = walk(dir.path(), &["app"], true);
    assert_eq!(bundles.len(), 1);
    assert_eq!(bundles[0].stem, "Bundle");
    assert!(walk(&dir.join("gone"), &["lnk"], false).is_empty());
}

#[test]
fn a_change_is_told_once_things_are_quiet_and_only_when_the_list_differs() {
    let fake = Arc::new(Fake::default());
    let library = fake.library(silent());
    assert!(!fake.is_watched());
    let (first, second) = (Told::default(), Told::default());
    let mut one = library.watch_changed(first.out());
    let mut two = library.watch_changed(second.out());
    assert!(begin(&mut one).is_pending() && begin(&mut two).is_pending());
    wait_until("the first list", || fake.listed() == 1);

    fake.ring();
    wait_until("a second look", || fake.listed() == 2);
    *fake.found.lock().unwrap() = vec![link("Foo", "", "a")];
    for _ in 0..5 {
        fake.ring();
    }
    wait_until("a third look", || fake.listed() == 3);
    let mut heard = Vec::new();
    let began = Instant::now();
    while heard.is_empty() && began.elapsed() < PATIENCE {
        heard = first.take();
        thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(heard, [serde_json::Value::Null]);
    drop(one);
    assert!(fake.is_watched());

    fake.found.lock().unwrap().clear();
    fake.ring();
    wait_until("a fourth look", || fake.listed() == 4);
    drop(two);
    wait_until("the end of the watch", || !fake.is_watched());
    assert!(first.take().is_empty());
    assert_eq!(fake.listed(), 4);

    let mut again = library.watch_changed(first.out());
    assert!(begin(&mut again).is_pending());
    wait_until("a new watch", || fake.is_watched() && fake.listed() == 5);
}

#[test]
fn only_programs_are_started_and_each_start_is_noted() {
    let dir = TestDir::new("apps-launch");
    let kind = PROGRAMS[0];
    let program = dir.join(&format!("Foo.{kind}"));
    std::fs::write(&program, "").unwrap();
    std::fs::write(dir.join("note.txt"), "").unwrap();
    let fake = Arc::new(Fake::default());
    let noted: Arc<Mutex<Vec<Trace>>> = Arc::default();
    let notes = Arc::clone(&noted);
    let library = fake.library(Arc::new(move |trace| notes.lock().unwrap().push(trace)));
    let path = to_slash(&program);
    let gone = to_slash(&dir.join(&format!("gone.{kind}")));
    let failed = |path: &str| library.launch("a", path, &[]).map_err(|error| error.code);
    for wrong in [
        "",
        "Foo.lnk",
        "https://example.com",
        "shell:AppsFolder\\",
        &to_slash(&dir.join("note.txt")),
        &format!("{path}\n"),
    ] {
        assert_eq!(failed(wrong), Err(Code::Invalid), "{wrong}");
    }
    assert_eq!(failed(&gone), Err(Code::NotFound));
    assert_eq!(failed(&path), Ok(()));
    let mut wanted = vec![Target::File(program)];
    if cfg!(windows) {
        assert_eq!(failed("SHELL:appsfolder/X_1!App"), Ok(()));
        wanted.push(Target::App("X_1!App".into()));
        assert_eq!(
            failed(&format!("{}/note.txt:x.exe", to_slash(dir.path()))),
            Err(Code::Invalid)
        );
    }
    assert_eq!(*fake.launched.lock().unwrap(), wanted);
    let noted = noted.lock().unwrap();
    assert_eq!(noted.len(), wanted.len());
    assert!(
        noted
            .iter()
            .all(|one| one.plugin == "a" && one.what == What::Program)
    );
    assert_eq!(noted[0].detail, path);
}

#[test]
fn only_files_that_are_there_are_handed_over() {
    let dir = TestDir::new("apps-files");
    let program = dir.join(&format!("Foo.{}", PROGRAMS[0]));
    let note = dir.join("a note.txt");
    std::fs::write(&program, "").unwrap();
    std::fs::write(&note, "").unwrap();
    let fake = Arc::new(Fake::default());
    let library = fake.library(silent());
    let open = |file: String| {
        let done = library.launch("a", &to_slash(&program), &[file]);
        done.map_err(|error| error.code)
    };
    assert_eq!(open("a note.txt".into()), Err(Code::Invalid));
    assert_eq!(open(to_slash(&dir.join("gone.txt"))), Err(Code::NotFound));
    assert!(fake.launched.lock().unwrap().is_empty());
    assert_eq!(open(to_slash(&note)), Ok(()));
    assert_eq!(*fake.handed.lock().unwrap(), [note]);
}

#[test]
fn a_program_in_the_tray_is_started_again_and_one_that_is_not_running_is_not() {
    let dir = TestDir::new("apps-activate");
    let program = dir.join(&format!("Foo.{}", PROGRAMS[0]));
    std::fs::write(&program, "").unwrap();
    let path = to_slash(&program);
    let cases = [
        (vec![Seen::Window(7)], Ok(()), 0, vec![7]),
        (vec![Seen::Gone], Err(Code::Gone), 0, vec![]),
        (vec![Seen::Hidden, Seen::Hidden, Seen::Window(9)], Ok(()), 1, vec![9]),
        (vec![Seen::Hidden], Err(Code::Failed), 1, vec![]),
    ];
    for (seen, wanted, starts, raised) in cases {
        let fake = Arc::new(Fake::default());
        *fake.seen.lock().unwrap() = seen;
        let done = fake.library(silent()).activate("a", &path);
        assert_eq!(done.map_err(|error| error.code), wanted);
        assert_eq!(fake.launched.lock().unwrap().len(), starts);
        assert_eq!(*fake.raised.lock().unwrap(), raised);
    }
}

#[test]
fn files_and_activation_need_the_user() {
    let fake = Arc::new(Fake::default());
    let service = AppsService {
        apps: Arc::new(Apps::new(Arc::new(System), Default::default())),
        library: fake.library(silent()),
    };
    let open = Launch::new("b".into()).with_files(vec!["c".into()]);
    let refused = oneshot::wait(service.launch(Caller::default(), open)).unwrap_err();
    assert_eq!(refused.code, Failure::UNSUPPORTED);
    let show = Activate::new("b".into());
    let refused = oneshot::wait(service.activate(Caller::default(), show)).unwrap_err();
    assert_eq!(refused.code, Failure::UNSUPPORTED);
    assert!(fake.launched.lock().unwrap().is_empty());
}

#[test]
fn the_service_lists_what_was_found_away_from_the_calling_thread() {
    let fake = Arc::new(Fake::default());
    *fake.found.lock().unwrap() = vec![link("b", "", "x"), link("A", "", "x")];
    let service = AppsService {
        apps: Arc::new(Apps::new(Arc::new(System), Default::default())),
        library: fake.library(silent()),
    };
    let listed = oneshot::wait(service.installed(Caller::default(), ())).unwrap();
    let names: Vec<_> = listed.iter().map(|one| one.name.as_str()).collect();
    assert_eq!(names, ["A", "b"]);
    let request = Launch::new("b".into());
    let refused = oneshot::wait(service.launch(Caller::default(), request)).unwrap_err();
    assert_eq!(refused.code, Failure::BAD_PARAMS);
}
