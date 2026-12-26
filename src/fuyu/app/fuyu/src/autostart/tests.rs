use std::{
    collections::{HashMap, HashSet},
    io,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

use super::{
    service::Status,
    *,
};
use crate::places;

#[derive(Default)]
struct FakeData {
    run: HashMap<String, String>,
    approved: HashMap<String, Vec<u8>>,
    drop_writes: bool,
    drop_deletes: bool,
    keep_approved: bool,
    strip_autostart_on_write: bool,
}

#[derive(Clone, Default)]
struct FakeRegistry {
    data: Arc<Mutex<FakeData>>,
}

impl FakeRegistry {
    fn set_run(&self, name: &str, value: &str) {
        self.data
            .lock()
            .unwrap()
            .run
            .insert(name.to_owned(), value.to_owned());
    }

    fn run_value(&self, name: &str) -> Option<String> {
        self.data.lock().unwrap().run.get(name).cloned()
    }

    fn set_approved(&self, name: &str, bytes: &[u8]) {
        self.data
            .lock()
            .unwrap()
            .approved
            .insert(name.to_owned(), bytes.to_vec());
    }

    fn approved_value(&self, name: &str) -> Option<Vec<u8>> {
        self.data.lock().unwrap().approved.get(name).cloned()
    }

    fn run_keys(&self) -> Vec<String> {
        self.data.lock().unwrap().run.keys().cloned().collect()
    }
}

impl Registry for FakeRegistry {
    fn read_string(&self, key: Key, name: &str) -> io::Result<Option<String>> {
        assert_eq!(key, Key::Run);
        Ok(self.data.lock().unwrap().run.get(name).cloned())
    }

    fn read_bytes(&self, key: Key, name: &str) -> io::Result<Option<Vec<u8>>> {
        assert_eq!(key, Key::Approved);
        Ok(self.data.lock().unwrap().approved.get(name).cloned())
    }

    fn write_string(&self, key: Key, name: &str, value: &str) -> io::Result<()> {
        assert_eq!(key, Key::Run);
        let mut data = self.data.lock().unwrap();
        if data.drop_writes {
            return Ok(());
        }
        let stored = if data.strip_autostart_on_write {
            value.replace(" --autostart", "")
        } else {
            value.to_owned()
        };
        data.run.insert(name.to_owned(), stored);
        Ok(())
    }

    fn delete(&self, key: Key, name: &str) -> io::Result<()> {
        let mut data = self.data.lock().unwrap();
        match key {
            Key::Run => {
                if !data.drop_deletes {
                    data.run.remove(name);
                }
            }
            Key::Approved => {
                if !data.keep_approved {
                    data.approved.remove(name);
                }
            }
        }
        Ok(())
    }
}

fn win_autostart(
    exe: &str,
    identity: &str,
    store: FakeRegistry,
    existing: &[&str],
    vars: &[(&str, &str)],
) -> Autostart {
    let present: HashSet<String> = existing
        .iter()
        .map(|path| normalize_windows_path(Path::new(path)))
        .collect();
    let table: HashMap<String, String> = vars
        .iter()
        .map(|(k, v)| (k.to_ascii_lowercase(), (*v).to_owned()))
        .collect();
    Autostart::windows_with(
        PathBuf::from(exe),
        identity,
        Box::new(store),
        Box::new(move |path| present.contains(&normalize_windows_path(path))),
        Box::new(move |name| table.get(&name.to_ascii_lowercase()).cloned()),
    )
}

#[test]
fn public_interface_signature_and_constructors_are_wired() {
    let _: fn() -> io::Result<Autostart> = Autostart::system;
    let store = FakeRegistry::default();
    let win = Autostart::windows(PathBuf::from(r"C:\Fuyu\fuyu.exe"), places::NAME, Box::new(store));
    assert_eq!(win.standing().unwrap(), Standing::Off);

    let (mac, _) = mac_autostart(FakeService::default());
    assert_eq!(mac.standing().unwrap(), Standing::Off);
}

#[test]
fn a_development_build_never_touches_the_release_value_name() {
    assert_eq!(value_name("com.tixxin.fuyu"), "Fuyu");
    assert_ne!(places::NAME, "com.tixxin.fuyu");
    let dev_value = value_name(places::NAME);
    assert_ne!(dev_value, "Fuyu");
    assert!(!dev_value.eq_ignore_ascii_case("fuyu"));
    assert_eq!(dev_value, format!("Fuyu Next ({})", places::NAME));
    for tricky in ["Fuyu", "fuyu", "com.tixxin.fuyu-next.dev", ""] {
        assert!(!value_name(tricky).eq_ignore_ascii_case("fuyu"), "{tricky}");
    }

    let store = FakeRegistry::default();
    store.set_run("Fuyu", r#""C:\Program Files\Fuyu\fuyu.exe" --autostart"#);
    let dev = win_autostart(
        r"E:\dev\fuyu.exe",
        places::NAME,
        store.clone(),
        &[r"C:\Program Files\Fuyu\fuyu.exe"],
        &[],
    );
    assert_eq!(dev.standing().unwrap(), Standing::Off);
    assert_eq!(dev.set(true).unwrap(), Standing::On);
    assert_eq!(
        store.run_value("Fuyu").as_deref(),
        Some(r#""C:\Program Files\Fuyu\fuyu.exe" --autostart"#)
    );
    assert_eq!(
        store.run_value(&dev_value).as_deref(),
        Some(r#""E:\dev\fuyu.exe" --autostart"#)
    );
    assert_eq!(dev.set(false).unwrap(), Standing::Off);
    assert_eq!(
        store.run_value("Fuyu").as_deref(),
        Some(r#""C:\Program Files\Fuyu\fuyu.exe" --autostart"#)
    );
    assert_eq!(store.run_keys(), vec!["Fuyu".to_owned()]);
}

#[test]
fn windows_commands_parse_quotes_spaces_case_whitespace_and_env_vars() {
    let vars = |name: &str| match name.to_ascii_lowercase().as_str() {
        "localappdata" => Some(r"C:\Users\Alice Smith\AppData\Local".to_owned()),
        "programfiles" => Some(r"C:\Program Files".to_owned()),
        _ => None,
    };
    let quoted =
        parse_windows_command(r#"  "C:\Program Files\Fuyu\fuyu.exe"   --autostart  "#, &vars)
            .unwrap();
    assert_eq!(
        quoted,
        RunCommand {
            exe: PathBuf::from(r"C:\Program Files\Fuyu\fuyu.exe"),
            autostart: true,
        }
    );

    let unquoted =
        parse_windows_command(r"  C:\Program Files\Fuyu\FUYU.EXE   --autostart ", &vars).unwrap();
    assert_eq!(
        unquoted,
        RunCommand {
            exe: PathBuf::from(r"C:\Program Files\Fuyu\FUYU.EXE"),
            autostart: true,
        }
    );

    let nested_exe =
        parse_windows_command(r"C:\dir.exe\Fuyu App\fuyu.exe --other --autostart", &vars).unwrap();
    assert_eq!(
        nested_exe,
        RunCommand {
            exe: PathBuf::from(r"C:\dir.exe\Fuyu App\fuyu.exe"),
            autostart: true,
        }
    );

    let no_ext =
        parse_windows_command(r"C:\Program Files\my-app\fuyu --autostart", &vars).unwrap();
    assert_eq!(
        no_ext,
        RunCommand {
            exe: PathBuf::from(r"C:\Program Files\my-app\fuyu"),
            autostart: true,
        }
    );

    let env_quoted =
        parse_windows_command(r#""%LocalAppData%\Fuyu\fuyu.exe" --autostart"#, &vars).unwrap();
    assert_eq!(
        env_quoted,
        RunCommand {
            exe: PathBuf::from(r"C:\Users\Alice Smith\AppData\Local\Fuyu\fuyu.exe"),
            autostart: true,
        }
    );

    let env_unquoted =
        parse_windows_command(r"%PROGRAMFILES%\Fuyu\fuyu.exe --autostart", &vars).unwrap();
    assert_eq!(
        env_unquoted,
        RunCommand {
            exe: PathBuf::from(r"C:\Program Files\Fuyu\fuyu.exe"),
            autostart: true,
        }
    );

    let literal_percent = expand_win_env(r"100% %LOCALAPPDATA%\fuyu.exe", &vars);
    assert_eq!(
        literal_percent,
        r"100% C:\Users\Alice Smith\AppData\Local\fuyu.exe"
    );

    let unknown_env = expand_win_env(r"%NO_SUCH%%PROGRAMFILES%\Fuyu\fuyu.exe", &vars);
    assert_eq!(unknown_env, r"%NO_SUCH%C:\Program Files\Fuyu\fuyu.exe");

    assert_eq!(parse_windows_command("   ", &vars), None);
    assert_eq!(parse_windows_command("\"unterminated", &vars), None);
    assert_eq!(parse_windows_command("\"\" --autostart", &vars), None);
}

#[test]
fn windows_standing_recognizes_case_env_blocked_and_elsewhere() {
    let exe = r"C:\Users\Alice Smith\AppData\Local\Fuyu\fuyu.exe";
    let store = FakeRegistry::default();
    let auto = win_autostart(
        exe,
        RELEASE_NAME,
        store.clone(),
        &[exe],
        &[("LOCALAPPDATA", r"C:\Users\Alice Smith\AppData\Local")],
    );

    assert_eq!(auto.standing().unwrap(), Standing::Off);
    store.set_approved("Fuyu", &[3, 0, 0, 0]);
    assert_eq!(auto.standing().unwrap(), Standing::Off);

    store.set_run("Fuyu", r"%localappdata%\Fuyu\FUYU.EXE --autostart");
    assert_eq!(auto.standing().unwrap(), Standing::Blocked);

    store.set_approved("Fuyu", &[2, 0, 0, 0]);
    assert_eq!(auto.standing().unwrap(), Standing::On);

    store.set_run(
        "Fuyu",
        r#"  "\\?\c:/Users/Alice Smith/AppData/Local/Fuyu/./fuyu.exe"  "#,
    );
    assert_eq!(auto.standing().unwrap(), Standing::On);

    store.set_run("Fuyu", r#""D:\Installed\Fuyu\fuyu.exe" --autostart"#);
    assert_eq!(
        auto.standing().unwrap(),
        Standing::Elsewhere(PathBuf::from(r"D:\Installed\Fuyu\fuyu.exe"))
    );
}

#[test]
fn windows_set_true_clears_block_and_reads_back() {
    let exe = r"D:\Apps\Fuyu\fuyu.exe";
    let store = FakeRegistry::default();
    store.set_run("Fuyu", r#""D:\Apps\Fuyu\fuyu.exe" --autostart"#);
    store.set_approved("Fuyu", &[3, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8]);
    let auto = win_autostart(exe, RELEASE_NAME, store.clone(), &[exe], &[]);

    assert_eq!(auto.standing().unwrap(), Standing::Blocked);
    assert_eq!(auto.set(true).unwrap(), Standing::On);
    assert_eq!(
        store.run_value("Fuyu").as_deref(),
        Some(r#""D:\Apps\Fuyu\fuyu.exe" --autostart"#)
    );
    assert_eq!(store.approved_value("Fuyu"), None);

    store.data.lock().unwrap().drop_writes = true;
    store.data.lock().unwrap().run.clear();
    assert_eq!(auto.set(true).unwrap(), Standing::Off);

    store.data.lock().unwrap().drop_writes = false;
    store.set_approved("Fuyu", &[7, 0, 0, 0]);
    store.data.lock().unwrap().keep_approved = true;
    assert_eq!(auto.set(true).unwrap(), Standing::Blocked);

    store.data.lock().unwrap().keep_approved = false;
    store.data.lock().unwrap().strip_autostart_on_write = true;
    assert!(auto.set(true).is_err());
}

#[test]
fn windows_set_false_protects_existing_other_copy_and_removes_stale_or_self() {
    let exe = r"D:\Portable\fuyu.exe";
    let installed = r"C:\Program Files\Fuyu\fuyu.exe";
    let store = FakeRegistry::default();
    let auto = win_autostart(exe, RELEASE_NAME, store.clone(), &[exe, installed], &[]);

    store.set_run("Fuyu", r#""C:\Program Files\Fuyu\fuyu.exe" --autostart"#);
    assert_eq!(
        auto.set(false).unwrap(),
        Standing::Elsewhere(PathBuf::from(installed))
    );
    assert_eq!(
        store.run_value("Fuyu").as_deref(),
        Some(r#""C:\Program Files\Fuyu\fuyu.exe" --autostart"#)
    );

    store.set_run("Fuyu", r#""C:\Old\Fuyu\fuyu.exe" --autostart"#);
    assert_eq!(auto.set(false).unwrap(), Standing::Off);
    assert_eq!(store.run_value("Fuyu"), None);

    store.set_run("Fuyu", r#""D:\Portable\fuyu.exe" --autostart"#);
    assert_eq!(auto.set(false).unwrap(), Standing::Off);
    assert_eq!(store.run_value("Fuyu"), None);

    store.set_run("Fuyu", r#""D:\Portable\fuyu.exe" --autostart"#);
    store.data.lock().unwrap().drop_deletes = true;
    assert_eq!(auto.set(false).unwrap(), Standing::On);
}

#[test]
fn windows_repair_rewrites_only_stale_or_legacy_and_never_clears_block() {
    let exe = r"D:\Apps\Fuyu\fuyu.exe";
    let installed = r"C:\Program Files\Fuyu\fuyu.exe";
    let store = FakeRegistry::default();
    let auto = win_autostart(exe, RELEASE_NAME, store.clone(), &[exe, installed], &[]);

    assert!(!auto.repair().unwrap());

    store.set_run("Fuyu", r#""C:\Program Files\Fuyu\fuyu.exe" --autostart"#);
    assert!(!auto.repair().unwrap());
    assert_eq!(
        store.run_value("Fuyu").as_deref(),
        Some(r#""C:\Program Files\Fuyu\fuyu.exe" --autostart"#)
    );

    store.set_run("Fuyu", r#""C:\Old\Fuyu\fuyu.exe" --autostart"#);
    store.set_approved("Fuyu", &[3, 0, 0, 0]);
    assert!(auto.repair().unwrap());
    assert_eq!(
        store.run_value("Fuyu").as_deref(),
        Some(r#""D:\Apps\Fuyu\fuyu.exe" --autostart"#)
    );
    assert_eq!(store.approved_value("Fuyu").as_deref(), Some(&[3, 0, 0, 0][..]));
    assert_eq!(auto.standing().unwrap(), Standing::Blocked);

    assert!(!auto.repair().unwrap());

    store.set_run("Fuyu", r#""d:\apps\fuyu\FUYU.EXE""#);
    assert!(auto.repair().unwrap());
    assert_eq!(
        store.run_value("Fuyu").as_deref(),
        Some(r#""D:\Apps\Fuyu\fuyu.exe" --autostart"#)
    );
    assert_eq!(store.approved_value("Fuyu").as_deref(), Some(&[3, 0, 0, 0][..]));
}

#[test]
fn windows_rejects_commands_over_260_utf16_units() {
    let fixed = r#""C:\\fuyu.exe" --autostart"#.encode_utf16().count();
    let make = |units: usize, ch: char| {
        let count = (units - fixed) / ch.len_utf16();
        format!(r"C:\{}\fuyu.exe", ch.to_string().repeat(count))
    };

    let exact_ascii = make(260, 'a');
    assert!(format_windows_command(Path::new(&exact_ascii)).is_ok());

    let exact_cjk = make(260, '浮');
    assert!(format_windows_command(Path::new(&exact_cjk)).is_ok());

    let too_long = make(261, 'a');
    let store = FakeRegistry::default();
    let auto = win_autostart(&too_long, RELEASE_NAME, store.clone(), &[], &[]);
    assert_eq!(auto.set(true).unwrap_err().kind(), io::ErrorKind::InvalidInput);
    assert_eq!(store.run_value("Fuyu"), None);

    store.set_run("Fuyu", r#""C:\Old\fuyu.exe" --autostart"#);
    assert!(!auto.repair().unwrap());
    assert_eq!(
        store.run_value("Fuyu").as_deref(),
        Some(r#""C:\Old\fuyu.exe" --autostart"#)
    );
}

#[derive(Default)]
struct FakeService {
    status: Mutex<Option<Status>>,
    said: Mutex<Vec<&'static str>>,
    is_denied: bool,
    is_broken: bool,
}

const DENIED: &str = "denied";

impl FakeService {
    fn note(&self, said: &'static str, status: Status) -> io::Result<()> {
        self.said.lock().unwrap().push(said);
        if self.is_broken {
            return Err(io::Error::other("no"));
        }
        *self.status.lock().unwrap() = Some(status);
        if status == Status::NeedsApproval { Err(io::Error::other(DENIED)) } else { Ok(()) }
    }
}

struct Shared(Arc<FakeService>);

impl Service for Shared {
    fn status(&self) -> Status {
        self.0.status.lock().unwrap().unwrap_or(Status::Off)
    }

    fn register(&self) -> io::Result<()> {
        let now = if self.0.is_denied { Status::NeedsApproval } else { Status::On };
        self.0.note("register", now)
    }

    fn unregister(&self) -> io::Result<()> {
        self.0.note("unregister", Status::Off)
    }

    fn show_the_switch(&self) {
        self.0.said.lock().unwrap().push("show");
    }
}

fn mac_autostart(service: FakeService) -> (Autostart, Arc<FakeService>) {
    let service = Arc::new(service);
    (Autostart::service(Box::new(Shared(Arc::clone(&service)))), service)
}

#[test]
fn a_mac_registers_once_and_only_takes_back_what_is_there() {
    let (auto, service) = mac_autostart(FakeService::default());
    assert_eq!(auto.set(false).unwrap(), Standing::Off);
    assert_eq!(auto.set(true).unwrap(), Standing::On);
    assert_eq!(auto.set(true).unwrap(), Standing::On);
    assert!(!auto.repair().unwrap());
    assert_eq!(auto.set(false).unwrap(), Standing::Off);
    assert_eq!(*service.said.lock().unwrap(), ["register", "unregister"]);
}

#[test]
fn a_mac_sends_the_user_to_the_switch_only_they_can_turn_on() {
    let (auto, service) = mac_autostart(FakeService { is_denied: true, ..FakeService::default() });
    let item: &dyn LoginItem = &auto;
    item.set(true).unwrap();
    assert_eq!(item.now(), Some(AtLogin::Blocked));
    assert_eq!(*service.said.lock().unwrap(), ["register", "show"]);
    item.set(false).unwrap();
    assert_eq!(item.now(), Some(AtLogin::Off));
}

#[test]
fn a_mac_that_refuses_says_so_and_shows_nothing() {
    let (auto, service) = mac_autostart(FakeService { is_broken: true, ..FakeService::default() });
    let item: &dyn LoginItem = &auto;
    assert_eq!(item.set(true), Err("no".to_owned()));
    assert_eq!(item.now(), Some(AtLogin::Off));
    assert_eq!(*service.said.lock().unwrap(), ["register"]);
}

#[cfg(windows)]
#[test]
#[ignore]
fn windows_real_registry_roundtrip_under_isolated_test_key() {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let root = format!(r"Software\FuyuNextTest\{}-{stamp}", std::process::id());
    let exe = PathBuf::from(r"C:\FuyuNextTest\fuyu.exe");
    let reg = win::WindowsRegistry::under(&root);
    let auto = Autostart::windows_with(
        exe,
        places::NAME,
        Box::new(win::WindowsRegistry::under(&root)),
        Box::new(|_| false),
        Box::new(|name| std::env::var(name).ok()),
    );
    let result = (|| -> io::Result<()> {
        assert_eq!(auto.standing()?, Standing::Off);
        assert_eq!(auto.set(true)?, Standing::On);
        reg.write_bytes(Key::Approved, &value_name(places::NAME), &[3, 0, 0, 0])?;
        assert_eq!(auto.standing()?, Standing::Blocked);
        assert!(!auto.repair()?);
        assert_eq!(auto.standing()?, Standing::Blocked);
        assert_eq!(auto.set(true)?, Standing::On);
        assert_eq!(auto.set(false)?, Standing::Off);
        Ok(())
    })();
    win::WindowsRegistry::delete_tree(&root);
    result.unwrap();
}

#[test]
fn only_a_program_the_user_opened_looks_after_the_login_item_and_never_one_being_developed() {
    assert!(is_looked_after(Why::Asked, false) && is_looked_after(Why::Restarted, false));
    for (why, developing) in [(Why::Autostart, false), (Why::Revived, false), (Why::Asked, true)] {
        assert!(!is_looked_after(why, developing), "{why:?} {developing}");
    }
}

#[test]
fn the_switch_in_the_settings_tells_and_changes_what_the_system_has() {
    let (ours, other) = (r"C:\Fuyu\fuyu.exe", r"D:\Other\fuyu.exe");
    let store = FakeRegistry::default();
    let auto = win_autostart(ours, RELEASE_NAME, store.clone(), &[ours, other], &[]);
    let item: &dyn LoginItem = &auto;
    assert_eq!(item.now(), Some(AtLogin::Off));
    item.set(true).unwrap();
    assert_eq!(item.now(), Some(AtLogin::On));
    store.data.lock().unwrap().approved.insert(RELEASE_VALUE.to_owned(), vec![3]);
    assert_eq!(item.now(), Some(AtLogin::Blocked));
    item.set(true).unwrap();
    assert_eq!(item.now(), Some(AtLogin::On));
    store.set_run(RELEASE_VALUE, r#""D:\Other\fuyu.exe" --autostart"#);
    assert_eq!(item.now(), Some(AtLogin::Elsewhere));
    item.set(true).unwrap();
    assert_eq!(item.now(), Some(AtLogin::On));
    item.set(false).unwrap();
    assert_eq!((item.now(), store.run_value(RELEASE_VALUE)), (Some(AtLogin::Off), None));
    store.data.lock().unwrap().drop_writes = true;
    assert_eq!(item.set(true), Err("the system did not keep it".to_owned()));
    store.data.lock().unwrap().drop_writes = false;
    item.set(true).unwrap();
    store.data.lock().unwrap().drop_deletes = true;
    assert!(item.set(false).is_err());
}

#[test]
fn a_copy_beside_the_installed_one_offers_nothing() {
    assert!(offered(true).is_none());
}
