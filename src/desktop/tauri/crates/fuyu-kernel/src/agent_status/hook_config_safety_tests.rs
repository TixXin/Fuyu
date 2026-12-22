use std::{
    fs,
    path::{Path, PathBuf},
};

use serde_json::{json, Value};

use super::codex_hooks::install_codex_status_hooks;
use super::harness::{self, HookEnv};
use super::hooks_state::HookInstallState;
use super::{AGENT_RUNNING_SCRIPT_FILE_NAME, AGENT_STATUS_SCRIPT_FILE_NAME};

const JSON_CONFIGS: [(&str, &str); 9] = [
    ("workbuddy", ".workbuddy/settings.json"),
    ("qoder", ".qoder/settings.json"),
    ("codebuddy", ".codebuddy/settings.json"),
    ("qwen", ".qwen/settings.json"),
    ("trae", ".trae/hooks.json"),
    ("traeCn", ".trae-cn/hooks.json"),
    ("zcode", ".zcode/cli/config.json"),
    ("droid", ".factory/settings.json"),
    ("cursor", ".cursor/hooks.json"),
];

fn temp_home(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fuyu-hook-config-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn with_env<T>(home: &Path, run: impl FnOnce(&HookEnv) -> T) -> T {
    let app = home.join(".fuyu");
    fs::create_dir_all(&app).unwrap();
    let running = app.join(AGENT_RUNNING_SCRIPT_FILE_NAME);
    let status = app.join(AGENT_STATUS_SCRIPT_FILE_NAME);
    run(&HookEnv { home_dir: home, running_script: &running, status_script: &status })
}

fn hooks_of(id: &str) -> &'static harness::Hooks {
    harness::with_hooks().find(|(known, _)| *known == id).unwrap().1
}

fn utf16(text: &str) -> Vec<u8> {
    [0xff, 0xfe].into_iter().chain(text.encode_utf16().flat_map(u16::to_le_bytes)).collect()
}

fn write_config(home: &Path, file: &str, bytes: &[u8]) -> PathBuf {
    let path = home.join(file);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, bytes).unwrap();
    path
}

#[test]
fn installing_leaves_a_config_it_cannot_decode_alone() {
    let home = temp_home("undecodable");
    let gbk = b"{\"note\":\"\xd6\xd0\xce\xc4\"}".to_vec();
    with_env(&home, |env| {
        for bytes in [gbk, utf16("{\"note\":\"mine\"}")] {
            for (id, file) in JSON_CONFIGS {
                let path = write_config(&home, file, &bytes);
                assert!((hooks_of(id).install)(env).is_err(), "{id}");
                assert_eq!(fs::read(&path).unwrap(), bytes, "{id}");
            }
            let path = write_config(&home, "claude/settings.json", &bytes);
            let install = || super::claude_hooks::install_claude_code_status_hooks(&path, env.running_script, env.status_script, None, false);
            assert!(install().is_err());
            assert_eq!(fs::read(&path).unwrap(), bytes);

            let path = write_config(&home, "codex/config.toml", &bytes);
            assert!(install_codex_status_hooks(&path, env.running_script, env.status_script, false).is_err());
            assert_eq!(fs::read(&path).unwrap(), bytes);

            let gemini = home.join("gemini");
            let path = write_config(&home, "gemini/antigravity-cli/settings.json", &bytes);
            assert!(super::antigravity_statusline::install(&gemini, env.running_script.parent().unwrap()).is_err());
            assert_eq!(fs::read(&path).unwrap(), bytes);
        }
    });
    fs::remove_dir_all(&home).unwrap();
}

#[test]
fn a_config_saved_with_a_bom_installs_and_reads_as_installed() {
    let home = temp_home("bom");
    let with_bom = |path: &Path| {
        let text = fs::read_to_string(path).unwrap();
        fs::write(path, format!("\u{feff}{}", text.trim_start_matches('\u{feff}'))).unwrap();
    };
    with_env(&home, |env| {
        for (id, file) in JSON_CONFIGS {
            let path = write_config(&home, file, "\u{feff}{\"note\":\"中文\"}".as_bytes());
            (hooks_of(id).install)(env).unwrap_or_else(|error| panic!("{id}: {error}"));
            let config: Value = serde_json::from_str(fs::read_to_string(&path).unwrap().trim_start_matches('\u{feff}')).unwrap();
            assert_eq!(config["note"], json!("中文"), "{id}");
            with_bom(&path);
            if id != "qoder" {
                assert_eq!((hooks_of(id).check)(env), HookInstallState::Current, "{id}");
            }
        }
        let path = write_config(&home, "claude/settings.json", "\u{feff}{\"model\":\"opus\"}".as_bytes());
        super::claude_hooks::install_claude_code_status_hooks(&path, env.running_script, env.status_script, None, false).unwrap();
        with_bom(&path);
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("\"opus\""));
        assert_eq!(
            super::hooks_state::claude_code_hooks_state(Some(&text), env.running_script, env.status_script, None),
            HookInstallState::Current
        );
    });
    fs::remove_dir_all(&home).unwrap();
}
