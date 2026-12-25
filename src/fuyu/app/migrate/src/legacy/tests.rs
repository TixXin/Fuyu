use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use app_kernel::{Hears, Kernel, Launch, Launching, Limits, Options, Runner};
use app_system_base::{Error, Result};
use app_system_machine::secrets::{MemoryVault, Secrets, Vault};
use fuyu_system_base::Caller;
use fuyu_system_legacy::{LegacyV1, Wanted};
use tempfile::TempDir;

use super::{Keys, provide};
use crate::old::Install;
use crate::tests::sqlite_store;
use crate::weblocal::storage::OLD_ORIGIN;

const SPACE: &str = "test.old.";
const CALENDAR: &str = "@fuyu/calendar";

struct NeverUp;

impl Runner for NeverUp {
    fn launch(&self, _: Launch, _: Arc<dyn Hears>) -> Launching<'_> {
        Box::pin(std::future::pending())
    }
}

struct Computer {
    root: TempDir,
}

impl Computer {
    fn new() -> Self {
        Self { root: tempfile::tempdir().unwrap() }
    }

    fn at(&self, relative: &str) -> PathBuf {
        relative.split('/').fold(self.root.path().to_path_buf(), |path, part| path.join(part))
    }

    fn write(&self, relative: &str, text: &str) {
        let path = self.at(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn install(&self) -> Install {
        Install {
            asked: None,
            profile: Some(self.at("me")),
            app_data: Some(self.at("roaming")),
            web_data: Some(self.at("webview")),
            program: Some(self.at("program")),
            version: "0.5.0".into(),
        }
    }

    fn web(&self, pairs: &[(&str, &str)]) {
        fs::create_dir_all(self.at("webview/Default")).unwrap();
        sqlite_store(&self.at("webview/Default/LocalStorage"), OLD_ORIGIN, pairs);
    }

    fn settings(&self, folder: &str, pairs: &[(&str, &str)]) {
        let keys: BTreeMap<_, _> = pairs.iter().copied().collect();
        let document = serde_json::json!({ "app": "fuyu", "version": 1, "keys": keys });
        self.write(&format!("{folder}/settings.json"), &document.to_string());
    }

    fn everything(&self) -> BTreeMap<PathBuf, (Vec<u8>, SystemTime)> {
        let mut found = BTreeMap::new();
        let mut folders = vec![self.root.path().to_path_buf()];
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(folder).unwrap().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    folders.push(path);
                } else if !path.starts_with(self.at("new")) {
                    let changed = entry.metadata().unwrap().modified().unwrap();
                    found.insert(path.clone(), (fs::read(path).unwrap(), changed));
                }
            }
        }
        found
    }

    fn kernel(&self) -> Kernel {
        Kernel::new(Options {
            home: self.at("new/kernel"),
            runner: Arc::new(NeverUp),
            tells: Arc::new(|_| {}),
            locale: "en".into(),
            utc_offset_min: Box::new(|| 0),
            fallback: BTreeSet::new(),
            limits: Limits::default(),
            runtime: tokio::runtime::Handle::current(),
        })
    }
}

fn caller(plugin: &str) -> Caller {
    Caller::of(&Arc::from(plugin))
}

fn wanted(keys: &[&str]) -> Wanted {
    Wanted { keys: keys.iter().map(|key| (*key).to_owned()).collect() }
}

#[test]
fn a_clean_computer_has_no_old_folder() {
    let computer = Computer::new();
    assert_eq!(computer.install().home(), None);
    fs::create_dir_all(computer.at("roaming/plugins")).unwrap();
    fs::create_dir_all(computer.at("me/.fuyu")).unwrap();
    assert_eq!(computer.install().home(), None);
}

#[test]
fn the_folder_is_found_the_way_the_old_app_chose_it() {
    let computer = Computer::new();
    let mut install = computer.install();
    computer.write("roaming/todos.json", "{}");
    assert_eq!(install.home(), Some(computer.at("roaming")));
    computer.write("me/.fuyu/todos.json", "{}");
    assert_eq!(install.home(), Some(computer.at("me/.fuyu")));
    computer.write("pointed/home-migration.json", "{}");
    let pointer = serde_json::json!({ "home": computer.at("pointed") });
    computer.write("roaming/home.json", &format!("\u{feff}{pointer}"));
    assert_eq!(install.home(), Some(computer.at("pointed")));
    computer.write("asked/plugins/a/x", "");
    install.asked = computer.at("asked").to_str().map(str::to_owned);
    assert_eq!(install.home(), Some(computer.at("asked")));
    install.asked = Some("relative".into());
    assert_eq!(install.home(), Some(computer.at("pointed")));
}

#[test]
fn a_half_moved_folder_leaves_the_data_where_it_was() {
    let computer = Computer::new();
    computer.write("roaming/todos.json", "{}");
    computer.write("me/.fuyu/todos.json", "{}");
    computer.write("me/.fuyu/home-copying", "");
    assert_eq!(computer.install().home(), Some(computer.at("roaming")));
    computer.write("me/.fuyu/home-migration.json", "{}");
    assert_eq!(computer.install().home(), Some(computer.at("me/.fuyu")));
}

#[test]
fn a_portable_copy_never_takes_what_the_computer_has() {
    let computer = Computer::new();
    computer.write("me/.fuyu/todos.json", "{}");
    computer.write("program/fuyu-portable.txt", "");
    computer.web(&[("fuyu-locale", "en")]);
    assert_eq!(computer.install().home(), None);
    assert!(computer.install().self_contained());
    computer.write("program/data/todos.json", "{}");
    assert_eq!(computer.install().home(), Some(computer.at("program/data")));
    fs::remove_dir_all(computer.at("program/data")).unwrap();
    computer.write("program/data", "a file where the folder should be");
    assert_eq!(computer.install().home(), Some(computer.at("me/.fuyu")));
}

#[test]
fn the_places_come_from_the_environment() {
    let root = tempfile::tempdir().unwrap();
    let here = root.path().as_os_str().to_owned();
    let install = Install::here(|name| (name != "FUYU_HOME").then(|| here.clone()), Some(Path::new("p")), "1.2.3");
    assert!(install.asked.is_none() && install.version == "1.2.3");
    assert!(install.app_data.unwrap().ends_with("com.tixxin.fuyu"));
    let web = install.web_data.unwrap();
    assert!(web.starts_with(root.path()) && web.to_string_lossy().contains("com.tixxin.fuyu"));
}

#[tokio::test(flavor = "multi_thread")]
async fn settings_come_from_the_file_first_without_secrets_and_nothing_is_touched() {
    let computer = Computer::new();
    computer.web(&[
        ("fuyu-locale", "zh-CN"),
        ("fuyu-daily-widgets", "[1]"),
        ("fuyu-position-reset", "1"),
        ("fuyu-actions", r#"[{"id":"a","doc":{"apiKey":"k","name":"n"}}]"#),
    ]);
    computer.settings("me/.fuyu", &[("fuyu-locale", "en"), ("fuyu-save-directory", "D:/notes")]);
    let before = computer.everything();
    let kernel = computer.kernel();
    provide(&kernel, computer.install(), None).unwrap();
    let legacy = kernel.service::<LegacyV1>();

    let home = legacy.home(caller("@a/one"), ()).await.unwrap().path.unwrap();
    assert!(home.ends_with("me/.fuyu") && !home.contains('\\'), "{home}");
    let all = legacy.settings(caller("@a/one"), Wanted::default()).await.unwrap();
    assert!(all.complete);
    let actions: serde_json::Value = serde_json::from_str(&all.values["fuyu-actions"]).unwrap();
    assert_eq!(actions, serde_json::json!([{ "id": "a", "doc": { "name": "n" } }]));
    let others: Vec<(&str, &str)> =
        all.values.iter().filter(|(key, _)| *key != "fuyu-actions").map(|(key, value)| (key.as_str(), value.as_str())).collect();
    assert_eq!(others, [("fuyu-daily-widgets", "[1]"), ("fuyu-locale", "en"), ("fuyu-save-directory", "D:/notes")]);
    let some = legacy.settings(caller("@a/one"), wanted(&["fuyu-locale", "fuyu-no"])).await.unwrap();
    assert_eq!(some.values.into_keys().collect::<Vec<_>>(), ["fuyu-locale"]);
    assert_eq!(computer.everything(), before);
}

#[tokio::test(flavor = "multi_thread")]
async fn unreadable_web_storage_is_said_and_a_missing_one_is_not() {
    let computer = Computer::new();
    computer.settings("me/.fuyu", &[("fuyu-locale", "en")]);
    let kernel = computer.kernel();
    provide(&kernel, computer.install(), None).unwrap();
    let legacy = kernel.service::<LegacyV1>();
    let ask = || legacy.settings(caller("@a/one"), Wanted::default());
    let without = ask().await.unwrap();
    assert!(without.complete && without.values.len() == 1);
    computer.write("webview/Default/LocalStorage", "not a database");
    let broken = ask().await.unwrap();
    assert!(!broken.complete && broken.values.len() == 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_clean_computer_answers_with_nothing() {
    let computer = Computer::new();
    let kernel = computer.kernel();
    provide(&kernel, computer.install(), None).unwrap();
    let legacy = kernel.service::<LegacyV1>();
    assert_eq!(legacy.home(caller(CALENDAR), ()).await.unwrap().path, None);
    let settings = legacy.settings(caller(CALENDAR), Wanted::default()).await.unwrap();
    assert!(settings.complete && settings.values.is_empty());
    assert!(legacy.adopt_secrets(caller(CALENDAR), ()).await.unwrap().is_empty());
}

struct Locked(Arc<MemoryVault>);

impl Vault for Locked {
    fn room(&self) -> usize {
        self.0.room()
    }

    fn read(&self, service: &str, account: &str) -> Result<Option<String>> {
        if account == "cal-locked" {
            return Err(Error::os_permission("keychain", "refused"));
        }
        self.0.read(service, account)
    }

    fn write(&self, _: &str, _: &str, _: &str) -> Result<()> {
        panic!("the old store is only read")
    }

    fn delete(&self, _: &str, _: &str) -> Result<()> {
        panic!("the old store is only read")
    }

    fn accounts(&self, service: &str) -> Result<Option<Vec<String>>> {
        self.0.accounts(service)
    }
}

fn keys(computer: &Computer, old: Arc<MemoryVault>) -> (Keys, Secrets) {
    let new = Secrets::new(Arc::new(MemoryVault::default()), &computer.at("new/secrets"), "test.new.", Arc::new(|_| {}));
    (Keys { old: Arc::new(Locked(old)), new: new.clone(), space: SPACE.into() }, new)
}

fn sources(ids: &[&str]) -> String {
    serde_json::Value::from(ids.iter().map(|id| serde_json::json!({ "id": id, "kind": "ics" })).collect::<Vec<_>>())
        .to_string()
}

#[tokio::test(flavor = "multi_thread")]
async fn the_calendar_takes_over_its_old_secrets_once_and_only_it() {
    let computer = Computer::new();
    let old = Arc::new(MemoryVault::default());
    let service = format!("{SPACE}calendar");
    let graph = r#"{"refreshToken":"r","tenantId":"t"}"#;
    for (name, value) in [("cal-1", "https://example.invalid/a.ics"), ("cal-2", graph), ("cal-3", "old"), ("cal-unlisted", "x")] {
        old.write(&service, name, value).unwrap();
    }
    computer.write("me/.fuyu/home-migration.json", "{}");
    computer.write("me/.fuyu/calendar-sources.json", &sources(&["cal-1", "cal-2", "cal-3", "cal-gone", "bad name"]));
    let before = computer.everything();
    let (keys, new) = keys(&computer, Arc::clone(&old));
    new.set(CALENDAR, "cal-3", "newer").unwrap();
    let kernel = computer.kernel();
    provide(&kernel, computer.install(), Some(keys)).unwrap();
    let legacy = kernel.service::<LegacyV1>();

    assert!(legacy.adopt_secrets(caller("@fuyu/mail"), ()).await.unwrap().is_empty());
    assert!(legacy.adopt_secrets(Caller::default(), ()).await.unwrap().is_empty());
    assert_eq!(legacy.adopt_secrets(caller(CALENDAR), ()).await.unwrap(), ["cal-1", "cal-2"]);
    assert_eq!(new.get(CALENDAR, None, "cal-1").unwrap(), "https://example.invalid/a.ics");
    assert_eq!(new.get(CALENDAR, None, "cal-2").unwrap(), graph);
    assert_eq!(new.get(CALENDAR, None, "cal-3").unwrap(), "newer");
    assert_eq!(new.list(CALENDAR, None).unwrap(), ["cal-1", "cal-2", "cal-3"]);
    assert!(new.list("@fuyu/mail", None).unwrap().is_empty());
    assert!(legacy.adopt_secrets(caller(CALENDAR), ()).await.unwrap().is_empty());
    assert_eq!(old.entries().len(), 4);
    assert_eq!(computer.everything(), before);
    let noted: Vec<String> = kernel.trail().of(CALENDAR).into_iter().map(|trace| trace.what).collect();
    assert_eq!(noted.len(), 2);
    assert!(noted.iter().all(|what| what.starts_with(&service) && !what.contains("example")), "{noted:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_secret_that_cannot_be_read_fails_the_call_but_keeps_the_rest() {
    let computer = Computer::new();
    let old = Arc::new(MemoryVault::default());
    old.write(&format!("{SPACE}calendar"), "cal-1", "a").unwrap();
    computer.write("me/.fuyu/home-migration.json", "{}");
    computer.write("me/.fuyu/calendar-sources.json", &sources(&["cal-locked", "cal-1"]));
    let (keys, new) = keys(&computer, old);
    let kernel = computer.kernel();
    provide(&kernel, computer.install(), Some(keys)).unwrap();
    let legacy = kernel.service::<LegacyV1>();
    let failed = legacy.adopt_secrets(caller(CALENDAR), ()).await.unwrap_err();
    assert_eq!(failed.code, "os-permission");
    assert_eq!(new.get(CALENDAR, None, "cal-1").unwrap(), "a");
    computer.write("me/.fuyu/calendar-sources.json", "{");
    assert_eq!(legacy.adopt_secrets(caller(CALENDAR), ()).await.unwrap_err().code, "damaged");
}
