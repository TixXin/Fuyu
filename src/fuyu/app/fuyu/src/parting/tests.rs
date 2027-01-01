use std::{
    collections::{BTreeSet, HashMap, HashSet},
    ffi::OsString,
    fs, io,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, mpsc},
    time::{Duration, Instant},
};

use app_kernel::{
    Kernel, Limits, Options,
    home::{PORTABLE, Source},
};
use app_system_all as system;
use app_system_base::{
    blob::Blobs,
    confine::{Confine, USER_HOME},
    path::to_slash,
    place::{DataDir, Places as FsPlaces},
    trace::silent,
};
use app_system_machine::secrets::{MemoryVault, Secrets, Vault};
use serde_json::{Value, json};
use tempfile::TempDir;

use super::{
    Environment, NoPlugins, collect_protected_roots, execute, has_fuyu_marker,
    validate_delete_target,
};
use crate::{
    autostart::{Autostart, Key, Registry, value_name},
    places::{self, Located, Places},
    single::{self, Turn},
};

const TEST_SPACE: &str = "com.tixxin.fuyu-next.parting-test.";
const OTHER_SPACE: &str = "com.other.unrelated.";
const NEXT_BIN: &str = "C:/fuyu-next-test/bin/fuyu.exe";
const CODEX_BEGIN: &str = "# BEGIN fuyu next hooks";
const CODEX_END: &str = "# END fuyu next hooks";

#[derive(Clone, Default)]
struct FakeRegistry {
    run: Arc<Mutex<HashMap<String, String>>>,
    approved: Arc<Mutex<HashMap<String, Vec<u8>>>>,
}

impl FakeRegistry {
    fn set_run(&self, name: &str, value: &str) {
        self.run
            .lock()
            .unwrap()
            .insert(name.to_owned(), value.to_owned());
    }

    fn run_value(&self, name: &str) -> Option<String> {
        self.run.lock().unwrap().get(name).cloned()
    }
}

impl Registry for FakeRegistry {
    fn read_string(&self, key: Key, name: &str) -> io::Result<Option<String>> {
        assert_eq!(key, Key::Run);
        Ok(self.run.lock().unwrap().get(name).cloned())
    }

    fn read_bytes(&self, key: Key, name: &str) -> io::Result<Option<Vec<u8>>> {
        assert_eq!(key, Key::Approved);
        Ok(self.approved.lock().unwrap().get(name).cloned())
    }

    fn write_string(&self, key: Key, name: &str, value: &str) -> io::Result<()> {
        assert_eq!(key, Key::Run);
        self.run
            .lock()
            .unwrap()
            .insert(name.to_owned(), value.to_owned());
        Ok(())
    }

    fn delete(&self, key: Key, name: &str) -> io::Result<()> {
        match key {
            Key::Run => drop(self.run.lock().unwrap().remove(name)),
            Key::Approved => drop(self.approved.lock().unwrap().remove(name)),
        }
        Ok(())
    }
}

struct Sandbox {
    _root: TempDir,
    root: PathBuf,
    user_home: PathBuf,
    app_data: PathBuf,
    local_app_data: PathBuf,
    beside: PathBuf,
    exe: PathBuf,
    data: PathBuf,
}

impl Sandbox {
    fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let temp_root = std::env::temp_dir();
        assert!(
            temp.path().starts_with(&temp_root),
            "sandbox must stay inside system temp dir"
        );
        let root = temp.path().to_path_buf();
        let user_home = root.join("user-home");
        let app_data = user_home.join("AppData").join("Roaming");
        let local_app_data = user_home.join("AppData").join("Local");
        let beside = root.join("program");
        let exe = beside.join("fuyu-next.exe");
        let data = app_data.join(places::NAME);
        for folder in [&user_home, &app_data, &local_app_data, &beside, &data] {
            fs::create_dir_all(folder).unwrap();
        }
        fs::write(&exe, b"binary").unwrap();
        Self {
            _root: temp,
            root,
            user_home,
            app_data,
            local_app_data,
            beside,
            exe,
            data,
        }
    }

    fn claude_settings(&self) -> PathBuf {
        self.user_home.join(".claude").join("settings.json")
    }

    fn codex_config(&self) -> PathBuf {
        self.user_home.join(".codex").join("config.toml")
    }

    fn confine(&self) -> Confine {
        let home = self.user_home.as_os_str().to_owned();
        let confine = Confine::read(|name| (name == USER_HOME).then(|| home.clone()), true);
        assert_eq!(confine.home(), Some(self.user_home.as_path()));
        confine
    }

    fn account(&self) -> PathBuf {
        self.root.join("uninstall.log")
    }

    fn mark(&self, data: &Path) {
        fs::create_dir_all(data).unwrap();
        fs::write(data.join("bundled.json"), b"{}").unwrap();
    }

    fn part(&self, source: Source, data: &Path, vault: Option<Arc<dyn Vault>>) -> Vec<String> {
        let wait = Duration::from_millis(100);
        self.run_parting(true, (source, data.to_path_buf()), FakeRegistry::default(), Vec::new(), vault, wait).0
    }

    fn protected(&self) -> Vec<PathBuf> {
        let user = self.user_home.clone();
        let app = self.app_data.clone();
        let local = self.local_app_data.clone();
        collect_protected_roots(
            |name| match name {
                "USERPROFILE" | "HOME" => Some(OsString::from(&user)),
                USER_HOME => Some(OsString::from(&user)),
                "APPDATA" => Some(OsString::from(&app)),
                "LOCALAPPDATA" => Some(OsString::from(&local)),
                _ => None,
            },
            Some(&self.beside),
        )
    }

    fn edit_with_real_kernel(
        &self,
        action: impl FnOnce(&Kernel, &dyn Fn(&str, Value) -> Result<(), String>),
    ) {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_time()
            .build()
            .unwrap();
        let home = self.data.join("engine");
        let kernel = Kernel::new(Options {
            home: home.clone(),
            runner: Arc::new(NoPlugins),
            tells: Arc::new(|_| {}),
            locale: "en".into(),
            utc_offset_min: Box::new(|| 0),
            fallback: BTreeSet::new(),
            limits: Limits::default(),
            runtime: runtime.handle().clone(),
        });
        let root = home.join("data");
        let data_dir: DataDir = Arc::new(move |plugin: &str| root.join(plugin));
        let reach = FsPlaces::new(data_dir, silent()).confined(self.confine());
        let blobs = Blobs::new(home.join("blobs"), reach.clone());
        let fs = system::fs_within(&kernel, reach, blobs).unwrap();
        let edit_fn = |owner: &str, request: Value| {
            let request = serde_json::from_value(request).map_err(|error| error.to_string())?;
            fs.edit(owner, &request).map_err(|error| error.to_string())
        };
        action(&kernel, &edit_fn);
        runtime.block_on(kernel.close());
        drop(kernel);
        runtime.shutdown_background();
    }

    fn run_parting(
        &self,
        delete_data: bool,
        (source, data): (Source, PathBuf),
        registry: FakeRegistry,
        existing_exes: Vec<PathBuf>,
        vault: Option<Arc<dyn Vault>>,
        wait_for_main: Duration,
    ) -> (Vec<String>, Vec<String>) {
        let logs = Arc::new(Mutex::new(Vec::new()));
        let logs_sink = Arc::clone(&logs);
        let forgotten = Arc::new(Mutex::new(Vec::new()));
        let forgotten_sink = Arc::clone(&forgotten);
        let present: HashSet<String> = existing_exes
            .iter()
            .map(|p| p.to_string_lossy().to_lowercase())
            .collect();
        let exe = self.exe.clone();
        let auto = Autostart::windows_with(
            exe,
            places::NAME,
            Box::new(registry),
            Box::new(move |path| present.contains(&path.to_string_lossy().to_lowercase())),
            Box::new(|_| None),
        );
        execute(Environment {
            located: Ok(Located {
                places: Places {
                    data,
                    plugins: None,
                },
                source,
            }),
            beside: Some(self.beside.clone()),
            protected: self.protected(),
            delete_data,
            deadline: Instant::now() + Duration::from_secs(10),
            wait_for_main,
            confine: self.confine(),
            account: self.account(),
            recover_osd: false,
            password_space: TEST_SPACE.to_owned(),
            vault,
            clean_autostart: Box::new(move || auto.set(false).map(drop)),
            forget_toast: Box::new(move |id| {
                forgotten_sink.lock().unwrap().push(id.to_owned());
                Ok(())
            }),
            toast_id: places::NAME.to_owned(),
            sink: Some(Arc::new(move |line| {
                logs_sink.lock().unwrap().push(line.to_owned());
            })),
        });
        let lines = logs.lock().unwrap().clone();
        let toasts = forgotten.lock().unwrap().clone();
        (lines, toasts)
    }
}

fn sample_claude_before() -> String {
    concat!(
        "// user top-level comment in settings.json\n",
        "{\n",
        "  \"theme\": \"dark\",\n",
        "  \"permissions\": {\n",
        "    \"allow\": [\"Read\"]\n",
        "  },\n",
        "  \"hooks\": {\n",
        "    \"SessionStart\": [\n",
        "      {\n",
        "        \"hooks\": [\n",
        "          {\n",
        "            \"type\": \"command\",\n",
        "            \"command\": \"\\\"C:/Users/demo/.fuyu/fuyu-agent-status.cmd\\\" claude\",\n",
        "            \"timeout\": 10\n",
        "          }\n",
        "        ]\n",
        "      }\n",
        "    ],\n",
        "    \"PreToolUse\": [\n",
        "      {\n",
        "        \"matcher\": \"Bash\",\n",
        "        \"hooks\": [\n",
        "          {\n",
        "            \"type\": \"command\",\n",
        "            \"command\": \"echo user-pre-hook\",\n",
        "            \"timeout\": 5\n",
        "          }\n",
        "        ]\n",
        "      }\n",
        "    ],\n",
        "    \"Stop\": [\n",
        "      {\n",
        "        \"hooks\": [\n",
        "          {\n",
        "            \"type\": \"command\",\n",
        "            \"command\": \"echo user-stop-hook\",\n",
        "            \"timeout\": 5\n",
        "          }\n",
        "        ]\n",
        "      },\n",
        "      {\n",
        "        \"hooks\": [\n",
        "          {\n",
        "            \"type\": \"command\",\n",
        "            \"command\": \"\\\"C:/Users/demo/.fuyu/fuyu-agent-stop.cmd\\\" claude\",\n",
        "            \"timeout\": 10\n",
        "          }\n",
        "        ]\n",
        "      }\n",
        "    ]\n",
        "  }\n",
        "}\n"
    )
    .to_owned()
}

fn sample_claude_installed() -> (String, Vec<Value>) {
    let content = format!(
        concat!(
            "// user top-level comment in settings.json\n",
            "{{\n",
            "  \"theme\": \"dark\",\n",
            "  \"permissions\": {{\n",
            "    \"allow\": [\"Read\"]\n",
            "  }},\n",
            "  \"hooks\": {{\n",
            "    \"SessionStart\": [\n",
            "      {{\n",
            "        \"hooks\": [\n",
            "          {{\n",
            "            \"type\": \"command\",\n",
            "            \"command\": \"\\\"{NEXT_BIN}\\\" relay status claudeCode\",\n",
            "            \"timeout\": 10,\n",
            "            \"async\": true\n",
            "          }}\n",
            "        ]\n",
            "      }}\n",
            "    ],\n",
            "    \"PreToolUse\": [\n",
            "      {{\n",
            "        \"matcher\": \"Bash\",\n",
            "        \"hooks\": [\n",
            "          {{\n",
            "            \"type\": \"command\",\n",
            "            \"command\": \"echo user-pre-hook\",\n",
            "            \"timeout\": 5\n",
            "          }}\n",
            "        ]\n",
            "      }},\n",
            "      {{\n",
            "        \"matcher\": \"*\",\n",
            "        \"hooks\": [\n",
            "          {{\n",
            "            \"type\": \"command\",\n",
            "            \"command\": \"\\\"{NEXT_BIN}\\\" relay status claudeCode\",\n",
            "            \"timeout\": 10\n",
            "          }}\n",
            "        ]\n",
            "      }}\n",
            "    ],\n",
            "    \"Stop\": [\n",
            "      {{\n",
            "        \"hooks\": [\n",
            "          {{\n",
            "            \"type\": \"command\",\n",
            "            \"command\": \"echo user-stop-hook\",\n",
            "            \"timeout\": 5\n",
            "          }}\n",
            "        ]\n",
            "      }},\n",
            "      {{\n",
            "        \"hooks\": [\n",
            "          {{\n",
            "            \"type\": \"command\",\n",
            "            \"command\": \"\\\"{NEXT_BIN}\\\" relay status claudeCode\",\n",
            "            \"timeout\": 10\n",
            "          }}\n",
            "        ]\n",
            "      }}\n",
            "    ]\n",
            "  }}\n",
            "}}\n"
        ),
        NEXT_BIN = NEXT_BIN
    );
    let old_start = json!({
        "hooks": [{
            "type": "command",
            "command": "\"C:/Users/demo/.fuyu/fuyu-agent-status.cmd\" claude",
            "timeout": 10
        }]
    });
    let old_stop = json!({
        "hooks": [{
            "type": "command",
            "command": "\"C:/Users/demo/.fuyu/fuyu-agent-stop.cmd\" claude",
            "timeout": 10
        }]
    });
    let steps = vec![
        json!({ "cut-items": { "under": ["hooks"], "words": NEXT_BIN } }),
        json!({ "put-item": { "under": ["hooks", "SessionStart"], "item": old_start } }),
        json!({ "put-item": { "under": ["hooks", "Stop"], "item": old_stop } }),
    ];
    (content, steps)
}

fn old_codex_block() -> &'static str {
    concat!(
        "# BEGIN Fuyu Agent Status Hooks\n",
        "[[hooks.SessionStart]]\n",
        "\n",
        "[[hooks.SessionStart.hooks]]\n",
        "type = \"command\"\n",
        "command = \"C:/Users/demo/.fuyu/fuyu-agent-codex.cmd\"\n",
        "timeout = 10\n",
        "# END Fuyu Agent Status Hooks\n"
    )
}

fn sample_codex_before() -> String {
    format!(
        concat!(
            "# user codex header comment\n",
            "model = \"gpt-5\"\n",
            "\n",
            "# user custom stop hook\n",
            "[[hooks.Stop]]\n",
            "\n",
            "[[hooks.Stop.hooks]]\n",
            "type = \"command\"\n",
            "command = \"echo user-codex-stop\"\n",
            "timeout = 5\n",
            "\n",
            "{}"
        ),
        old_codex_block()
    )
}

fn sample_codex_installed() -> (String, Vec<Value>) {
    let content = format!(
        concat!(
            "# user codex header comment\n",
            "model = \"gpt-5\"\n",
            "\n",
            "# user custom stop hook\n",
            "[[hooks.Stop]]\n",
            "\n",
            "[[hooks.Stop.hooks]]\n",
            "type = \"command\"\n",
            "command = \"echo user-codex-stop\"\n",
            "timeout = 5\n",
            "\n",
            "{begin}\n",
            "[[hooks.SessionStart]]\n",
            "\n",
            "[[hooks.SessionStart.hooks]]\n",
            "type = \"command\"\n",
            "command = \"\\\"{bin}\\\" relay status codex\"\n",
            "command_windows = \"\\\"{bin}\\\" relay status codex\"\n",
            "timeout = 15\n",
            "async = true\n",
            "{end}\n"
        ),
        begin = CODEX_BEGIN,
        end = CODEX_END,
        bin = NEXT_BIN
    );
    let steps = vec![
        json!({ "cut-block": { "begin": CODEX_BEGIN, "end": CODEX_END } }),
        json!({ "put-text": { "text": old_codex_block() } }),
    ];
    (content, steps)
}

fn make_dir_link(target: &Path, link: &Path) {
    #[cfg(windows)]
    {
        let status = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(link)
            .arg(target)
            .output()
            .unwrap();
        assert!(
            status.status.success(),
            "mklink /J failed: {}",
            String::from_utf8_lossy(&status.stderr)
        );
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(target, link).unwrap();
    }
}

#[test]
fn restores_claude_and_codex_hooks_with_takeover_and_second_run_is_noop() {
    let box_env = Sandbox::new();
    let claude_path = box_env.claude_settings();
    let codex_path = box_env.codex_config();
    let temp_file = box_env.user_home.join("ephemeral.txt");
    fs::create_dir_all(claude_path.parent().unwrap()).unwrap();
    fs::create_dir_all(codex_path.parent().unwrap()).unwrap();

    let claude_before = sample_claude_before();
    let codex_before = sample_codex_before();
    fs::write(&claude_path, &claude_before).unwrap();
    fs::write(&codex_path, &codex_before).unwrap();

    let (claude_after, claude_undo) = sample_claude_installed();
    let (codex_after, codex_undo) = sample_codex_installed();

    box_env.edit_with_real_kernel(|_kernel, edit| {
        edit(
            "@test/claude",
            json!({
                "path": to_slash(&claude_path),
                "content": claude_after,
                "undo": claude_undo,
                "lasts": "until-off"
            }),
        )
        .unwrap();
        edit(
            "@test/codex",
            json!({
                "path": to_slash(&codex_path),
                "content": codex_after,
                "undo": codex_undo,
                "lasts": "until-off"
            }),
        )
        .unwrap();
        edit(
            "@test/ephemeral",
            json!({
                "path": to_slash(&temp_file),
                "content": "# BEGIN temp\nhello\n# END temp\n",
                "undo": [{ "cut-block": { "begin": "# BEGIN temp", "end": "# END temp" } }],
                "lasts": "until-stopped"
            }),
        )
        .unwrap();
    });

    assert!(!temp_file.exists(), "UntilStopped edit is undone on normal close");
    assert!(fs::read_to_string(&claude_path).unwrap().contains(NEXT_BIN));
    assert!(fs::read_to_string(&codex_path).unwrap().contains(CODEX_BEGIN));

    let vault = Arc::new(MemoryVault::new(4096, true));
    let secrets = Secrets::new(
        vault.clone(),
        &box_env.data.join("engine"),
        TEST_SPACE,
        silent(),
    );
    secrets.set("fuyu", "proxy", "s3cr3t").unwrap();
    secrets.set("@test/claude", "api-key", "k-123").unwrap();

    let reg = FakeRegistry::default();
    let run_key = value_name(places::NAME);
    reg.set_run(
        &run_key,
        &format!("\"{}\" --autostart", box_env.exe.display()),
    );

    let (_logs, toasts) = box_env.run_parting(
        false,
        (Source::AppData, box_env.data.clone()),
        reg.clone(),
        vec![box_env.exe.clone()],
        Some(vault.clone()),
        Duration::from_millis(200),
    );

    assert_eq!(fs::read_to_string(&claude_path).unwrap(), claude_before);
    assert_eq!(fs::read_to_string(&codex_path).unwrap(), codex_before);
    assert_eq!(reg.run_value(&run_key), None);
    assert_eq!(toasts, vec![places::NAME.to_owned()]);
    assert!(box_env.data.is_dir(), "keep-data leaves data folder");
    assert_eq!(secrets.get("fuyu", None, "proxy").unwrap(), "s3cr3t");
    assert_eq!(secrets.get("@test/claude", None, "api-key").unwrap(), "k-123");

    let check_rt = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .unwrap();
    let check_kernel = Kernel::new(Options {
        home: box_env.data.join("engine"),
        runner: Arc::new(NoPlugins),
        tells: Arc::new(|_| {}),
        locale: "en".into(),
        utc_offset_min: Box::new(|| 0),
        fallback: BTreeSet::new(),
        limits: Limits::default(),
        runtime: check_rt.handle().clone(),
    });
    assert!(check_kernel.ledger().is_whole());
    assert_eq!(check_kernel.ledger().left(), 0);
    drop((check_kernel, check_rt));

    box_env.run_parting(
        false,
        (Source::AppData, box_env.data.clone()),
        reg,
        vec![box_env.exe.clone()],
        Some(vault),
        Duration::from_millis(200),
    );
    assert_eq!(fs::read_to_string(&claude_path).unwrap(), claude_before);
    assert_eq!(fs::read_to_string(&codex_path).unwrap(), codex_before);
}

#[test]
fn preserves_mid_flight_user_edits_when_putting_hooks_back() {
    let box_env = Sandbox::new();
    let claude_path = box_env.claude_settings();
    let codex_path = box_env.codex_config();
    fs::create_dir_all(claude_path.parent().unwrap()).unwrap();
    fs::create_dir_all(codex_path.parent().unwrap()).unwrap();

    fs::write(&claude_path, sample_claude_before()).unwrap();
    fs::write(&codex_path, sample_codex_before()).unwrap();

    let (claude_after, claude_undo) = sample_claude_installed();
    let (codex_after, codex_undo) = sample_codex_installed();

    box_env.edit_with_real_kernel(|_kernel, edit| {
        edit(
            "@test/claude",
            json!({
                "path": to_slash(&claude_path),
                "content": claude_after,
                "undo": claude_undo,
                "lasts": "until-off"
            }),
        )
        .unwrap();
        edit(
            "@test/codex",
            json!({
                "path": to_slash(&codex_path),
                "content": codex_after,
                "undo": codex_undo,
                "lasts": "until-off"
            }),
        )
        .unwrap();
    });

    let user_edited_claude = fs::read_to_string(&claude_path)
        .unwrap()
        .replace(
            "\"theme\": \"dark\",",
            "\"theme\": \"light\",\n  // user added model while Fuyu was installed\n  \"model\": \"claude-opus-4-7\",",
        )
        .replace(
            "\"echo user-pre-hook\"",
            "\"echo user-pre-hook-updated\"",
        );
    fs::write(&claude_path, &user_edited_claude).unwrap();

    let user_edited_codex = format!(
        "{}\n# user added trailing table\n[shell_environment_policy]\ninherit = \"core\"\n",
        fs::read_to_string(&codex_path)
            .unwrap()
            .replace("model = \"gpt-5\"", "model = \"gpt-5.3-codex\"")
    );
    fs::write(&codex_path, &user_edited_codex).unwrap();

    box_env.run_parting(
        false,
        (Source::AppData, box_env.data.clone()),
        FakeRegistry::default(),
        Vec::new(),
        None,
        Duration::from_millis(200),
    );

    let final_claude = fs::read_to_string(&claude_path).unwrap();
    assert!(!final_claude.contains(NEXT_BIN));
    assert!(final_claude.contains("// user top-level comment in settings.json"));
    assert!(final_claude.contains("// user added model while Fuyu was installed"));
    assert!(final_claude.contains("\"theme\": \"light\""));
    assert!(final_claude.contains("\"model\": \"claude-opus-4-7\""));
    assert!(final_claude.contains("\"echo user-pre-hook-updated\""));
    assert!(final_claude.contains("\"echo user-stop-hook\""));
    assert!(final_claude.contains("fuyu-agent-status.cmd"));
    assert!(final_claude.contains("fuyu-agent-stop.cmd"));

    let final_codex = fs::read_to_string(&codex_path).unwrap();
    assert!(!final_codex.contains(CODEX_BEGIN));
    assert!(!final_codex.contains(CODEX_END));
    assert!(!final_codex.contains("relay status codex"));
    assert!(final_codex.contains("# user codex header comment"));
    assert!(final_codex.contains("model = \"gpt-5.3-codex\""));
    assert!(final_codex.contains("echo user-codex-stop"));
    assert!(final_codex.contains("# user added trailing table"));
    assert!(final_codex.contains("inherit = \"core\""));
    assert!(final_codex.contains("# BEGIN Fuyu Agent Status Hooks"));
    assert!(final_codex.contains("fuyu-agent-codex.cmd"));
}

#[test]
fn damaged_ledger_even_with_valid_last_leaves_user_files_and_keeps_ledger() {
    let box_env = Sandbox::new();
    let claude_path = box_env.claude_settings();
    let codex_path = box_env.codex_config();
    fs::create_dir_all(claude_path.parent().unwrap()).unwrap();
    fs::create_dir_all(codex_path.parent().unwrap()).unwrap();

    fs::write(&claude_path, sample_claude_before()).unwrap();
    fs::write(&codex_path, sample_codex_before()).unwrap();

    let (claude_after, claude_undo) = sample_claude_installed();
    let (codex_after, codex_undo) = sample_codex_installed();

    box_env.edit_with_real_kernel(|_kernel, edit| {
        edit(
            "@test/claude",
            json!({
                "path": to_slash(&claude_path),
                "content": claude_after,
                "undo": claude_undo,
                "lasts": "until-off"
            }),
        )
        .unwrap();
    });
    box_env.edit_with_real_kernel(|_kernel, edit| {
        edit(
            "@test/codex",
            json!({
                "path": to_slash(&codex_path),
                "content": codex_after,
                "undo": codex_undo,
                "lasts": "until-off"
            }),
        )
        .unwrap();
    });

    let engine = box_env.data.join("engine");
    assert!(engine.join("undo.last.json").is_file());
    fs::write(engine.join("undo.json"), b"{damaged ledger json").unwrap();
    fs::write(box_env.data.join("crashes.json"), b"{}").unwrap();
    fs::write(engine.join("settings.json"), b"{}").unwrap();

    let claude_snapshot = fs::read_to_string(&claude_path).unwrap();
    let codex_snapshot = fs::read_to_string(&codex_path).unwrap();

    let (logs, _) = box_env.run_parting(
        true,
        (Source::AppData, box_env.data.clone()),
        FakeRegistry::default(),
        Vec::new(),
        None,
        Duration::from_millis(200),
    );

    assert_eq!(fs::read_to_string(&claude_path).unwrap(), claude_snapshot);
    assert_eq!(fs::read_to_string(&codex_path).unwrap(), codex_snapshot);
    assert!(logs.iter().any(|line| line.contains("not read whole")));
    assert!(!box_env.data.join("crashes.json").exists());
    assert!(!engine.join("settings.json").exists());
    assert!(engine.join("undo.last.json").is_file());
    let has_broken_copy = fs::read_dir(&engine)
        .unwrap()
        .flatten()
        .any(|entry| entry.file_name().to_string_lossy().starts_with("undo.broken-"));
    assert!(has_broken_copy);
}

#[test]
fn partial_undo_failure_restores_others_and_preserves_unsettled_ledger() {
    let box_env = Sandbox::new();
    let claude_path = box_env.claude_settings();
    let codex_path = box_env.codex_config();
    fs::create_dir_all(claude_path.parent().unwrap()).unwrap();
    fs::create_dir_all(codex_path.parent().unwrap()).unwrap();

    let claude_before = sample_claude_before();
    fs::write(&claude_path, &claude_before).unwrap();
    fs::write(&codex_path, sample_codex_before()).unwrap();

    let (claude_after, claude_undo) = sample_claude_installed();
    let (codex_after, codex_undo) = sample_codex_installed();

    box_env.edit_with_real_kernel(|kernel, edit| {
        edit(
            "@test/claude",
            json!({
                "path": to_slash(&claude_path),
                "content": claude_after,
                "undo": claude_undo,
                "lasts": "until-off"
            }),
        )
        .unwrap();
        edit(
            "@test/codex",
            json!({
                "path": to_slash(&codex_path),
                "content": codex_after,
                "undo": codex_undo,
                "lasts": "until-off"
            }),
        )
        .unwrap();
        kernel
            .ledger()
            .owe("@test/other", "unregistered-system", "mystery", true, json!({}))
            .unwrap();
    });

    let broken_codex = fs::read_to_string(&codex_path)
        .unwrap()
        .replace(CODEX_END, "# missing closing marker");
    fs::write(&codex_path, &broken_codex).unwrap();
    write_all(&box_env.data, &["crashes.json", "bin/fuyu.exe", "relay.json"]);

    box_env.run_parting(
        true,
        (Source::AppData, box_env.data.clone()),
        FakeRegistry::default(),
        Vec::new(),
        None,
        Duration::from_millis(200),
    );

    assert_eq!(fs::read_to_string(&claude_path).unwrap(), claude_before);
    assert_eq!(fs::read_to_string(&codex_path).unwrap(), broken_codex);
    assert!(!box_env.data.join("crashes.json").exists());
    let undo_path = box_env.data.join("engine").join("undo.json");
    assert!(undo_path.is_file());
    let left_text = fs::read_to_string(&undo_path).unwrap();
    assert!(!left_text.contains("@test/claude"));
    assert!(left_text.contains("@test/codex"));
    assert!(left_text.contains("unregistered-system"));
    assert!(box_env.data.join("bin").join("fuyu.exe").is_file(), "a hook that stays still calls it");
    assert!(box_env.data.join("relay.json").is_file());
}

#[test]
fn running_main_process_quits_when_cooperative_and_never_hangs_when_stuck() {
    let box_env = Sandbox::new();
    let claude_path = box_env.claude_settings();
    fs::create_dir_all(claude_path.parent().unwrap()).unwrap();
    let claude_before = sample_claude_before();
    fs::write(&claude_path, &claude_before).unwrap();
    let (claude_after, claude_undo) = sample_claude_installed();

    box_env.edit_with_real_kernel(|_kernel, edit| {
        edit(
            "@test/claude",
            json!({
                "path": to_slash(&claude_path),
                "content": claude_after.clone(),
                "undo": claude_undo.clone(),
                "lasts": "until-off"
            }),
        )
        .unwrap();
    });

    let places = Places {
        data: box_env.data.clone(),
        plugins: None,
    };
    let held = match single::take_turn(&places, None, Duration::ZERO).unwrap() {
        Turn::Mine(file) => Arc::new(Mutex::new(Some(file))),
        other => panic!("expected lock: {other:?}"),
    };
    let (quit_tx, quit_rx) = mpsc::channel();
    let held_for_door = Arc::clone(&held);
    let shut = single::answer_the_door(
        &places,
        Arc::new(move |asks| {
            if asks.quit {
                let _ = quit_tx.send(());
                let held = Arc::clone(&held_for_door);
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_millis(60));
                    drop(held.lock().unwrap().take());
                });
            }
        }),
    )
    .unwrap();

    box_env.run_parting(
        false,
        (Source::AppData, box_env.data.clone()),
        FakeRegistry::default(),
        Vec::new(),
        None,
        Duration::from_secs(3),
    );
    shut();
    assert!(quit_rx.try_recv().is_ok());
    assert_eq!(fs::read_to_string(&claude_path).unwrap(), claude_before);

    box_env.edit_with_real_kernel(|_kernel, edit| {
        edit(
            "@test/claude",
            json!({
                "path": to_slash(&claude_path),
                "content": claude_after,
                "undo": claude_undo,
                "lasts": "until-off"
            }),
        )
        .unwrap();
    });

    let stuck_lock = match single::take_turn(&places, None, Duration::ZERO).unwrap() {
        Turn::Mine(file) => file,
        other => panic!("expected lock: {other:?}"),
    };
    let started = Instant::now();
    let (logs, _) = box_env.run_parting(
        false,
        (Source::AppData, box_env.data.clone()),
        FakeRegistry::default(),
        Vec::new(),
        None,
        Duration::from_millis(200),
    );
    assert!(started.elapsed() < Duration::from_secs(3));
    assert!(logs.iter().any(|line| line.contains("continuing cleanup")));
    assert_eq!(fs::read_to_string(&claude_path).unwrap(), claude_before);
    drop(stuck_lock);
}

#[test]
fn delete_data_purges_only_our_secrets_protects_other_autostart_and_removes_data_dir() {
    let box_env = Sandbox::new();
    let engine = box_env.data.join("engine");
    fs::create_dir_all(&engine).unwrap();
    fs::write(engine.join("settings.json"), b"{}").unwrap();
    box_env.mark(&box_env.data);

    let vault = Arc::new(MemoryVault::new(4096, true));
    let ours = Secrets::new(vault.clone(), &engine, TEST_SPACE, silent());
    let foreign = Secrets::new(vault.clone(), &box_env.root, OTHER_SPACE, silent());
    ours.set("fuyu", "proxy", "pw1").unwrap();
    ours.set("@test/extra", "token", "tok-99").unwrap();
    foreign.set("@other/plugin", "token", "keep-foreign").unwrap();

    let other_exe = box_env.root.join("other-install").join("fuyu-next.exe");
    fs::create_dir_all(other_exe.parent().unwrap()).unwrap();
    fs::write(&other_exe, b"other").unwrap();

    let reg = FakeRegistry::default();
    let run_key = value_name(places::NAME);
    let other_cmd = format!("\"{}\" --autostart", other_exe.display());
    reg.set_run(&run_key, &other_cmd);

    box_env.run_parting(
        true,
        (Source::AppData, box_env.data.clone()),
        reg.clone(),
        vec![box_env.exe.clone(), other_exe],
        Some(vault.clone()),
        Duration::from_millis(200),
    );

    assert!(!box_env.data.exists());
    assert_eq!(reg.run_value(&run_key).as_deref(), Some(other_cmd.as_str()));
    assert!(ours.get("fuyu", None, "proxy").is_err());
    assert!(ours.get("@test/extra", None, "token").is_err());
    assert_eq!(
        foreign.get("@other/plugin", None, "token").unwrap(),
        "keep-foreign"
    );
}

#[test]
fn rejects_dangerous_portable_and_unmarked_paths_on_delete_data() {
    let box_env = Sandbox::new();
    let protected = box_env.protected();

    let drive_root = if cfg!(windows) {
        PathBuf::from(r"C:\")
    } else {
        PathBuf::from("/")
    };
    assert!(
        validate_delete_target(
            &drive_root,
            Source::Asked,
            Some(&box_env.beside),
            &protected,
            true
        )
        .is_err()
    );
    assert!(
        validate_delete_target(
            Path::new("relative/fuyu"),
            Source::Asked,
            Some(&box_env.beside),
            &protected,
            true
        )
        .is_err()
    );
    assert!(
        validate_delete_target(
            &box_env.data.join("sub").join(".."),
            Source::Asked,
            Some(&box_env.beside),
            &protected,
            true
        )
        .is_err()
    );

    for dangerous in [
        &box_env.root,
        &box_env.user_home,
        &box_env.app_data,
        &box_env.local_app_data,
        &box_env.beside,
    ] {
        assert!(
            validate_delete_target(
                dangerous,
                Source::Asked,
                Some(&box_env.beside),
                &protected,
                true
            )
            .is_err(),
            "must reject {}",
            dangerous.display()
        );
    }

    box_env.mark(&box_env.user_home);
    fs::create_dir_all(box_env.user_home.join("engine")).unwrap();
    fs::write(box_env.user_home.join("engine").join("settings.json"), b"{}").unwrap();
    fs::write(box_env.user_home.join("keep-home.txt"), b"mine").unwrap();
    box_env.run_parting(
        true,
        (Source::Asked, box_env.user_home.clone()),
        FakeRegistry::default(),
        Vec::new(),
        None,
        Duration::from_millis(100),
    );
    assert_eq!(
        fs::read_to_string(box_env.user_home.join("keep-home.txt")).unwrap(),
        "mine"
    );

    let unmarked = box_env.root.join("unmarked-docs");
    fs::create_dir_all(unmarked.join("engine")).unwrap();
    fs::write(unmarked.join("engine").join("shader.hlsl"), b"code").unwrap();
    fs::write(unmarked.join("notes.md"), b"precious").unwrap();
    assert!(!has_fuyu_marker(&unmarked));
    box_env.run_parting(
        true,
        (Source::Asked, unmarked.clone()),
        FakeRegistry::default(),
        Vec::new(),
        None,
        Duration::from_millis(100),
    );
    assert_eq!(
        fs::read_to_string(unmarked.join("notes.md")).unwrap(),
        "precious"
    );
    assert_eq!(
        fs::read_to_string(unmarked.join("engine").join("shader.hlsl")).unwrap(),
        "code"
    );

    let portable_data = box_env.beside.join("data");
    box_env.mark(&portable_data);
    fs::create_dir_all(portable_data.join("engine")).unwrap();
    fs::write(portable_data.join("engine").join("settings.json"), b"{}").unwrap();
    fs::write(box_env.beside.join(PORTABLE), b"portable").unwrap();
    let vault = Arc::new(MemoryVault::new(4096, true));
    let secrets = Secrets::new(vault.clone(), &portable_data.join("engine"), TEST_SPACE, silent());
    secrets.set("fuyu", "proxy", "keep-portable").unwrap();

    box_env.run_parting(
        true,
        (Source::Portable, portable_data.clone()),
        FakeRegistry::default(),
        Vec::new(),
        Some(vault),
        Duration::from_millis(100),
    );
    assert!(portable_data.join("engine").join("settings.json").is_file());
    assert_eq!(secrets.get("fuyu", None, "proxy").unwrap(), "keep-portable");
}

#[test]
fn never_follows_directory_links_inside_or_at_data_root() {
    let box_env = Sandbox::new();
    let outside = box_env.root.join("outside-user-folder");
    fs::create_dir_all(&outside).unwrap();
    fs::write(outside.join("precious.txt"), b"do not touch").unwrap();
    let is_safe = || fs::read_to_string(outside.join("precious.txt")).unwrap() == "do not touch";

    let ours = box_env.data.join("engine").join("data");
    fs::create_dir_all(&ours).unwrap();
    box_env.mark(&box_env.data);
    make_dir_link(&outside, &ours.join("linked-folder"));
    box_env.part(Source::AppData, &box_env.data, None);
    assert!(!box_env.data.exists());
    assert!(is_safe());

    box_env.mark(&box_env.data);
    make_dir_link(&outside, &box_env.data.join("engine"));
    make_dir_link(&outside, &box_env.data.join("theirs"));
    fs::write(outside.join("settings.json"), b"mine").unwrap();
    box_env.part(Source::AppData, &box_env.data, None);
    assert!(!box_env.data.join("bundled.json").exists());
    assert!(box_env.data.join("theirs").exists() && outside.join("settings.json").exists());
    assert!(is_safe());

    let real_target = box_env.root.join("real-target");
    box_env.mark(&real_target);
    let linked_data = box_env.root.join("linked-data-root");
    make_dir_link(&real_target, &linked_data);
    box_env.part(Source::Asked, &linked_data, None);
    assert!(real_target.join("bundled.json").is_file());
}

fn write_all(folder: &Path, names: &[&str]) {
    for name in names {
        let path = folder.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, b"{}").unwrap();
    }
}

const WHAT_A_LONG_RUN_LEAVES: &[&str] = &[
    "bin/fuyu.exe",
    "bin/fuyu.old",
    "runtime/.fuyu-node-active.json",
    "runtime/.fuyu-page.lock",
    "runtime/node-v26.15.1-win-x64/node.exe",
    "runtime/fuyu-page-v0.1.0-win-x64/fuyu-page.exe",
    "bundled.json",
    "bundled.tmp",
    "moved.json",
    "moving.json",
    "backups/seen.json",
    "backups/wanted.json",
    "backups/contents/ab/abcd",
    "backups/20270115T080000123Z-0.5.0/manifest.json",
    "crashes.json",
    "crashes.json.bak",
    "relay.json",
    "relay.json.tmp",
    "relay-pending.json",
    ".fuyu-12-34-0.tmp",
    "logs/fuyu.log",
    "logs/fuyu.old.log",
    "pictures/fuyu.png",
    "engine/roster.json",
    "engine/roster.last.json",
    "engine/keys.json",
    "engine/hunt.json",
    "engine/undo.last.json",
    "engine/settings.json",
    "engine/settings.before-12.json",
    "engine/board.json",
    "engine/timers.json",
    "engine/timers.json.bak",
    "engine/plugin-secrets.json",
    "engine/.settings.json.a1b2",
    "engine/packages/@a/one/plugin.toml",
    "engine/kept/@a/one/state.json",
    "engine/data/@a/one/notes.db",
    "engine/data/native-osd-state.json",
    "engine/trail/1.jsonl",
    "engine/tapes/@a/one.tape",
    "engine/snapshots/@a/one/1/state.json",
    "engine/blobs/1.bin",
    "engine/clipboard/1.bin",
    "engine/trash/x/plugin.wasm",
    "engine/logs/@a/one.log",
];

#[test]
fn everything_a_long_run_leaves_goes_and_is_written_down_first() {
    let box_env = Sandbox::new();
    write_all(&box_env.data, WHAT_A_LONG_RUN_LEAVES);
    fs::remove_file(box_env.data.join("engine").join("undo.last.json")).unwrap();
    let (_, ack) = crate::chime::lookup("ack").unwrap();
    fs::create_dir_all(box_env.data.join("sounds")).unwrap();
    fs::write(box_env.data.join("sounds").join("ack.wav"), ack).unwrap();

    let logs = box_env.part(Source::AppData, &box_env.data, None);
    assert!(!box_env.data.exists(), "{logs:#?}");
    let account = fs::read_to_string(box_env.account()).unwrap();
    for name in ["bundled.json", "relay-pending.json", "packages (1 files", "ack.wav", "fuyu.png"] {
        assert!(account.contains(name), "{name}: {account}");
    }
    assert!(!account.contains("could not delete"), "{account}");
}

#[test]
fn everything_a_long_run_leaves_is_backed_up_or_left_out_on_purpose() {
    let left_out = |name: &str| {
        let tops = ["backups/", "bin/", "runtime/", "logs/", "pictures/", "crashes.", "moved.", "moving.", "relay.", "relay-pending.", ".fuyu-"];
        let inside = ["undo.", "plugin-secrets.", "blobs/", "trash/", "logs/", "data/native-osd-state."];
        let is_inside = name.strip_prefix("engine/").is_some_and(|name| inside.iter().any(|start| name.starts_with(start)));
        is_inside || tops.iter().any(|start| name.starts_with(start))
    };
    for name in WHAT_A_LONG_RUN_LEAVES {
        assert_ne!(app_market::backup::takes(name), left_out(name), "{name}");
    }
}

#[test]
fn files_of_the_user_in_a_folder_they_chose_stay() {
    let box_env = Sandbox::new();
    let chosen = box_env.root.join("chosen");
    write_all(&chosen, WHAT_A_LONG_RUN_LEAVES);
    fs::remove_file(chosen.join("engine").join("undo.last.json")).unwrap();
    let theirs = [
        "photos/a.jpg",
        "readme.txt",
        "settings.json",
        "relay.txt",
        "engine/mine.txt",
        "engine/src/main.rs",
        "logs/other.log",
        "bin/tool.exe",
        "runtime/mine/tool.exe",
        "sounds/mine.wav",
        "sounds/start.wav",
        "pictures/cat.png",
        "backups/holiday.zip",
        "backups/pre-update-0.4.2-1/manifest.json",
    ];
    write_all(&chosen, &theirs);

    for source in [Source::Pointed, Source::Asked, Source::AppData] {
        box_env.mark(&chosen);
        box_env.part(source, &chosen, None);
        for name in theirs {
            assert_eq!(fs::read_to_string(chosen.join(name)).unwrap(), "{}", "{name}");
        }
    }
    for name in WHAT_A_LONG_RUN_LEAVES {
        assert!(!chosen.join(name).exists(), "{name}");
    }
    let account = fs::read_to_string(box_env.account()).unwrap();
    assert!(!account.contains("photos") && !account.contains("cat.png"), "{account}");
}

#[test]
fn passwords_and_data_stay_together_when_the_folder_may_not_be_deleted() {
    let box_env = Sandbox::new();
    let vault = Arc::new(MemoryVault::new(4096, true));
    let stays = |data: &Path, said: &str| {
        let secrets = Secrets::new(vault.clone(), &data.join("engine"), TEST_SPACE, silent());
        secrets.set("fuyu", "proxy", "pw").unwrap();
        let logs = box_env.part(Source::Pointed, data, Some(vault.clone()));
        assert!(logs.iter().any(|line| line.contains(said)), "{said}: {logs:#?}");
        assert_eq!(secrets.get("fuyu", None, "proxy").unwrap(), "pw");
        assert!(data.join("bundled.json").is_file() && data.join("engine").is_dir());
    };

    box_env.mark(&box_env.user_home);
    stays(&box_env.user_home, "protected");

    let running = box_env.root.join("running");
    box_env.mark(&running);
    let places = Places { data: running.clone(), plugins: None };
    let held = single::take_turn(&places, None, Duration::ZERO).unwrap();
    assert!(matches!(held, Turn::Mine(_)));
    stays(&running, "still running");
    drop(held);

    let shared = box_env.root.join("shared");
    box_env.mark(&shared);
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64;
    let signed = json!({ "computer": "another-computer", "pid": 1, "at": now }).to_string();
    fs::write(shared.join("fuyu.lock"), signed).unwrap();
    stays(&shared, "another computer");

    let unlisted = box_env.root.join("unlisted");
    box_env.mark(&unlisted);
    fs::create_dir_all(box_env.account()).unwrap();
    stays(&unlisted, "could not be written");
}
