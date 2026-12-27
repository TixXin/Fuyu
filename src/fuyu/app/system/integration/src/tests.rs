use std::{
    collections::BTreeSet,
    fs,
    sync::{Arc, Mutex},
};

use app_system_base::{
    Code, Error, Result,
    oneshot::wait,
    path::to_slash,
    subscription::Subscription,
    test_dir::TestDir,
    trace::{What, silent},
};

use super::*;

#[derive(Default)]
struct Screen {
    windows: Vec<Candidate>,
    hidden: BTreeSet<isize>,
    shown: Option<OnShown>,
    orphan_sweeps: usize,
}

#[derive(Default)]
struct FakeOsd {
    screen: Arc<Mutex<Screen>>,
    cannot_watch: bool,
}

impl Osd for FakeOsd {
    fn find(&self) -> Vec<Candidate> {
        self.screen.lock().unwrap().windows.clone()
    }

    fn inspect(&self, hwnd: isize) -> Option<Candidate> {
        self.find().into_iter().find(|window| window.hwnd == hwnd)
    }

    fn hide(&self, record: &Record) -> bool {
        self.screen.lock().unwrap().hidden.insert(record.hwnd)
    }

    fn verify(&self, record: &Record) -> bool {
        self.inspect(record.hwnd)
            .is_some_and(|window| window.pid == record.pid)
    }

    fn restore(&self, record: &Record) {
        self.screen.lock().unwrap().hidden.remove(&record.hwnd);
    }

    fn restore_orphans(&self) {
        self.screen.lock().unwrap().orphan_sweeps += 1;
    }

    fn watch(&self, shown: OnShown) -> Result<Subscription> {
        if self.cannot_watch {
            return Err(Error::failed("no"));
        }
        self.screen.lock().unwrap().shown = Some(shown);
        let screen = Arc::clone(&self.screen);
        Ok(Subscription::new(move || {
            screen.lock().unwrap().shown = None
        }))
    }
}

#[derive(Default)]
struct Opened(Mutex<Vec<Target>>, Mutex<Vec<Vec<Folder>>>);

impl Launcher for Opened {
    fn launch(&self, target: &Target) -> Result<()> {
        self.0.lock().unwrap().push(target.clone());
        Ok(())
    }

    fn reveal(&self, folders: &[Folder]) -> Result<()> {
        self.1.lock().unwrap().push(folders.to_vec());
        Ok(())
    }
}

fn flyout(hwnd: isize) -> Candidate {
    Candidate {
        hwnd,
        pid: 7,
        process_name: "explorer.exe".into(),
        class_name: "XamlExplorerHostIslandWindow".into(),
        width: 192,
        height: 48,
        is_topmost: true,
        is_no_activate: true,
        has_xaml_bridge_child: true,
        ..Candidate::default()
    }
}

fn shell(dir: &TestDir, osd: Arc<FakeOsd>) -> Shell {
    let data_dir = dir.path().to_owned();
    Shell::new(Setup {
        data_dir,
        launcher: Arc::new(Opened::default()),
        trace: silent(),
        osd: Some(osd),
    })
}

fn hidden(osd: &FakeOsd) -> Vec<isize> {
    osd.screen.lock().unwrap().hidden.iter().copied().collect()
}

fn appear(osd: &FakeOsd, hwnd: isize) {
    let shown = {
        let mut screen = osd.screen.lock().unwrap();
        screen.windows.push(flyout(hwnd));
        screen.shown.take()
    };
    let watching = shown.is_some();
    if let Some(shown) = shown {
        shown(hwnd);
        osd.screen.lock().unwrap().shown = Some(shown);
    }
    assert!(watching, "nobody is watching");
}

#[test]
fn the_flyout_is_hidden_while_anyone_asks_and_given_back_after_the_last() {
    let dir = TestDir::new("osd-holders");
    let osd = Arc::new(FakeOsd::default());
    osd.screen.lock().unwrap().windows.push(flyout(1));
    let shell = shell(&dir, osd.clone());
    shell.hide_system_osd("a", true).unwrap();
    shell.hide_system_osd("a", true).unwrap();
    shell.hide_system_osd("b", true).unwrap();
    appear(&osd, 2);
    assert_eq!(hidden(&osd), [1, 2]);
    let slip = fs::read_to_string(dir.path().join("native-osd-state.json")).unwrap();
    assert!(
        slip.contains("\"active\": true") && slip.contains("\"hwnd\": 2"),
        "{slip}"
    );
    shell.release("a");
    assert!(shell.is_hiding());
    shell.hide_system_osd("b", false).unwrap();
    assert!(!shell.is_hiding() && hidden(&osd).is_empty());
    assert!(osd.screen.lock().unwrap().shown.is_none());
    let slip = fs::read_to_string(dir.path().join("native-osd-state.json")).unwrap();
    assert!(
        slip.contains("\"active\": false") && !slip.contains("hwnd"),
        "{slip}"
    );
}

#[test]
fn dropping_and_a_crash_both_end_with_the_flyout_back() {
    let dir = TestDir::new("osd-crash");
    let osd = Arc::new(FakeOsd::default());
    osd.screen.lock().unwrap().windows.push(flyout(1));
    let first = shell(&dir, osd.clone());
    first.hide_system_osd("a", true).unwrap();
    drop(first);
    assert!(hidden(&osd).is_empty());

    let crashed = shell(&dir, osd.clone());
    crashed.hide_system_osd("a", true).unwrap();
    std::mem::forget(crashed);
    assert_eq!(hidden(&osd), [1]);
    let sweeps = osd.screen.lock().unwrap().orphan_sweeps;
    let after = shell(&dir, osd.clone());
    assert!(hidden(&osd).is_empty() && !after.is_hiding());
    assert_eq!(osd.screen.lock().unwrap().orphan_sweeps, sweeps + 1);
    drop(shell(&dir, osd.clone()));
    assert_eq!(osd.screen.lock().unwrap().orphan_sweeps, sweeps + 1);
}

#[test]
fn a_damaged_slip_still_sweeps_and_failures_leave_nothing_hidden() {
    let dir = TestDir::new("osd-damaged");
    fs::create_dir_all(dir.path()).unwrap();
    fs::write(dir.path().join("native-osd-state.json"), "not json").unwrap();
    let osd = Arc::new(FakeOsd {
        cannot_watch: true,
        ..FakeOsd::default()
    });
    osd.screen.lock().unwrap().windows.push(flyout(1));
    let shell = shell(&dir, osd.clone());
    assert_eq!(osd.screen.lock().unwrap().orphan_sweeps, 1);
    assert_eq!(
        shell.hide_system_osd("a", true).unwrap_err().code,
        Code::Failed
    );
    assert!(!shell.is_hiding() && hidden(&osd).is_empty());

    let blocked = TestDir::new("osd-unwritable");
    fs::create_dir_all(blocked.path().join("native-osd-state.json")).unwrap();
    let osd = Arc::new(FakeOsd::default());
    osd.screen.lock().unwrap().windows.push(flyout(1));
    let shell = self::shell(&blocked, osd.clone());
    assert!(shell.hide_system_osd("a", true).is_err());
    assert!(!shell.is_hiding() && hidden(&osd).is_empty());

    let without = Shell::new(Setup {
        data_dir: dir.path().into(),
        launcher: Arc::new(Opened::default()),
        trace: silent(),
        osd: None,
    });
    assert_eq!(
        without.hide_system_osd("a", true).unwrap_err().code,
        Code::Unsupported
    );
    without.hide_system_osd("a", false).unwrap();
}

#[test]
fn addresses_and_documents_open_and_programs_do_not() {
    let dir = TestDir::new("shell-open");
    fs::create_dir_all(dir.path()).unwrap();
    let file = |name: &str| {
        let path = dir.path().join(name);
        fs::write(&path, "x").unwrap();
        to_slash(&path)
    };
    let opened = Arc::new(Opened::default());
    let noted = Arc::new(Mutex::new(Vec::new()));
    let notes = Arc::clone(&noted);
    let shell = Shell::new(Setup {
        data_dir: dir.path().into(),
        launcher: opened.clone(),
        trace: Arc::new(move |trace| notes.lock().unwrap().push(trace)),
        osd: None,
    });
    let good = [
        "https://me:secret@example.com/a?b=1",
        "mailto:a@example.com",
        "steam://run/1",
        "ms-settings:sound",
    ];
    for target in good
        .map(str::to_owned)
        .into_iter()
        .chain([file("读书笔记.pdf"), to_slash(dir.path())])
    {
        shell
            .open("a", &target)
            .unwrap_or_else(|error| panic!("{target}: {error}"));
    }
    assert_eq!(opened.0.lock().unwrap().len(), 6);
    let refused = |target: &str| shell.open("a", target).unwrap_err().code;
    for target in [
        "",
        "relative/a.txt",
        "javascript:alert(1)",
        "FILE:///c:/x",
        "search-ms:query=x",
        "https://a\nb",
    ] {
        assert_eq!(refused(target), Code::Invalid, "{target}");
    }
    for name in [
        "run.exe",
        "run.BAT",
        "tool.ps1",
        "link.lnk",
        "site.webloc",
        "share.inetloc",
        "elsewhere.fileloc",
        "all.mpkg",
        "script.scptd",
        "Pane.prefPane",
        "trailing.cmd. ",
    ] {
        let path = file(name.trim_end_matches([' ', '.']));
        let asked = format!("{path}{}", &name[name.trim_end_matches([' ', '.']).len()..]);
        assert!(
            matches!(
                shell.open("a", &asked),
                Err(Error {
                    code: Code::Invalid | Code::NotFound,
                    ..
                })
            ),
            "{asked}"
        );
    }
    assert_eq!(
        refused(&to_slash(&dir.path().join("missing.txt"))),
        Code::NotFound
    );
    assert_eq!(opened.0.lock().unwrap().len(), 6);
    let noted = noted.lock().unwrap();
    assert!(
        noted
            .iter()
            .all(|trace| trace.plugin == "a" && trace.what == What::Program)
    );
    let names: Vec<&str> = noted.iter().map(|trace| trace.detail.as_str()).collect();
    assert_eq!(
        names[..4],
        [
            "https://example.com",
            "mailto:",
            "steam://run",
            "ms-settings:"
        ]
    );
    assert!(names[4].ends_with("/读书笔记.pdf") && names.len() == 6);
}

#[test]
fn reveal_groups_by_folder_and_shows_nothing_when_one_is_missing() {
    let dir = TestDir::new("shell-reveal");
    let one = dir.path().join("a b, 甲");
    let two = dir.path().join("乙");
    for folder in [&one, &two] {
        fs::create_dir_all(folder).unwrap();
    }
    let file = |folder: &std::path::Path, name: &str| {
        let path = folder.join(name);
        fs::write(&path, "x").unwrap();
        to_slash(&path)
    };
    let first = file(&one, "读书, 笔记 (1).txt");
    let second = file(&two, "b.exe");
    let third = file(&one, "c.txt");
    let opened = Arc::new(Opened::default());
    let noted = Arc::new(Mutex::new(Vec::new()));
    let notes = Arc::clone(&noted);
    let shell = Shell::new(Setup {
        data_dir: dir.path().into(),
        launcher: opened.clone(),
        trace: Arc::new(move |trace| notes.lock().unwrap().push(trace)),
        osd: None,
    });
    let shown = |paths: &[&str]| {
        let paths: Vec<String> = paths.iter().map(|path| (*path).to_owned()).collect();
        shell.reveal("a", &paths)
    };
    let folders = || -> Vec<(String, Vec<String>)> {
        let last = opened.1.lock().unwrap().last().cloned().unwrap();
        last.iter()
            .map(|folder| {
                let items = folder.items.iter().map(|item| to_slash(item)).collect();
                (to_slash(&folder.path), items)
            })
            .collect()
    };

    shown(&[&first, &second, &third, &first]).unwrap();
    assert_eq!(
        folders(),
        [
            (to_slash(&one), vec![first.clone(), third.clone()]),
            (to_slash(&two), vec![second.clone()]),
        ]
    );
    let noted_paths: Vec<String> = noted
        .lock()
        .unwrap()
        .iter()
        .map(|trace| {
            assert!(trace.plugin == "a" && trace.what == What::Program);
            trace.detail.clone()
        })
        .collect();
    assert_eq!(noted_paths, [first.as_str(), &third, &second]);

    shown(&[&format!("{}/", to_slash(&two))]).unwrap();
    assert_eq!(folders(), [(to_slash(dir.path()), vec![to_slash(&two)])]);

    #[cfg(windows)]
    {
        let shouted = third.replace("a b", "A B");
        shown(&[&first, &shouted]).unwrap();
        assert_eq!(folders().len(), 1);
        assert_eq!(folders()[0].1.len(), 2);
        let root = first[..3].to_owned();
        shown(&[&root]).unwrap();
        assert_eq!(folders(), [(root, Vec::new())]);
    }

    let calls = opened.1.lock().unwrap().len();
    let missing = to_slash(&one.join("missing.txt"));
    assert_eq!(shown(&[&first, &missing]).unwrap_err().code, Code::NotFound);
    for paths in [
        &[] as &[&str],
        &["relative/a.txt"],
        &[""],
        &[&first, "a.txt"],
    ] {
        assert_eq!(shown(paths).unwrap_err().code, Code::Invalid, "{paths:?}");
    }
    assert_eq!(opened.1.lock().unwrap().len(), calls);
}

#[test]
fn the_contract_reaches_the_shell() {
    use fuyu_system_base::{Caller, Contract, Parts};
    use fuyu_system_integration::shell::ShellIntegrationV1;

    let dir = TestDir::new("shell-wire");
    let osd = Arc::new(FakeOsd::default());
    let shell = shell(&dir, osd);
    fs::create_dir_all(dir.path()).unwrap();
    let wire = ShellIntegrationV1::serve(Arc::new(ShellService(shell.clone())));
    let call = |method: &str, body: &str| {
        wait(wire.call(
            Caller::of(&Arc::from("a")),
            method,
            body.as_bytes().to_vec(),
            Parts::default(),
        ))
    };
    call("open", r#"{"target":"https://example.com"}"#).unwrap();
    let here = format!(r#"{{"paths":["{}"]}}"#, to_slash(dir.path()));
    call("reveal", &here).unwrap();
    assert!(
        call("reveal", r#"{"paths":[]}"#)
            .unwrap_err()
            .is("bad-params")
    );
    call("hide_system_osd", r#"{"hidden":true}"#).unwrap();
    assert!(shell.is_hiding());
    assert!(
        call("open", r#"{"target":"data:text/html,x"}"#)
            .unwrap_err()
            .is("bad-params")
    );
}

struct Slow(Arc<Mutex<Vec<std::thread::ThreadId>>>);

impl Slow {
    fn note(&self) -> Result<()> {
        self.0.lock().unwrap().push(std::thread::current().id());
        Ok(())
    }
}

impl Launcher for Slow {
    fn launch(&self, _: &Target) -> Result<()> {
        self.note()
    }

    fn reveal(&self, _: &[Folder]) -> Result<()> {
        self.note()
    }
}

#[test]
fn a_slow_system_does_not_hold_the_thread_that_asks() {
    use fuyu_system_base::Caller;
    use fuyu_system_integration::shell::{Open, Reveal, ShellIntegration};

    let dir = TestDir::new("shell-slow");
    fs::create_dir_all(dir.path()).unwrap();
    let worked = Arc::new(Mutex::default());
    let service = ShellService(Shell::new(Setup {
        data_dir: dir.path().to_owned(),
        launcher: Arc::new(Slow(Arc::clone(&worked))),
        trace: silent(),
        osd: None,
    }));
    let target = "https://example.com".into();
    wait(service.open(Caller::default(), Open::new(target))).unwrap();
    let paths = vec![to_slash(dir.path())];
    wait(service.reveal(Caller::default(), Reveal::new(paths))).unwrap();
    let worked = worked.lock().unwrap();
    assert_eq!(worked.len(), 2);
    assert!(!worked.contains(&std::thread::current().id()));
}
