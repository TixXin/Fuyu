use std::{
    collections::BTreeSet,
    fs,
    sync::{Arc, Mutex},
};

use app_system_base::{
    Code, Error, Result, oneshot::wait, path::to_slash, subscription::Subscription,
    test_dir::TestDir, trace::silent,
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
struct Opened(Mutex<Vec<Target>>);

impl Launcher for Opened {
    fn launch(&self, target: &Target) -> Result<()> {
        self.0.lock().unwrap().push(target.clone());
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

fn nothing_declared() -> Schemes {
    Arc::new(|_| Vec::new())
}

fn shell(dir: &TestDir, osd: Arc<FakeOsd>) -> Shell {
    let data_dir = dir.path().to_owned();
    Shell::new(Setup {
        data_dir,
        launcher: Arc::new(Opened::default()),
        schemes: nothing_declared(),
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
        schemes: nothing_declared(),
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
    let shell = Shell::new(Setup {
        data_dir: dir.path().into(),
        launcher: opened.clone(),
        schemes: Arc::new(|owner: &str| match owner {
            "a" => vec!["MS-Settings".to_owned(), "javascript".to_owned()],
            _ => Vec::new(),
        }),
        trace: silent(),
        osd: None,
    });
    let good = [
        "https://example.com/a?b=1",
        "mailto:a@example.com",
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
    assert_eq!(opened.0.lock().unwrap().len(), 5);
    let refused = |target: &str| shell.open("a", target).unwrap_err().code;
    for target in ["ms-settings:sound", "ftp://example.com"] {
        let code = shell.open("b", target).unwrap_err().code;
        assert_eq!(code, Code::Invalid, "{target}");
    }
    #[cfg(windows)]
    for target in [
        r"\\server\share\a.txt",
        "//server/share/a.txt",
        r"\\?\UNC\server\share\a.txt",
        r"\\.\pipe\x",
    ] {
        assert_eq!(refused(target), Code::Invalid, "{target}");
    }
    for target in [
        "",
        "relative/a.txt",
        "javascript:alert(1)",
        "ftp://example.com",
        "steam://run/1",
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
    assert_eq!(opened.0.lock().unwrap().len(), 5);
}

#[test]
fn the_contract_reaches_the_shell() {
    use fuyu_system_base::{Caller, Contract, Parts};
    use fuyu_system_integration::shell::ShellIntegrationV1;

    let dir = TestDir::new("shell-wire");
    let osd = Arc::new(FakeOsd::default());
    let shell = shell(&dir, osd);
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
    call("hide_system_osd", r#"{"hidden":true}"#).unwrap();
    assert!(shell.is_hiding());
    assert!(
        call("open", r#"{"target":"data:text/html,x"}"#)
            .unwrap_err()
            .is("bad-params")
    );
}
