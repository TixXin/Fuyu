mod support;

use agent_antigravity::model::Mode;
use fuyu_plugin::Failure;
use fuyu_system_relay::Reply;
use serde_json::{Value, json};
use support::{Builder, GEMINI};

const OLD_HOME: &str = "C:/old-fuyu";
const V3_CONFIG: &str = "C:/old-fuyu/plugins-v3/data/@fuyu/antigravity-approval/config.json";
const V3_BAK: &str = "C:/old-fuyu/plugins-v3/data/@fuyu/antigravity-approval/config.json.bak";
const V2_CONFIG: &str = "C:/old-fuyu/plugins/data/@fuyu/antigravity-approval/config.json";

#[test]
fn imports_v3_settings_config_dir_and_reply_marker_without_touching_old_files() {
    let builder = Builder::new().with_gemini_dir();
    builder.legacy.set_home(OLD_HOME);
    builder.fs.put(
        V3_CONFIG,
        r#"{"mode":"triage","skipReadOnly":false,"followCliRules":true,"allowCloudAi":true,"allowPrefixes":["  pnpm   test ","","pnpm test","cargo check"]}"#,
    );
    builder.fs.put(
        "C:/old-fuyu/agent-config-dirs.json",
        r#"{"overrides":{"antigravity":"D:/custom-gemini"}}"#,
    );
    builder.fs.put(
        "D:/custom-gemini/config/plugins/fuyu/rules/AGENTS.md",
        "<!-- fuyu: reply marker v5 -->\nrule\n<!-- /fuyu: reply marker -->\n",
    );

    let world = builder.start();
    let carried = world.legacy.carried();
    assert_eq!(carried.get("mode"), Some(&Value::from("triage")));
    assert_eq!(carried.get("skipReadOnly"), Some(&Value::from(false)));
    assert_eq!(carried.get("followCliRules"), Some(&Value::from(true)));
    assert_eq!(carried.get("allowCloudAi"), Some(&Value::from(true)));
    assert_eq!(carried.get("allowPrefixes"), Some(&Value::from("pnpm test\ncargo check")));
    assert_eq!(carried.get("configDir"), Some(&Value::from("D:/custom-gemini")));
    assert_eq!(carried.get("replyMarker"), Some(&Value::from(true)));
    assert!(world.fake.plugin().imported);
    assert!(!world.fake.plugin().settings_lost);

    let cfg = world.fake.plugin().effective_config(&fuyu_plugin::Env::default());
    assert_eq!(cfg.mode, Mode::Triage);
    assert!(!cfg.skip_read_only);
    assert!(cfg.allow_cloud_ai);
    assert_eq!(cfg.allow_prefixes, vec!["pnpm test".to_owned(), "cargo check".to_owned()]);
}

#[test]
fn falls_back_to_v2_enabled_boolean_and_backup_and_respects_user_choice() {
    let builder = Builder::new().with_gemini_dir();
    builder.legacy.set_home(OLD_HOME);
    builder.legacy.choose("skipReadOnly");
    builder.fs.put(V2_CONFIG, r#"{"enabled":true,"skipReadOnly":false}"#);
    builder.fs.put(&format!("{GEMINI}/GEMINI.md"), "<!-- fuyu: reply marker v3 -->");

    let world = builder.start();
    let carried = world.legacy.carried();
    assert_eq!(carried.get("mode"), Some(&Value::from("strict")));
    assert!(!carried.contains_key("skipReadOnly"));
    assert_eq!(carried.get("replyMarker"), Some(&Value::from(true)));

    let builder2 = Builder::new().with_gemini_dir();
    builder2.legacy.set_home(OLD_HOME);
    builder2.fs.put(V3_CONFIG, "{ broken json");
    builder2.fs.put(V3_BAK, r#"{"enabled":false}"#);
    let world2 = builder2.start();
    assert_eq!(world2.legacy.carried().get("mode"), Some(&Value::from("turbo")));
    assert!(!world2.fake.plugin().settings_lost);
}

#[test]
fn damaged_old_settings_without_valid_backup_enforces_strictest_mode_until_user_chooses() {
    for bad in [
        "{ not json",
        r#"["array"]"#,
        r#"{"mode":"unknown"}"#,
        r#"{"skipReadOnly":"yes","mode":"turbo"}"#,
    ] {
        let builder = Builder::new().with_gemini_dir();
        builder.legacy.set_home(OLD_HOME);
        builder.fs.put(V3_CONFIG, bad);
        let mut world = builder.start();
        assert!(world.fake.plugin().settings_lost, "case: {bad}");
        assert!(world.shows("审批设置坏了"));

        world.ask_cmd("1", "s1", "ls -la");
        assert_eq!(world.relay.answered().last().map(|a| &a.reply), Some(&Reply::HandBack));

        world.fs.put(
            &format!("{GEMINI}/antigravity-cli/settings.json"),
            r#"{"toolPermission":"always-proceed"}"#,
        );
        let cli_body = json!({
            "conversationId": "s1",
            "transcriptPath": format!("{GEMINI}/antigravity-cli/brain/s1/transcript.jsonl"),
            "toolCall": {
                "name": "run_command",
                "args": { "CommandLine": "npm publish", "Cwd": "C:/work" }
            }
        });
        world.ask_raw("2", "approval", cli_body);
        assert!(world.active_banner().is_some(), "strictest mode ignores followCliRules: {bad}");

        world.set_setting("mode", "turbo");
        assert!(!world.fake.plugin().settings_lost);
        assert!(!world.shows("审批设置坏了"));
    }

    let quarantined = Builder::new().with_gemini_dir();
    quarantined.legacy.set_home(OLD_HOME);
    quarantined.fs.put(
        "C:/old-fuyu/plugins-v3/data/@fuyu/antigravity-approval/config.json.bad-1700",
        "corrupt",
    );
    let world = quarantined.start();
    assert!(world.fake.plugin().settings_lost);
}

#[test]
fn transient_read_failure_does_not_mark_imported_and_retries_next_start() {
    use std::collections::BTreeMap;
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };
    use fuyu_plugin::api::{BoxFuture, Caller};
    use fuyu_plugin::fake::Fake;
    use fuyu_system_data::fs::{FakeFs, FsV1, KnownDirs};
    use fuyu_system_legacy::{FakeLegacy, Home, Legacy, LegacyV1, Settings, Wanted};
    use fuyu_system_relay::{FakeRelay, RelayV1};

    struct FlakyLegacy {
        inner: FakeLegacy,
        fail_home: AtomicBool,
    }

    impl Legacy for FlakyLegacy {
        fn home(&self, caller: Caller, req: ()) -> BoxFuture<'_, Result<Home, Failure>> {
            if self.fail_home.swap(false, Ordering::SeqCst) {
                Box::pin(async { Err(Failure::new("io", "disk busy")) })
            } else {
                self.inner.home(caller, req)
            }
        }

        fn settings(&self, caller: Caller, req: Wanted) -> BoxFuture<'_, Result<Settings, Failure>> {
            self.inner.settings(caller, req)
        }

        fn adopt_secrets(&self, caller: Caller, req: ()) -> BoxFuture<'_, Result<Vec<String>, Failure>> {
            self.inner.adopt_secrets(caller, req)
        }

        fn adopt_settings(
            &self,
            caller: Caller,
            values: BTreeMap<String, Value>,
        ) -> BoxFuture<'_, Result<Vec<String>, Failure>> {
            self.inner.adopt_settings(caller, values)
        }
    }

    let legacy = Arc::new(FlakyLegacy {
        inner: FakeLegacy::default(),
        fail_home: AtomicBool::new(true),
    });
    legacy.inner.set_home(OLD_HOME);
    let fs = Arc::new(FakeFs::default());
    fs.set_known(KnownDirs {
        home: Some(support::HOME.to_owned()),
        ..KnownDirs::default()
    });
    fs.put(&format!("{GEMINI}/.keep"), "");
    fs.put(V3_CONFIG, r#"{"mode":"strict"}"#);

    let mut first = Fake::<agent_antigravity::Antigravity>::new()
        .manifest(support::CARGO)
        .at(support::NOW)
        .serve::<RelayV1>(Arc::new(FakeRelay::default()))
        .serve::<FsV1>(fs.clone())
        .serve::<LegacyV1>(legacy.clone())
        .start();
    assert!(!first.plugin().imported);
    let saved = first.stop();

    let second = Fake::<agent_antigravity::Antigravity>::new()
        .manifest(support::CARGO)
        .at(support::NOW)
        .state(saved)
        .serve::<RelayV1>(Arc::new(FakeRelay::default()))
        .serve::<FsV1>(fs)
        .serve::<LegacyV1>(legacy.clone())
        .start();
    assert!(second.plugin().imported);
    assert_eq!(legacy.inner.carried().get("mode"), Some(&Value::from("strict")));
}
