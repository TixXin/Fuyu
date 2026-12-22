use std::{
    fs,
    path::{Path, PathBuf},
};

use serde_json::{json, Value};

use super::codex_hooks::{install_codex_status_hooks, uninstall_codex_status_hooks};
use super::config_dirs::with_test_overrides;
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
    let dirs = JSON_CONFIGS.map(|(id, file)| (id, home.join(file.split('/').next().unwrap())));
    let overrides = dirs.each_ref().map(|(id, dir)| (*id, dir.as_path()));
    with_test_overrides(&overrides, || run(&HookEnv { home_dir: home, running_script: &running, status_script: &status }))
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

            let path = write_config(&home, "claude/settings.json", &bytes);
            assert!(super::claude_statusline::install(&path, env.running_script.parent().unwrap()).is_err());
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
            assert_eq!((hooks_of(id).check)(env), HookInstallState::Current, "{id}");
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
fn a_block_without_its_end_leaves_the_other_fuyu_block_whole() {
    use super::mcp_config::{codex_block, installed_codex, state_codex, uninstalled_codex, McpServer, McpState};

    let home = temp_home("codex-two-blocks");
    let path = home.join("config.toml");
    let server = McpServer { command: "fuyu".into(), args: vec!["mcp".into()] };
    let mcp = codex_block(&server);
    let hooks_end = "# END Fuyu Agent Status Hooks";
    let trust = "[hooks.state.'x:stop:0:0']\ntrusted_hash = \"sha256:1\"";
    with_env(&home, |env| {
        let install = || install_codex_status_hooks(&path, env.running_script, env.status_script, false).unwrap();
        let state = |text: &str| codex_hooks_state(Some(text), env.running_script, env.status_script, Some(false));
        install();
        let block_of = |text: &str| text[text.find("# BEGIN Fuyu Agent Status Hooks").unwrap()..text.find(hooks_end).unwrap()].to_string();
        let hooks = fs::read_to_string(&path).unwrap().replace(hooks_end, &format!("{trust}\n\n{hooks_end}"));

        let mine = "\n# 我的备注\n[hooks.state.'mine:stop:0:0']\ntrusted_hash = \"sha256:2\"\n\n# note\n[tui]\ntheme = \"dark\"\n\n# last\n";
        for after in [mcp.clone(), format!("{mcp}\n[tui]\ntheme = \"dark\"\n"), format!("{mcp}\n# only a note\n"), format!("{mcp}{mine}")] {
            let broken = format!("model = \"gpt-5\"\n\n{}\n{after}", hooks.replace(hooks_end, ""));
            fs::write(&path, &broken).unwrap();
            install();
            let repaired = fs::read_to_string(&path).unwrap();
            assert!(repaired.contains(&after), "{repaired}");
            assert_eq!(repaired.matches("# BEGIN Fuyu MCP").count(), 1);
            assert_eq!(repaired.matches(trust).count(), 1);
            assert_eq!(repaired.matches("[hooks.state.").count(), after.matches("[hooks.state.").count() + 1);
            assert!(!block_of(&repaired).contains("sha256:2"), "{repaired}");
            uninstall_codex_status_hooks(&path).unwrap();
            assert_eq!(fs::read_to_string(&path).unwrap(), format!("model = \"gpt-5\"\n\n{after}"));
            assert_eq!((state(&repaired), state_codex(&repaired, Some(&server))), (HookInstallState::Current, McpState::Installed));

            fs::write(&path, &broken).unwrap();
            uninstall_codex_status_hooks(&path).unwrap();
            assert_eq!(fs::read_to_string(&path).unwrap(), format!("model = \"gpt-5\"\n\n{after}"));
        }

        for start in [mcp.replace("# END Fuyu MCP\n", ""), mcp.replace("# END Fuyu MCP\n", "").replace("# BEGIN Fuyu MCP\n", "")] {
            for mine in ["", mine] {
                let after = format!("{hooks}\n{mine}");
                let broken = format!("{start}\n{after}");
                assert_eq!(uninstalled_codex(&broken), after);
                let repaired = installed_codex(&broken, &server);
                assert!(repaired.starts_with(&after), "{repaired}");
                assert_eq!(uninstalled_codex(&repaired), after);
                assert_eq!((state(&repaired), state_codex(&repaired, Some(&server))), (HookInstallState::Current, McpState::Installed));
            }
        }
    });
    fs::remove_dir_all(&home).unwrap();
}

#[test]
fn a_note_after_our_trust_table_is_not_copied_by_each_install() {
    use super::mcp_config::{codex_block, McpServer};

    let home = temp_home("codex-trust-note");
    let path = home.join("config.toml");
    let end = "# END Fuyu Agent Status Hooks";
    let trust = "[hooks.state.'x:stop:0:0']\ntrusted_hash = \"sha256:1\"";
    let note = "# 我的备注";
    let mcp = codex_block(&McpServer { command: "fuyu".into(), args: vec!["mcp".into()] });
    with_env(&home, |env| {
        let install = || install_codex_status_hooks(&path, env.running_script, env.status_script, false).unwrap();
        install();
        let installed = fs::read_to_string(&path).unwrap();
        for config in [
            installed.replace(end, &format!("{trust}\n{note}\n\n{end}")),
            format!("{}\n{mcp}", installed.replace(end, &format!("{trust}\n{note}\n"))),
            installed.replace(end, &format!("{trust}\n{note}\n\n[tui]\ntheme = \"dark\"\n")),
        ] {
            fs::write(&path, &config).unwrap();
            install();
            let once = fs::read_to_string(&path).unwrap();
            install();
            install();
            let again = fs::read_to_string(&path).unwrap();
            assert_eq!(again.matches(note).count(), 1, "{again}");
            assert_eq!(again.matches(trust).count(), 1, "{again}");
            assert_eq!(again, once);
            assert_eq!(codex_hooks_state(Some(&again), env.running_script, env.status_script, Some(false)), HookInstallState::Current);
        }
    });
    fs::remove_dir_all(&home).unwrap();
}

#[test]
fn hooks_the_user_wrote_inside_our_blocks_are_kept() {
    let home = temp_home("own-hooks");
    let path = home.join("config.toml");
    let end = "# END Fuyu Agent Status Hooks";
    let mine = "[[hooks.PostToolUse]]\nmatcher = \"shell\"\n[[hooks.PostToolUse.hooks]]\ntype = \"command\"\ncommand = \"my-lint\"\n\n[[hooks.Stop]]\n[[hooks.Stop.hooks]]\ntype = \"command\"\ncommand = \"say done\"\n";
    with_env(&home, |env| {
        let install = || install_codex_status_hooks(&path, env.running_script, env.status_script, false).unwrap();
        install();
        let installed = fs::read_to_string(&path).unwrap();
        for config in [installed.replace(end, &format!("{mine}\n{end}")), installed.replace(end, mine)] {
            fs::write(&path, &config).unwrap();
            install();
            let repaired = fs::read_to_string(&path).unwrap();
            assert_eq!(repaired, format!("{mine}\n{installed}"));
            uninstall_codex_status_hooks(&path).unwrap();
            assert_eq!(fs::read_to_string(&path).unwrap(), mine);
        }
    });

    let mine = "[[hooks]]\nevent = \"Stop\"\ncommand = \"say done\"\n";
    let end = "# END Fuyu Agent Status Hooks (Kimi Code)";
    let block = super::kimi_hooks::hook_block(Path::new("/a/fuyu-agent-running.sh"), Path::new("/a/fuyu-agent-status.sh"));
    for config in [block.replace(end, &format!("\n{mine}\n{end}")), block.replace(end, &format!("\n{mine}"))] {
        assert_eq!(super::kimi_hooks::with_block(&config, &block).unwrap(), format!("{mine}\n{block}\n"));
        fs::write(&path, &config).unwrap();
        super::kimi_hooks::uninstall_from(&home).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), mine);
    }
    fs::remove_dir_all(&home).unwrap();
}

#[test]
fn notes_the_user_left_next_to_our_tables_are_kept() {
    use super::mcp_config::{codex_block, uninstalled_codex, McpServer};

    let home = temp_home("own-notes");
    let path = home.join("config.toml");
    let mine = "# 我的备注\n[tui]\ntheme = \"dark\"\n\n# last\n";
    let mcp = codex_block(&McpServer { command: "fuyu".into(), args: vec!["mcp".into()] });
    with_env(&home, |env| {
        install_codex_status_hooks(&path, env.running_script, env.status_script, false).unwrap();
        let hooks = fs::read_to_string(&path).unwrap();
        for end in ["# END Fuyu Agent Status Hooks\n", ""] {
            fs::write(&path, format!("{}\n{mine}{end}", hooks.replace("# END Fuyu Agent Status Hooks", ""))).unwrap();
            uninstall_codex_status_hooks(&path).unwrap();
            assert_eq!(fs::read_to_string(&path).unwrap(), mine);
        }
    });
    for end in ["# END Fuyu MCP\n", ""] {
        assert_eq!(uninstalled_codex(&format!("{}\n{mine}{end}", mcp.replace("# END Fuyu MCP\n", ""))), mine);
    }
    fs::remove_dir_all(&home).unwrap();
}

#[test]
fn line_endings_are_read_before_the_old_hooks_are_taken_out() {
    let home = temp_home("codex-crlf-only");
    let path = home.join("config.toml");
    with_env(&home, |env| {
        let install = || install_codex_status_hooks(&path, env.running_script, env.status_script, false).unwrap();
        install();
        let block = fs::read_to_string(&path).unwrap();
        let old = "model = \"gpt-5\"\n[[hooks.Stop]]\n[[hooks.Stop.hooks]]\ncommand = \"focusd-agent-status.ps1\"\n";
        for config in [block.clone(), format!("{block}\nmodel = \"gpt-5\""), old.to_string()] {
            fs::write(&path, config.replace('\n', "\r\n")).unwrap();
            install();
            let installed = fs::read_to_string(&path).unwrap();
            assert!(installed.contains("\r\n") && !installed.replace("\r\n", "").contains('\n'), "{installed:?}");
        }
    });
    fs::remove_dir_all(&home).unwrap();
}

#[cfg(unix)]
fn mode_of(path: &Path) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    fs::metadata(path).unwrap().permissions().mode() & 0o777
}

#[cfg(unix)]
#[test]
fn the_islands_own_files_are_owner_only_again_while_other_programs_keep_theirs() {
    use std::os::unix::fs::PermissionsExt;
    let home = temp_home("own-mode");
    let path = home.join("agent-status.json");
    for (write, expected) in [(super::write_text_file as fn(&Path, &str) -> Result<(), String>, 0o644), (super::write_private_text_file, 0o600)] {
        fs::write(&path, "old").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        write(&path, "new").unwrap();
        assert_eq!(mode_of(&path), expected);
    }
    fs::remove_dir_all(&home).unwrap();
}

#[cfg(target_os = "macos")]
#[test]
fn the_status_script_does_not_use_the_islands_temporary_file() {
    let home = temp_home("status-tmp");
    super::install_agent_hook_scripts(&home).unwrap();
    fs::create_dir(home.join("agent-status.json.tmp")).unwrap();
    let ran = std::process::Command::new("/bin/sh")
        .arg(home.join(AGENT_STATUS_SCRIPT_FILE_NAME))
        .args(["codex", "completed"])
        .env("FOCUSD_AGENT_STATUS_PATH", home.join("agent-status.json"))
        .env_remove("FUYU_AGENT_STATUS")
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    assert!(ran.status.success());
    assert_eq!(mode_of(&home.join("agent-status.json")), 0o600);
    let status: Value = serde_json::from_str(&fs::read_to_string(home.join("agent-status.json")).unwrap()).unwrap();
    assert_eq!(status["codex"]["phase"], json!("completed"));
    fs::remove_dir_all(&home).unwrap();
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

    let held = fs::OpenOptions::new().read(true).share_mode(SHARE_READ_WRITE).open(&path).unwrap();
    assert!(super::write_text_file(&path, "new").is_err(), "the replacement was written but cannot be moved into place");
    assert_eq!(fs::read_to_string(&path).unwrap(), "mine");
    assert!(!home.join("settings.json.tmp").exists());
    drop(held);
    super::write_text_file(&path, "new").unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "new");
    fs::remove_dir_all(&home).unwrap();
}

#[test]
fn hook_and_mcp_blocks_leave_a_codex_config_in_any_order() {
    use super::mcp_config::{install, uninstall, McpClient, McpServer};

    let home = temp_home("codex-order");
    let path = home.join("config.toml");
    let server = McpServer { command: "fuyu".into(), args: vec!["mcp".into()] };
    with_env(&home, |env| {
        let add = |mcp: bool| match mcp {
            true => install(McpClient::Codex, &path, &server).unwrap(),
            false => install_codex_status_hooks(&path, env.running_script, env.status_script, false).unwrap(),
        };
        let remove = |mcp: bool| match mcp {
            true => uninstall(McpClient::Codex, &path).unwrap(),
            false => uninstall_codex_status_hooks(&path).unwrap(),
        };
        for mine in ["# 我的  \r\nmodel = \"gpt-5\"  \r\n\r\n\r\n", "model = \"gpt-5\"", "a = 1\r\nb = 2\n", "[tui]\ntheme = \"dark\"\n"] {
            for (first_in, first_out) in [(true, true), (true, false), (false, true), (false, false)] {
                fs::write(&path, mine).unwrap();
                add(first_in);
                add(!first_in);
                remove(first_out);
                remove(!first_out);
                assert_eq!(fs::read_to_string(&path).unwrap(), mine, "mcp in first {first_in}, out first {first_out}");
            }
        }
    });
    let theirs = "[mcp_servers.fuyu]\ncommand = \"npx\"\n\n# 常用配置\n[profiles.fast]\nmodel = \"o4\"\n";
    fs::write(&path, theirs).unwrap();
    uninstall(McpClient::Codex, &path).unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "# 常用配置\n[profiles.fast]\nmodel = \"o4\"\n");
    fs::remove_dir_all(&home).unwrap();
}

fn commented(newline: &str) -> String {
    let lines = [
        "// 我的设置",
        "{",
        "\t\"zeta\": 1, // 先写的在前",
        "\t/* 网址里的 // 不是注释 */",
        "\t\"alpha\": \"https://example.com/*\",",
        "\t\"list\": [1, 2,],",
        "}",
        "",
    ];
    lines.join(newline)
}

#[test]
fn a_config_with_comments_installs_and_comes_back_byte_for_byte() {
    let home = temp_home("comments");
    with_env(&home, |env| {
        for newline in ["\n", "\r\n"] {
            let mine = commented(newline);
            let kept = |text: &str, id: &str| {
                for line in mine.split(newline).filter(|line| line.len() > 1) {
                    assert!(text.contains(line), "{id}: {line}\n{text}");
                }
            };
            for (id, file) in JSON_CONFIGS {
                let path = write_config(&home, file, mine.as_bytes());
                let hooks = hooks_of(id);
                (hooks.install)(env).unwrap_or_else(|error| panic!("{id}: {error}"));
                let installed = fs::read_to_string(&path).unwrap();
                kept(&installed, id);
                (hooks.install)(env).unwrap();
                assert_eq!(fs::read_to_string(&path).unwrap(), installed, "{id}");
                if id != "qoder" {
                    assert_eq!((hooks.check)(env), HookInstallState::Current, "{id}");
                }
                (hooks.uninstall)(env).unwrap();
                let left = fs::read_to_string(&path).unwrap();
                if matches!(id, "trae" | "traeCn" | "cursor") {
                    kept(&left, id);
                } else {
                    assert_eq!(left, mine, "{id}");
                }
            }

            let path = write_config(&home, "claude/settings.json", mine.as_bytes());
            let app = env.running_script.parent().unwrap();
            super::claude_hooks::install_claude_code_status_hooks(&path, env.running_script, env.status_script, None, false).unwrap();
            super::claude_statusline::install(&path, app).unwrap();
            let installed = fs::read_to_string(&path).unwrap();
            kept(&installed, "claude");
            assert!(installed.contains("statusLine"));
            let state = super::hooks_state::claude_code_hooks_state(Some(&installed), env.running_script, env.status_script, None);
            assert_eq!(state, HookInstallState::Current);
            super::claude_statusline::uninstall(&path, app).unwrap();
            super::claude_hooks::uninstall_claude_code_status_hooks(&path).unwrap();
            assert_eq!(fs::read_to_string(&path).unwrap(), mine);

            let gemini = home.join("gemini");
            let path = write_config(&home, "gemini/antigravity-cli/settings.json", mine.as_bytes());
            super::antigravity_statusline::install(&gemini, app).unwrap();
            kept(&fs::read_to_string(&path).unwrap(), "antigravity");
            super::antigravity_statusline::uninstall(&gemini, app).unwrap();
            assert_eq!(fs::read_to_string(&path).unwrap(), mine);

            let remote = super::remote_setup::with_remote_hooks(&mine, None).unwrap();
            kept(&remote, "ssh");
            assert_eq!(super::remote_setup::without_remote_hooks(&remote).unwrap(), mine);
        }
    });
    fs::remove_dir_all(&home).unwrap();
}

#[test]
fn a_config_that_is_not_json_at_all_is_refused_with_the_reason() {
    let home = temp_home("broken-json");
    with_env(&home, |env| {
        for (id, file) in JSON_CONFIGS {
            let broken = "{\n  // half\n  \"a\": \n";
            let path = write_config(&home, file, broken.as_bytes());
            let error = (hooks_of(id).install)(env).unwrap_err();
            assert!(error.contains("Failed to parse") && error.contains("line "), "{id}: {error}");
            assert_eq!(fs::read_to_string(&path).unwrap(), broken, "{id}");
        }
    });
    fs::remove_dir_all(&home).unwrap();
}
