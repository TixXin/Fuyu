use std::{
    fs,
    path::{Path, PathBuf},
};

use serde_json::{json, Value};

use super::codex_hooks::{install_codex_status_hooks, uninstall_codex_status_hooks};
use super::harness::{self, HookEnv};
use super::hooks_state::{codex_hooks_state, HookInstallState};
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

#[test]
fn tables_codex_adds_inside_the_block_outlive_repair_and_uninstall() {
    let home = temp_home("codex-tables");
    let path = home.join("config.toml");
    let end = "# END Fuyu Agent Status Hooks";
    let added = "[projects.'d:\\work']\ntrust_level = \"trusted\"\n\n[mcp_servers.docs]\ncommand = \"npx\"\nargs = [\n  \"docs\",\n]\n";
    with_env(&home, |env| {
        let install = || install_codex_status_hooks(&path, env.running_script, env.status_script, false).unwrap();
        fs::write(&path, "model = \"gpt-5\"\n").unwrap();
        install();
        let installed = fs::read_to_string(&path).unwrap();
        let grown = installed.replace(end, &format!("{added}\n{end}"));

        for config in [grown.clone(), grown.replace(end, "")] {
            fs::write(&path, &config).unwrap();
            install();
            let repaired = fs::read_to_string(&path).unwrap();
            assert!(repaired.contains(added), "{repaired}");
            assert!(repaired.starts_with("model = \"gpt-5\"\n"));
            assert_eq!(repaired.matches("[[hooks.Stop]]").count(), 1);
            assert_eq!(codex_hooks_state(Some(&repaired), env.running_script, env.status_script, Some(false)), HookInstallState::Current);
            install();
            assert_eq!(fs::read_to_string(&path).unwrap(), repaired);

            fs::write(&path, &config).unwrap();
            uninstall_codex_status_hooks(&path).unwrap();
            assert_eq!(fs::read_to_string(&path).unwrap(), format!("model = \"gpt-5\"\n\n{added}"));
        }
    });
    fs::remove_dir_all(&home).unwrap();
}

#[test]
fn tables_added_inside_the_kimi_and_mcp_blocks_are_kept_too() {
    use super::mcp_config::{installed_codex, uninstalled_codex, McpServer};

    let other = "[mcp_servers.docs]\ncommand = \"npx\"\n";
    let server = McpServer { command: "fuyu".into(), args: vec!["mcp".into()] };
    let grown = installed_codex("model = \"gpt-5\"\n", &server).replace("# END Fuyu MCP", &format!("\n{other}\n# END Fuyu MCP"));
    assert_eq!(uninstalled_codex(&grown), format!("model = \"gpt-5\"\n\n{other}"));
    assert_eq!(installed_codex(&grown, &server).matches(other).count(), 1);

    let block = super::kimi_hooks::hook_block(Path::new("/a/fuyu-agent-running.sh"), Path::new("/a/fuyu-agent-status.sh"));
    let end = "# END Fuyu Agent Status Hooks (Kimi Code)";
    let grown = format!("{}\n", block.replace(end, &format!("\n{other}\n{end}")));
    assert_eq!(super::kimi_hooks::with_block(&grown, &block).unwrap(), format!("{other}\n{block}\n"));
}

#[test]
fn a_codex_config_keeps_its_line_endings() {
    let home = temp_home("codex-crlf");
    let path = home.join("config.toml");
    let mine = "# 我的配置\r\nmodel = \"gpt-5\"\r\n\r\n[tui]\r\ntheme = \"dark\"\r\n";
    with_env(&home, |env| {
        for untouched in [mine, "model = \"gpt-5\"", "model = \"gpt-5\"\n\n\n"] {
            fs::write(&path, untouched).unwrap();
            uninstall_codex_status_hooks(&path).unwrap();
            assert_eq!(fs::read_to_string(&path).unwrap(), untouched);
        }
        fs::write(&path, mine).unwrap();
        install_codex_status_hooks(&path, env.running_script, env.status_script, false).unwrap();
        let installed = fs::read_to_string(&path).unwrap();
        assert!(installed.starts_with(mine));
        assert!(!installed.replace("\r\n", "").contains('\n'), "{installed:?}");
        uninstall_codex_status_hooks(&path).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), mine);
    });
    fs::remove_dir_all(&home).unwrap();
}

#[cfg(windows)]
#[test]
fn a_blocked_replacement_never_costs_the_original() {
    use std::os::windows::fs::OpenOptionsExt;
    const SHARE_READ_WRITE: u32 = 3;

    let home = temp_home("held");
    let path = home.join("settings.json");
    fs::write(&path, "mine").unwrap();
    let held: Vec<_> = ["settings.tmp", "settings.json.tmp"]
        .iter()
        .map(|name| fs::OpenOptions::new().write(true).create(true).truncate(true).share_mode(SHARE_READ_WRITE).open(home.join(name)).unwrap())
        .collect();
    assert!(super::write_text_file(&path, "new").is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), "mine");
    drop(held);
    super::write_text_file(&path, "new").unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "new");
    fs::remove_dir_all(&home).unwrap();
}
