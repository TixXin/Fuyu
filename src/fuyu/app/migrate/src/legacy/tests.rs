use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use app_kernel::{Hears, Kernel, Launch, Launching, Limits, Options, Runner};
use app_system_base::{Error, Result};
use app_system_machine::secrets::{MemoryVault, Secrets, Vault};
use fuyu_system_base::Caller;
use fuyu_system_legacy::{LegacyV1, Wanted, secret_name};
use tempfile::TempDir;

use super::{Keys, provide};
use crate::old::Install;
use crate::tests::sqlite_store;
use crate::weblocal::storage::OLD_ORIGIN;

mod inventory;
mod recovery;

const SPACE: &str = "test.old.";
const CALENDAR: &str = "@fuyu/calendar";
const AI_SERVICES: &str = "@fuyu/ai-services";
const LYRICS: &str = "@fuyu/lyrics";
const USAGE: &str = "@fuyu/agent-usage";
const PUSH: &str = "@fuyu/push";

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
            knows_portable: true,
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
    Wanted::new(keys.iter().map(|key| (*key).to_owned()).collect())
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
fn custom_home_recognizes_all_legacy_files_and_fuyu_home_never_falls_back_to_app_data() {
    let computer = Computer::new();
    computer.write("roaming/todos.json", "{}");
    for file in ["calendar-sources.json", "sync-config.json", "local-api.json"] {
        let custom = computer.at(&format!("custom-{file}"));
        computer.write(&format!("custom-{file}/{file}"), "{}");
        let install = Install { asked: Some(custom.to_string_lossy().into_owned()), ..computer.install() };
        assert_eq!(install.home(), Some(custom), "{file}");
    }
    let pointed = computer.at("pointed-sync");
    computer.write("pointed-sync/sync-config.json", "{}");
    let pointer = serde_json::json!({ "home": pointed });
    computer.write("roaming/home.json", &pointer.to_string());
    assert_eq!(computer.install().home(), Some(pointed));

    let empty = computer.at("empty-asked");
    fs::create_dir_all(&empty).unwrap();
    let install = Install { asked: Some(empty.to_string_lossy().into_owned()), ..computer.install() };
    assert_eq!(install.home(), None);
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
fn a_system_without_portable_copies_pays_the_marker_no_mind() {
    let computer = Computer::new();
    computer.write("me/.fuyu/todos.json", "{}");
    computer.write("program/fuyu-portable.txt", "");
    computer.write("program/data/todos.json", "{}");
    let install = Install { knows_portable: false, ..computer.install() };
    assert_eq!(install.home(), Some(computer.at("me/.fuyu")));
    assert!(!install.self_contained());
    let here = Install::here(|_| None, None, "1.2.3");
    assert_eq!(here.knows_portable, cfg!(windows));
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
async fn a_clean_computer_answers_with_nothing() {
    let computer = Computer::new();
    let kernel = computer.kernel();
    provide(&kernel, computer.install(), None).unwrap();
    let legacy = kernel.service::<LegacyV1>();
    assert_eq!(legacy.home(caller(CALENDAR), ()).await.unwrap().path, None);
    let settings = legacy.settings(caller(CALENDAR), Wanted::default()).await.unwrap();
    assert!(settings.complete && settings.values.is_empty());
    assert!(legacy.adopt_secrets(caller(CALENDAR), ()).await.unwrap().is_empty());
    assert!(legacy.adopt_secrets(caller(AI_SERVICES), ()).await.unwrap().is_empty());
    assert!(legacy.adopt_secrets(caller(LYRICS), ()).await.unwrap().is_empty());
    assert!(legacy.adopt_secrets(caller(ACTIONS), ()).await.unwrap().is_empty());
    assert!(legacy.adopt_secrets(caller(USAGE), ()).await.unwrap().is_empty());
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

struct SelectiveVault {
    inner: Arc<MemoryVault>,
    locked: std::sync::Mutex<BTreeSet<String>>,
}

impl SelectiveVault {
    fn new(inner: Arc<MemoryVault>, locked: &[&str]) -> Arc<Self> {
        Arc::new(Self {
            inner,
            locked: std::sync::Mutex::new(locked.iter().map(|name| (*name).to_owned()).collect()),
        })
    }

    fn unlock_all(&self) {
        self.locked.lock().unwrap().clear();
    }
}

impl Vault for SelectiveVault {
    fn room(&self) -> usize {
        self.inner.room()
    }

    fn read(&self, service: &str, account: &str) -> Result<Option<String>> {
        if self.locked.lock().unwrap().contains(account) {
            let value = self.inner.read(service, account)?.unwrap_or_default();
            return Err(Error::os_permission("keychain", format!("refused {value}")));
        }
        self.inner.read(service, account)
    }

    fn write(&self, _: &str, _: &str, _: &str) -> Result<()> {
        panic!("the old store is only read")
    }

    fn delete(&self, _: &str, _: &str) -> Result<()> {
        panic!("the old store is only read")
    }

    fn accounts(&self, service: &str) -> Result<Option<Vec<String>>> {
        self.inner.accounts(service)
    }
}

fn selective_keys(computer: &Computer, vault: Arc<SelectiveVault>) -> (Keys, Secrets) {
    let new = Secrets::new(Arc::new(MemoryVault::default()), &computer.at("new/secrets"), "test.new.", Arc::new(|_| {}));
    (Keys { old: vault, new: new.clone(), space: SPACE.into() }, new)
}

#[tokio::test(flavor = "multi_thread")]
async fn fixed_secrets_belong_only_to_their_own_plugin_and_rename_where_needed() {
    let computer = Computer::new();
    let old = Arc::new(MemoryVault::default());
    let translation = format!("{SPACE}translation");
    let apple = format!("{SPACE}apple-music");
    let bark = format!("{SPACE}bark");
    let ai_pairs = [
        ("deepseek", "FAKE-SECRET-DEEPSEEK"),
        ("volcengine", "FAKE-SECRET-VOLC"),
        ("dashscope", "FAKE-SECRET-DASH"),
        ("moonshot", "FAKE-SECRET-KIMI"),
        ("siliconflow", "FAKE-SECRET-SF"),
        ("openai", "FAKE-SECRET-OA"),
        ("custom", "FAKE-SECRET-CUSTOM"),
        ("custom-key-origins", r#"["https://secret-relay.example"]"#),
    ];
    for (name, value) in ai_pairs {
        old.write(&translation, name, value).unwrap();
    }
    old.write(&translation, "custom-address", "https://secret-relay.example/v1").unwrap();
    old.write(&translation, "unlisted-provider", "FAKE-SECRET-UNLISTED").unwrap();
    old.write(&apple, "media-user-token", "FAKE-SECRET-APPLE-TOKEN").unwrap();
    old.write(&apple, "other-token", "FAKE-SECRET-OTHER").unwrap();
    old.write(&bark, "device-key", "FAKE-SECRET-BARK").unwrap();
    let before_count = old.entries().len();

    let vault = SelectiveVault::new(Arc::clone(&old), &[]);
    let (keys, new) = selective_keys(&computer, vault);
    let kernel = computer.kernel();
    provide(&kernel, computer.install(), Some(keys)).unwrap();
    let legacy = kernel.service::<LegacyV1>();

    for stranger in ["@fuyu/translation", "@fuyu/mail", "@someone/else"] {
        assert!(legacy.adopt_secrets(caller(stranger), ()).await.unwrap().is_empty(), "{stranger}");
        assert!(new.list(stranger, None).unwrap().is_empty(), "{stranger}");
    }
    assert!(legacy.adopt_secrets(Caller::default(), ()).await.unwrap().is_empty());

    let moved_ai = legacy.adopt_secrets(caller(AI_SERVICES), ()).await.unwrap();
    assert_eq!(
        moved_ai,
        ["deepseek", "volcengine", "dashscope", "moonshot", "siliconflow", "openai", "custom", "custom-key-origins"]
    );
    for (name, value) in ai_pairs {
        assert_eq!(new.get(AI_SERVICES, None, name).unwrap(), value, "{name}");
    }
    assert!(new.get(AI_SERVICES, None, "custom-address").is_err());
    assert!(new.get(AI_SERVICES, None, "unlisted-provider").is_err());
    assert!(new.get(AI_SERVICES, None, "apple-music-token").is_err());
    assert!(new.list(LYRICS, None).unwrap().is_empty());

    let moved_lyrics = legacy.adopt_secrets(caller(LYRICS), ()).await.unwrap();
    assert_eq!(moved_lyrics, ["apple-music-token"]);
    assert_eq!(new.get(LYRICS, None, "apple-music-token").unwrap(), "FAKE-SECRET-APPLE-TOKEN");
    assert!(new.get(LYRICS, None, "media-user-token").is_err());
    assert_eq!(new.list(LYRICS, None).unwrap(), ["apple-music-token"]);

    assert!(new.list(PUSH, None).unwrap().is_empty());
    assert_eq!(legacy.adopt_secrets(caller(PUSH), ()).await.unwrap(), ["device-key"]);
    assert_eq!(new.get(PUSH, None, "device-key").unwrap(), "FAKE-SECRET-BARK");
    let push_trail: Vec<String> = kernel.trail().of(PUSH).into_iter().map(|trace| trace.what).collect();
    assert_eq!(push_trail, [format!("{bark}/device-key")]);

    assert!(legacy.adopt_secrets(caller(AI_SERVICES), ()).await.unwrap().is_empty());
    assert!(legacy.adopt_secrets(caller(LYRICS), ()).await.unwrap().is_empty());
    assert!(legacy.adopt_secrets(caller(PUSH), ()).await.unwrap().is_empty());
    assert_eq!(old.entries().len(), before_count);

    let secrets_markers = [
        "FAKE-SECRET-DEEPSEEK",
        "FAKE-SECRET-VOLC",
        "FAKE-SECRET-DASH",
        "FAKE-SECRET-KIMI",
        "FAKE-SECRET-SF",
        "FAKE-SECRET-OA",
        "FAKE-SECRET-CUSTOM",
        "FAKE-SECRET-APPLE-TOKEN",
        "secret-relay.example",
    ];
    let ai_trail: Vec<String> = kernel.trail().of(AI_SERVICES).into_iter().map(|trace| trace.what).collect();
    let lyrics_trail: Vec<String> = kernel.trail().of(LYRICS).into_iter().map(|trace| trace.what).collect();
    assert_eq!(ai_trail.len(), 8);
    assert_eq!(lyrics_trail, [format!("{apple}/media-user-token")]);
    for marker in secrets_markers {
        assert!(!moved_ai.join(" ").contains(marker), "{marker}");
        assert!(!moved_lyrics.join(" ").contains(marker), "{marker}");
        assert!(ai_trail.iter().chain(&lyrics_trail).all(|what| !what.contains(marker)), "{marker}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn custom_key_origins_never_moves_without_custom() {
    let translation = format!("{SPACE}translation");

    let computer = Computer::new();
    let old = Arc::new(MemoryVault::default());
    old.write(&translation, "custom-key-origins", r#"["https://one.example"]"#).unwrap();
    let (keys, new) = selective_keys(&computer, SelectiveVault::new(old, &[]));
    let kernel = computer.kernel();
    provide(&kernel, computer.install(), Some(keys)).unwrap();
    let legacy = kernel.service::<LegacyV1>();
    assert!(legacy.adopt_secrets(caller(AI_SERVICES), ()).await.unwrap().is_empty());
    assert!(new.list(AI_SERVICES, None).unwrap().is_empty());

    let computer = Computer::new();
    let old = Arc::new(MemoryVault::default());
    old.write(&translation, "custom", "FAKE-OLD-CUSTOM").unwrap();
    old.write(&translation, "custom-key-origins", r#"["https://old.example"]"#).unwrap();
    let (keys, new) = selective_keys(&computer, SelectiveVault::new(old, &[]));
    new.set(AI_SERVICES, "custom", "FAKE-NEW-CUSTOM").unwrap();
    let kernel = computer.kernel();
    provide(&kernel, computer.install(), Some(keys)).unwrap();
    let legacy = kernel.service::<LegacyV1>();
    assert!(legacy.adopt_secrets(caller(AI_SERVICES), ()).await.unwrap().is_empty());
    assert_eq!(new.get(AI_SERVICES, None, "custom").unwrap(), "FAKE-NEW-CUSTOM");
    assert!(new.get(AI_SERVICES, None, "custom-key-origins").is_err());

    for locked_name in ["custom", "custom-key-origins"] {
        let computer = Computer::new();
        let old = Arc::new(MemoryVault::default());
        old.write(&translation, "custom", "FAKE-LOCKED-CUSTOM").unwrap();
        old.write(&translation, "custom-key-origins", r#"["https://locked.example"]"#).unwrap();
        let vault = SelectiveVault::new(old, &[locked_name]);
        let (keys, new) = selective_keys(&computer, Arc::clone(&vault));
        let kernel = computer.kernel();
        provide(&kernel, computer.install(), Some(keys)).unwrap();
        let legacy = kernel.service::<LegacyV1>();
        let err = legacy.adopt_secrets(caller(AI_SERVICES), ()).await.unwrap_err();
        assert_eq!(err.code, "os-permission", "{locked_name}");
        assert!(!err.message.contains("FAKE-LOCKED-CUSTOM") && !err.message.contains("locked.example"));
        assert!(new.list(AI_SERVICES, None).unwrap().is_empty(), "{locked_name}");

        vault.unlock_all();
        assert_eq!(legacy.adopt_secrets(caller(AI_SERVICES), ()).await.unwrap(), ["custom", "custom-key-origins"]);
        assert_eq!(new.get(AI_SERVICES, None, "custom").unwrap(), "FAKE-LOCKED-CUSTOM");
        assert_eq!(new.get(AI_SERVICES, None, "custom-key-origins").unwrap(), r#"["https://locked.example"]"#);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn existing_secrets_stay_and_a_half_failed_move_finishes_on_retry_without_leaking_values() {
    let computer = Computer::new();
    let old = Arc::new(MemoryVault::default());
    let translation = format!("{SPACE}translation");
    let apple = format!("{SPACE}apple-music");
    old.write(&translation, "deepseek", "FAKE-VAL-DS").unwrap();
    old.write(&translation, "siliconflow", "FAKE-VAL-SF").unwrap();
    old.write(&translation, "openai", "FAKE-VAL-OA").unwrap();
    old.write(&translation, "moonshot", "FAKE-VAL-KIMI").unwrap();
    old.write(&translation, "custom", "FAKE-VAL-CUSTOM").unwrap();
    old.write(&translation, "custom-key-origins", r#"["https://secret-origin.example"]"#).unwrap();
    old.write(&apple, "media-user-token", "FAKE-VAL-APPLE").unwrap();

    let vault = SelectiveVault::new(old, &["moonshot", "custom"]);
    let (keys, new) = selective_keys(&computer, Arc::clone(&vault));
    new.set(AI_SERVICES, "openai", "MINE-OA").unwrap();
    new.set(LYRICS, "apple-music-token", "MINE-APPLE").unwrap();

    let kernel = computer.kernel();
    provide(&kernel, computer.install(), Some(keys)).unwrap();
    let legacy = kernel.service::<LegacyV1>();

    assert!(legacy.adopt_secrets(caller(LYRICS), ()).await.unwrap().is_empty());
    assert_eq!(new.get(LYRICS, None, "apple-music-token").unwrap(), "MINE-APPLE");

    let failure = legacy.adopt_secrets(caller(AI_SERVICES), ()).await.unwrap_err();
    assert_eq!(failure.code, "os-permission");
    for secret in ["FAKE-VAL-DS", "FAKE-VAL-SF", "FAKE-VAL-OA", "FAKE-VAL-KIMI", "FAKE-VAL-CUSTOM", "MINE-OA", "secret-origin.example"] {
        assert!(!failure.message.contains(secret) && !failure.code.contains(secret), "{secret}: {failure:?}");
    }
    assert_eq!(new.get(AI_SERVICES, None, "deepseek").unwrap(), "FAKE-VAL-DS");
    assert_eq!(new.get(AI_SERVICES, None, "siliconflow").unwrap(), "FAKE-VAL-SF");
    assert_eq!(new.get(AI_SERVICES, None, "openai").unwrap(), "MINE-OA");
    assert!(new.get(AI_SERVICES, None, "moonshot").is_err());
    assert!(new.get(AI_SERVICES, None, "custom").is_err());
    assert!(new.get(AI_SERVICES, None, "custom-key-origins").is_err());

    vault.unlock_all();
    let rest = legacy.adopt_secrets(caller(AI_SERVICES), ()).await.unwrap();
    assert_eq!(rest, ["moonshot", "custom", "custom-key-origins"]);
    assert_eq!(new.get(AI_SERVICES, None, "deepseek").unwrap(), "FAKE-VAL-DS");
    assert_eq!(new.get(AI_SERVICES, None, "siliconflow").unwrap(), "FAKE-VAL-SF");
    assert_eq!(new.get(AI_SERVICES, None, "openai").unwrap(), "MINE-OA");
    assert_eq!(new.get(AI_SERVICES, None, "moonshot").unwrap(), "FAKE-VAL-KIMI");
    assert_eq!(new.get(AI_SERVICES, None, "custom").unwrap(), "FAKE-VAL-CUSTOM");
    assert_eq!(new.get(AI_SERVICES, None, "custom-key-origins").unwrap(), r#"["https://secret-origin.example"]"#);
    assert!(legacy.adopt_secrets(caller(AI_SERVICES), ()).await.unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_secret_kept_in_pieces_is_moved_whole_or_not_at_all() {
    let computer = Computer::new();
    let old = Arc::new(MemoryVault::default());
    let service = format!("{SPACE}calendar");
    let mark = r#"{"__fuyu_chunked__":1,"chunks":2}"#;
    for (name, value) in [("cal-1", mark), ("cal-1:chunk-0", "ab"), ("cal-1:chunk-1", "cd"), ("cal-2", mark), ("cal-2:chunk-0", "ef")] {
        old.write(&service, name, value).unwrap();
    }
    computer.write("me/.fuyu/home-migration.json", "{}");
    computer.write("me/.fuyu/calendar-sources.json", &sources(&["cal-1", "cal-2"]));
    let (keys, new) = keys(&computer, old);
    let kernel = computer.kernel();
    provide(&kernel, computer.install(), Some(keys)).unwrap();
    let failed = kernel.service::<LegacyV1>().adopt_secrets(caller(CALENDAR), ()).await.unwrap_err();
    assert_eq!(failed.code, "damaged");
    assert_eq!(new.get(CALENDAR, None, "cal-1").unwrap(), "abcd");
    assert!(new.get(CALENDAR, None, "cal-2").is_err());
}

const ACTIONS: &str = "@fuyu/actions";

#[tokio::test(flavor = "multi_thread")]
async fn the_secrets_of_old_actions_move_under_the_new_name() {
    let computer = Computer::new();
    let old = Arc::new(MemoryVault::default());
    let service = format!("{SPACE}plugin.actions");
    old.write(&service, "a1b2c3d4e5f6.listed", "one").unwrap();
    old.write(&service, "a1b2c3d4e5f6.held", r#"{"__fuyu_chunked__":1,"chunks":1}"#).unwrap();
    old.write(&service, "a1b2c3d4e5f6.held:chunk-0", "two").unwrap();
    computer.write("me/.fuyu/home-migration.json", "{}");
    computer.write("me/.fuyu/plugin-secrets.json", r#"{ "actions": ["a1b2c3d4e5f6.listed"], "image-host": ["token"] }"#);
    let (keys, new) = keys(&computer, old);
    let kernel = computer.kernel();
    provide(&kernel, computer.install(), Some(keys)).unwrap();
    let moved = kernel.service::<LegacyV1>().adopt_secrets(caller(ACTIONS), ()).await.unwrap();
    assert_eq!(moved.len(), 2, "{moved:?}");
    assert_eq!(new.get(ACTIONS, None, "a1b2c3d4e5f6.listed").unwrap(), "one");
    assert_eq!(new.get(ACTIONS, None, "a1b2c3d4e5f6.held").unwrap(), "two");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_secret_removed_after_it_moved_does_not_come_back() {
    let computer = Computer::new();
    let old = Arc::new(MemoryVault::default());
    old.write(&format!("{SPACE}calendar"), "cal-1", "a").unwrap();
    computer.write("me/.fuyu/home-migration.json", "{}");
    computer.write("me/.fuyu/calendar-sources.json", &sources(&["cal-1", "cal-locked"]));
    let (keys, new) = keys(&computer, old);
    let kernel = computer.kernel();
    provide(&kernel, computer.install(), Some(keys)).unwrap();
    let legacy = kernel.service::<LegacyV1>();
    assert!(legacy.adopt_secrets(caller(CALENDAR), ()).await.is_err());
    new.remove(CALENDAR, "cal-1").unwrap();
    assert!(legacy.adopt_secrets(caller(CALENDAR), ()).await.is_err());
    assert!(new.get(CALENDAR, None, "cal-1").is_err());
    new.purge(CALENDAR).unwrap();
    assert!(legacy.adopt_secrets(caller(CALENDAR), ()).await.is_err());
    assert_eq!(new.get(CALENDAR, None, "cal-1").unwrap(), "a");
}

#[tokio::test(flavor = "multi_thread")]
async fn names_the_old_index_held_are_known_where_the_store_cannot_list_them() {
    let computer = Computer::new();
    let same = "@fuyu/image-host";
    let vault = Arc::new(MemoryVault::new(2560, false));
    vault.write("test.new.plugin.@fuyu/image-host", "token", "t").unwrap();
    computer.write("me/.fuyu/home-migration.json", "{}");
    computer.write("me/.fuyu/plugin-secrets.json", r#"{ "@fuyu/image-host": ["token"], "actions": ["x"] }"#);
    let start = || {
        let new = Secrets::new(vault.clone(), &computer.at("new/secrets"), "test.new.", Arc::new(|_| {}));
        let keys = Keys { old: Arc::new(MemoryVault::default()), new: new.clone(), space: SPACE.into() };
        let kernel = computer.kernel();
        provide(&kernel, computer.install(), Some(keys)).unwrap();
        (kernel, new)
    };
    let (_first, new) = start();
    assert_eq!(new.list(same, None).unwrap(), ["token"]);
    new.remove(same, "token").unwrap();
    let (_second, new) = start();
    assert!(new.list(same, None).unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn purging_a_plugin_does_not_revive_ghost_secret_names_after_restart() {
    let computer = Computer::new();
    let same = "@fuyu/image-host";
    let vault = Arc::new(MemoryVault::new(2560, false));
    vault.write("test.new.plugin.@fuyu/image-host", "token", "t").unwrap();
    computer.write("me/.fuyu/home-migration.json", "{}");
    computer.write("me/.fuyu/plugin-secrets.json", r#"{ "@fuyu/image-host": ["token"] }"#);
    let start = || {
        let new = Secrets::new(vault.clone(), &computer.at("new/secrets"), "test.new.", Arc::new(|_| {}));
        let keys = Keys { old: Arc::new(MemoryVault::default()), new: new.clone(), space: SPACE.into() };
        let kernel = computer.kernel();
        provide(&kernel, computer.install(), Some(keys)).unwrap();
        (kernel, new)
    };
    let (_first, new) = start();
    assert_eq!(new.list(same, None).unwrap(), ["token"]);
    new.purge(same).unwrap();
    let (_second, new) = start();
    assert!(new.list(same, None).unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_damaged_list_is_said_where_the_store_cannot_name_what_it_holds() {
    let computer = Computer::new();
    computer.write("me/.fuyu/home-migration.json", "{}");
    computer.write("me/.fuyu/plugin-secrets.json", "{");
    for (lists, expected) in [(true, Ok(0)), (false, Err("damaged".to_owned()))] {
        let (keys, _) = keys(&computer, Arc::new(MemoryVault::new(2560, lists)));
        let kernel = computer.kernel();
        provide(&kernel, computer.install(), Some(keys)).unwrap();
        let asked = kernel.service::<LegacyV1>().adopt_secrets(caller(ACTIONS), ()).await;
        assert_eq!(asked.map(|moved| moved.len()).map_err(|failure| failure.code), expected);
    }
}

#[test]
fn no_two_old_places_give_one_plugin_the_same_name() {
    let mut taken = std::collections::BTreeSet::new();
    for one in &super::ADOPTABLE {
        let super::Source::Fixed(names) = one.source else { continue };
        for name in names {
            let companion = name.with.map(|(_, to)| to);
            for to in [Some(name.to), companion].into_iter().flatten() {
                assert!(taken.insert((one.plugin, to)), "{} gets {to} twice", one.plugin);
            }
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn the_usage_keys_come_over_from_both_old_services() {
    let computer = Computer::new();
    let old = Arc::new(MemoryVault::default());
    let plan = format!("{SPACE}plan-usage");
    let relay = format!("{SPACE}relay-balance");
    let openrouter = r#"{"key":"FAKE-SECRET-OR"}"#;
    let newapi = r#"{"key":"FAKE-SECRET-NA","url":"https://relay.example.invalid"}"#;
    for (service, name, value) in [
        (&plan, "glm", "FAKE-SECRET-GLM"),
        (&plan, "kimi", "FAKE-SECRET-KIMI"),
        (&plan, "unlisted", "FAKE-SECRET-UNLISTED"),
        (&relay, "openrouter", openrouter),
        (&relay, "newapi", newapi),
        (&relay, "sub2api", r#"{"__fuyu_chunked__":1,"chunks":3}"#),
        (&relay, "sub2api:chunk-0", r#"{"key":"FAKE-SE"#),
        (&relay, "sub2api:chunk-1", r#"CRET-SUB","refresh_token":"FAKE-SE"#),
        (&relay, "sub2api:chunk-2", r#"CRET-REFRESH"}"#),
    ] {
        old.write(service, name, value).unwrap();
    }
    computer.write("me/.fuyu/home-migration.json", "{}");
    let (keys, new) = keys(&computer, Arc::clone(&old));
    new.set(USAGE, "kimi", "MINE-KIMI").unwrap();
    let kernel = computer.kernel();
    provide(&kernel, computer.install(), Some(keys)).unwrap();
    let legacy = kernel.service::<LegacyV1>();

    for stranger in ["@fuyu/mail", "@someone/agent-usage"] {
        assert!(legacy.adopt_secrets(caller(stranger), ()).await.unwrap().is_empty(), "{stranger}");
        assert!(new.list(stranger, None).unwrap().is_empty(), "{stranger}");
    }
    let moved = legacy.adopt_secrets(caller(USAGE), ()).await.unwrap();
    assert_eq!(moved, ["glm", "openrouter", "newapi", "sub2api"]);
    assert_eq!(new.get(USAGE, None, "glm").unwrap(), "FAKE-SECRET-GLM");
    assert_eq!(new.get(USAGE, None, "kimi").unwrap(), "MINE-KIMI");
    assert_eq!(new.get(USAGE, None, "openrouter").unwrap(), openrouter);
    assert_eq!(new.get(USAGE, None, "newapi").unwrap(), newapi);
    assert_eq!(new.get(USAGE, None, "sub2api").unwrap(), r#"{"key":"FAKE-SECRET-SUB","refresh_token":"FAKE-SECRET-REFRESH"}"#);
    assert!(new.get(USAGE, None, "unlisted").is_err());
    assert!(legacy.adopt_secrets(caller(USAGE), ()).await.unwrap().is_empty());
    for name in ["glm", "openrouter"] {
        new.remove(USAGE, name).unwrap();
    }
    assert!(legacy.adopt_secrets(caller(USAGE), ()).await.unwrap().is_empty());
    assert!(["glm", "openrouter"].iter().all(|name| new.get(USAGE, None, name).is_err()));
    assert_eq!(old.entries().len(), 9);
    let noted: Vec<String> = kernel.trail().of(USAGE).into_iter().map(|trace| trace.what).collect();
    assert_eq!(noted.len(), 4);
    assert!(noted.iter().all(|what| !what.contains("FAKE") && !what.contains("example")), "{noted:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_phone_keeps_its_old_keys_and_the_old_app_keeps_them_too() {
    const PHONE: &str = "@fuyu/mobile-bridge";
    let computer = Computer::new();
    let old = Arc::new(MemoryVault::default());
    let service = format!("{SPACE}plugin.{PHONE}");
    let kept = [("identity", "FAKE-SECRET-ID"), ("relayAccessCode", "FAKE-SECRET-CODE"), ("relayRooms", "FAKE-SECRET-ROOMS")];
    for (name, value) in kept {
        old.write(&service, name, value).unwrap();
    }
    computer.write("me/.fuyu/home-migration.json", "{}");
    let (keys, new) = keys(&computer, Arc::clone(&old));
    let kernel = computer.kernel();
    provide(&kernel, computer.install(), Some(keys)).unwrap();
    let legacy = kernel.service::<LegacyV1>();
    assert!(legacy.adopt_secrets(caller("@someone/mobile-bridge"), ()).await.unwrap().is_empty());
    assert_eq!(legacy.adopt_secrets(caller(PHONE), ()).await.unwrap(), kept.map(|(name, _)| name));
    for (name, value) in kept {
        assert_eq!(new.get(PHONE, None, name).unwrap(), value);
        assert_eq!(old.read(&service, name).unwrap().as_deref(), Some(value));
    }
    new.remove(PHONE, "relayRooms").unwrap();
    assert!(legacy.adopt_secrets(caller(PHONE), ()).await.unwrap().is_empty());
    assert!(new.get(PHONE, None, "relayRooms").is_err());
    assert_eq!(old.entries().len(), 3);
    let noted = kernel.trail().of(PHONE);
    assert!(!noted.is_empty() && noted.iter().all(|trace| !trace.what.contains("FAKE")));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_mail_passwords_come_over_under_names_that_do_not_show_the_address() {
    const MAIL: &str = "@fuyu/mail";
    let several = r#"{"accounts":[{"email":" One@Example.com ","enabled":true},{"email":"gone@example.com"}]}"#;
    for (lists, single) in [(true, false), (false, false), (false, true)] {
        let computer = Computer::new();
        let stored = if single { r#"{"email":"one@example.com","enabled":true}"# } else { several };
        computer.settings("me/.fuyu", &[("fuyu-qq-mail-settings", stored)]);
        let old = Arc::new(MemoryVault::new(2560, lists));
        let service = format!("{SPACE}qq-mail");
        old.write(&service, "one@example.com", "FAKE-SECRET-ONE").unwrap();
        old.write(&service, "listed@example.com", "FAKE-SECRET-LISTED").unwrap();
        let (keys, new) = keys(&computer, Arc::clone(&old));
        let kernel = computer.kernel();
        provide(&kernel, computer.install(), Some(keys)).unwrap();
        let legacy = kernel.service::<LegacyV1>();

        let mut expected = vec![secret_name("one@example.com")];
        if lists {
            expected.push(secret_name("listed@example.com"));
        }
        let moved: BTreeSet<String> = legacy.adopt_secrets(caller(MAIL), ()).await.unwrap().into_iter().collect();
        assert_eq!(moved, expected.iter().cloned().collect());
        assert_eq!(new.get(MAIL, None, &expected[0]).unwrap(), "FAKE-SECRET-ONE");
        new.remove(MAIL, &expected[0]).unwrap();
        assert!(legacy.adopt_secrets(caller(MAIL), ()).await.unwrap().is_empty());
        assert!(new.get(MAIL, None, &expected[0]).is_err());
        assert_eq!(old.entries().len(), 2);
        let noted = kernel.trail().of(MAIL);
        assert!(!noted.is_empty() && noted.iter().all(|trace| !trace.what.contains('@') && !trace.what.contains("FAKE")));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn sync_secrets_move_only_to_the_sync_plugin() {
    use app_system_machine::crypto::{Crypto, CryptoService};
    use fuyu_system_machine::crypto::{Check, Crypto as _, Erase, LoadSecret};
    use sha2::{Digest, Sha256};

    const SYNC: &str = "@fuyu/sync";
    let computer = Computer::new();
    let old = Arc::new(MemoryVault::default());
    let service = format!("{SPACE}sync");
    let raw_key = [0x42u8; 32];
    let hex_key: String = raw_key.iter().map(|byte| format!("{byte:02x}")).collect();
    old.write(&service, "webdav-password", "FAKE-SECRET-DAV").unwrap();
    old.write(&service, "encryption-data-key", &hex_key).unwrap();
    old.write(&service, "unrelated", "FAKE-SECRET-OTHER").unwrap();
    computer.write("me/.fuyu/home-migration.json", "{}");
    let (keys_arg, new) = keys(&computer, Arc::clone(&old));
    let kernel = computer.kernel();
    provide(&kernel, computer.install(), Some(keys_arg)).unwrap();
    let legacy = kernel.service::<LegacyV1>();
    let crypto = CryptoService(Crypto::new(new.clone()));

    assert!(legacy.adopt_secrets(caller("@someone/sync"), ()).await.unwrap().is_empty());
    assert_eq!(
        legacy.adopt_secrets(caller(SYNC), ()).await.unwrap(),
        ["webdav-password", "encryption-data-key"]
    );
    assert_eq!(new.get(SYNC, None, "webdav-password").unwrap(), "FAKE-SECRET-DAV");
    assert!(new.get(SYNC, None, "encryption-data-key").is_err());
    assert!(new.get(SYNC, None, "unrelated").is_err());
    let handle = crypto
        .load_secret(caller(SYNC), LoadSecret::new("encryption-data-key".into()))
        .await
        .unwrap()
        .expect("migrated symmetric encryption key");
    let check = crypto
        .check_value(caller(SYNC), Check::new().with_key(handle).with_domain("fuyu-sync-key-check-v1:".into()))
        .await
        .unwrap();
    let mut expected = Sha256::new();
    expected.update(b"fuyu-sync-key-check-v1:");
    expected.update(raw_key);
    assert_eq!(check.0, expected.finalize().as_slice());

    crypto.erase(caller(SYNC), Erase::new("encryption-data-key".into())).await.unwrap();
    assert!(legacy.adopt_secrets(caller(SYNC), ()).await.unwrap().is_empty());
    assert!(crypto.load_secret(caller(SYNC), LoadSecret::new("encryption-data-key".into())).await.unwrap().is_none());
    let noted = kernel.trail().of(SYNC);
    assert_eq!(noted.len(), 2);
    assert!(noted.iter().all(|trace| !trace.what.contains("FAKE") && !trace.what.contains(&hex_key)));

    let broken_computer = Computer::new();
    let broken_old = Arc::new(MemoryVault::default());
    broken_old.write(&service, "encryption-data-key", "not-a-hex-key").unwrap();
    broken_computer.write("me/.fuyu/home-migration.json", "{}");
    let (broken_keys, _) = keys(&broken_computer, broken_old);
    let broken_kernel = broken_computer.kernel();
    provide(&broken_kernel, broken_computer.install(), Some(broken_keys)).unwrap();
    let err = broken_kernel.service::<LegacyV1>().adopt_secrets(caller(SYNC), ()).await.unwrap_err();
    assert_eq!(err.code, "damaged");
}

#[tokio::test(flavor = "multi_thread")]
async fn community_copy_cache_is_readable_for_about_but_excluded_from_backup_snapshots() {
    let computer = Computer::new();
    let payload = r#"{"groups":[{"name":"Fuyu"}]}"#;
    computer.web(&[("fuyu-community-copy", payload), ("fuyu-locale", "zh-CN")]);
    let kernel = computer.kernel();
    provide(&kernel, computer.install(), None).unwrap();
    let legacy = kernel.service::<LegacyV1>();

    let got = legacy.settings(caller("@fuyu/about"), wanted(&["fuyu-community-copy"])).await.unwrap();
    assert!(got.complete);
    assert_eq!(got.values.get("fuyu-community-copy").map(String::as_str), Some(payload));

    let local_storage = BTreeMap::from([
        ("fuyu-community-copy".to_owned(), payload.to_owned()),
        ("fuyu-locale".to_owned(), "zh-CN".to_owned()),
    ]);
    let id = crate::backup::create(
        &computer.at("me/.fuyu"),
        &crate::backup::Request {
            from_version: "0.4.2",
            to_version: "0.5.0",
            now_ms: 1000,
            local_storage: &local_storage,
            replaced: &[],
            limits: crate::backup::Limits::default(),
        },
    ).unwrap();
    let saved: BTreeMap<String, String> = serde_json::from_slice(
        &fs::read(computer.at(&format!("me/.fuyu/backups/{id}/local-storage.json"))).unwrap(),
    ).unwrap();
    assert!(!saved.contains_key("fuyu-community-copy"));
    assert_eq!(saved.get("fuyu-locale").map(String::as_str), Some("zh-CN"));
}
