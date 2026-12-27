use std::{fs, sync::Mutex};

use app_kernel::{Kernel, Launch, Launching, Options, Patience, Preferences, Runner, Source as From};
use fuyu_api::PluginRuntime;

use super::*;
use crate::{Source, tests::lock};

const ID: &str = "@one/keys";
const FIELDS: &str = r#"
id = "@one/keys"
runtime = "rust"
version = "1.0.0"
title = { zh = "示例", en = "Example" }
summary = { zh = "示例", en = "Example" }
license = "MIT"
icon = "icon.svg"

[[settings]]
key = "token"
kind = "password"
title = { zh = "密钥", en = "Key" }
secret_id = "kept-as"
"#;

struct Off;

impl Runner for Off {
    fn available(&self, _: PluginRuntime) -> bool { true }

    fn launch(&self, _: Launch, _: Arc<dyn app_kernel::Hears>) -> Launching<'_> {
        panic!("a plugin that is off is not started by the settings")
    }
}

#[derive(Default)]
struct Told(Mutex<Vec<String>>);

impl PluginSecrets for Told {
    fn is_kept(&self, plugin: &str, name: &str) -> Result<bool, SecretError> {
        lock(&self.0).push(format!("{plugin} {name}"));
        Ok(true)
    }

    fn keep(&self, plugin: &str, name: &str, secret: Option<&str>) -> Result<(), SecretError> {
        lock(&self.0).push(format!("{plugin} {name} {}", secret.is_some()));
        Ok(())
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn a_secret_goes_only_to_the_very_plugin_the_page_was_opened_for() {
    let home = tempfile::tempdir().unwrap();
    let kernel = Arc::new(Kernel::new(Options {
        home: home.path().join("engine"),
        runner: Arc::new(Off),
        tells: Arc::new(|_| {}),
        locale: "zh-CN".into(),
        utc_offset_min: Box::new(|| 0),
        fallback: Default::default(),
        limits: Default::default(),
        runtime: tokio::runtime::Handle::current(),
    }));
    let folder = home.path().join("sample");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("plugin.toml"), FIELDS).unwrap();
    fs::write(folder.join("plugin.wasm"), b"unused").unwrap();
    let install = || kernel.install_local(folder.clone(), From::File, Patience::User, true);
    install().await.unwrap();
    let desk = Desk::new(Preferences::open(home.path().join("settings.json")).0);
    let told = Arc::new(Told::default());
    desk.ready(Arc::clone(&kernel));
    let opened = desk.fresh_facts().snapshots.remove(ID).unwrap().unwrap();
    assert_eq!(desk.is_secret_kept(&opened, "token"), Err(SecretError::Unavailable));
    desk.secrets_ready(told.clone());
    assert_eq!(desk.is_secret_kept(&opened, "token"), Ok(true));
    assert_eq!(desk.keep_secret(&opened, "token", Some("made-up")), Ok(()));
    assert_eq!(desk.keep_secret(&opened, "other", Some("made-up")), Err(SecretError::Changed));
    assert_eq!(std::mem::take(&mut *lock(&told.0)), ["@one/keys kept-as", "@one/keys kept-as true"]);
    install().await.unwrap();
    assert_eq!(desk.keep_secret(&opened, "token", Some("made-up")), Err(SecretError::Changed));
    assert_eq!(desk.is_secret_kept(&opened, "token"), Err(SecretError::Changed));
    assert!(lock(&told.0).is_empty());
    kernel.close().await;
}
