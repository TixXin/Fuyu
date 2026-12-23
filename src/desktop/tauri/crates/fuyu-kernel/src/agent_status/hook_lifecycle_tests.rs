use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

use super::harness::{self, HookEnv, Hooks};
use super::hooks_state::HookInstallState;
use super::uninstall::uninstall_local_hooks_in;
use super::{install_agent_hook_scripts, AGENT_RUNNING_SCRIPT_FILE_NAME, AGENT_STATUS_SCRIPT_FILE_NAME};

type Tree = BTreeMap<String, Option<Vec<u8>>>;

struct Case {
    id: &'static str,
    kind: &'static str,
    files: &'static [(&'static str, &'static str)],
}

const JSONC: &str = "\u{feff}// 我的设置\r\n{\r\n\t\"zeta\": 1.50, // 先写的在前\r\n\t/* 整块注释 */\r\n\t\"alpha\": \"https://example.com/*\",\r\n\t\"list\": [1, 2,],\r\n}";
const PACKED: &str = r#"{"zeta":1,"alpha":{"b":2,"a":[1,2]}}"#;
const OWN_HOOKS: &str = "{\n    \"zeta\": true,\n    \"hooks\": {\n        \"Stop\": [\n            { \"hooks\": [{ \"type\": \"command\", \"command\": \"my-stop\" }] }\n        ],\n        \"Mine\": [{ \"hooks\": [{ \"type\": \"command\", \"command\": \"mine\" }] }]\n    },\n    \"alpha\": null\n}\n\n";
const OWN_STATUSLINE: &str = "{\n  \"statusLine\": { \"type\": \"command\", \"command\": \"my-line --short\", \"padding\": 0 },\n  \"model\": \"opus\"\n}\n";
const VERSIONED: &str = "{\r\n  \"version\": 1, // 版本\r\n  \"hooks\": {\r\n    \"mine\": [{ \"command\": \"./mine.sh\" }],\r\n  },\r\n}\r\n";
const UNVERSIONED: &str = "{\"hooks\":{\"mine\":[{\"command\":\"./mine.sh\"}]}}\n";
const ZCODE_OFF: &str = "{\n  \"model\": \"glm-5\",\n  \"hooks\": { \"enabled\": false, \"timeoutMs\": 60000 }\n}\n";
const ZCODE_UNSET: &str = "{\n  \"model\": \"glm-5\",\n  \"hooks\": { \"timeoutMs\": 60000 }\n}\n";
const TOML_CRLF: &str = "# 我的配置  \r\nmodel = \"gpt-5\"   \r\n\r\n[tui]\r\ntheme = \"dark\"\r\n\r\n\r\n";
const TOML_BARE: &str = "model = \"gpt-5\"";
const TOML_PLAIN: &str = "model = \"gpt-5\"\n\n[tui]\ntheme = \"dark\"\n";
const DSH_PATCH: &str = "- { id: computer-use, disabled: false }\r\n\r\n";
const KEEP_JS: &str = "export default {};\n";

const CASES: [Case; 47] = [
    Case { id: "codex", kind: "crlf", files: &[(".codex/config.toml", TOML_CRLF)] },
    Case { id: "codex", kind: "no final newline", files: &[(".codex/config.toml", TOML_BARE)] },
    Case { id: "codex", kind: "plain", files: &[(".codex/config.toml", TOML_PLAIN)] },
    Case { id: "codex", kind: "no config", files: &[(".codex/auth.json", "{}")] },
    Case { id: "claudeCode", kind: "comments", files: &[(".claude/settings.json", JSONC)] },
    Case { id: "claudeCode", kind: "packed", files: &[(".claude/settings.json", PACKED)] },
    Case { id: "claudeCode", kind: "own hooks", files: &[(".claude/settings.json", OWN_HOOKS)] },
    Case { id: "claudeCode", kind: "own status line", files: &[(".claude/settings.json", OWN_STATUSLINE)] },
    Case { id: "claudeCode", kind: "no config", files: &[(".claude/CLAUDE.md", "# 我的\n")] },
    Case { id: "workbuddy", kind: "comments", files: &[(".workbuddy/settings.json", JSONC)] },
    Case { id: "workbuddy", kind: "own hooks", files: &[(".workbuddy-ai/settings.json", OWN_HOOKS)] },
    Case { id: "workbuddy", kind: "no config", files: &[(".workbuddy/keep.txt", "")] },
    Case { id: "qoder", kind: "comments", files: &[(".qoder/settings.json", JSONC)] },
    Case { id: "qoder", kind: "no config", files: &[(".qoder/keep.txt", "")] },
    Case { id: "codebuddy", kind: "comments", files: &[(".codebuddy/settings.json", JSONC)] },
    Case { id: "codebuddy", kind: "own hooks", files: &[(".codebuddy/settings.json", OWN_HOOKS)] },
    Case { id: "codebuddy", kind: "no config", files: &[(".codebuddy/keep.txt", "")] },
    Case { id: "qwen", kind: "packed", files: &[(".qwen/settings.json", PACKED)] },
    Case { id: "qwen", kind: "no config", files: &[(".qwen/keep.txt", "")] },
    Case { id: "trae", kind: "versioned", files: &[(".trae/hooks.json", VERSIONED)] },
    Case { id: "trae", kind: "no config", files: &[(".trae/keep.txt", "")] },
    Case { id: "traeCn", kind: "versioned", files: &[(".trae-cn/hooks.json", VERSIONED)] },
    Case { id: "traeCn", kind: "no config", files: &[(".trae-cn/keep.txt", "")] },
    Case { id: "zcode", kind: "comments", files: &[(".zcode/cli/config.json", JSONC)] },
    Case { id: "zcode", kind: "hooks off", files: &[(".zcode/cli/config.json", ZCODE_OFF)] },
    Case { id: "zcode", kind: "hooks unset", files: &[(".zcode/cli/config.json", ZCODE_UNSET)] },
    Case { id: "zcode", kind: "no config", files: &[(".zcode/keep.txt", "")] },
    Case { id: "droid", kind: "comments", files: &[(".factory/settings.json", JSONC)] },
    Case { id: "droid", kind: "hooks file", files: &[(".factory/hooks.json", "{\n  // mine\n  \"PreToolUse\": [{ \"matcher\": \"Execute\", \"hooks\": [{ \"type\": \"command\", \"command\": \"audit\" }] }]\n}\n")] },
    Case { id: "droid", kind: "no config", files: &[(".factory/keep.txt", "")] },
    Case { id: "cursor", kind: "versioned", files: &[(".cursor/hooks.json", VERSIONED)] },
    Case { id: "cursor", kind: "no config", files: &[(".cursor/keep.txt", "")] },
    Case { id: "kimiCode", kind: "crlf", files: &[(".kimi-code/config.toml", TOML_CRLF)] },
    Case { id: "kimiCode", kind: "no final newline", files: &[(".kimi-code/config.toml", TOML_BARE)] },
    Case { id: "kimiCode", kind: "no config", files: &[(".kimi-code/keep.txt", "")] },
    Case { id: "antigravity", kind: "cli", files: &[(".gemini/antigravity-cli/settings.json", JSONC), (".gemini/config/hooks.json", OWN_HOOKS)] },
    Case { id: "antigravity", kind: "own status line", files: &[(".gemini/antigravity-cli/settings.json", OWN_STATUSLINE)] },
    Case { id: "antigravity", kind: "app only", files: &[(".gemini/antigravity/keep.txt", "")] },
    Case { id: "opencode", kind: "other plugin", files: &[(".config/opencode/plugin/other.js", KEEP_JS)] },
    Case { id: "opencode", kind: "no plugins", files: &[(".local/share/opencode/keep.txt", "")] },
    Case { id: "mimo", kind: "no plugins", files: &[(".local/share/mimocode/keep.txt", "")] },
    Case { id: "pi", kind: "no extensions", files: &[(".pi/agent/settings.json", PACKED)] },
    Case { id: "grok", kind: "no hooks", files: &[(".grok/keep.txt", "")] },
    Case { id: "copilot", kind: "no hooks", files: &[(".copilot/keep.txt", "")] },
    Case { id: "copilot", kind: "other hooks", files: &[(".copilot/hooks/other.json", PACKED)] },
    Case { id: "dsh", kind: "no patch", files: &[(".dsh/keep.txt", "")] },
    Case { id: "dsh", kind: "profile", files: &[(".dsh/profiles/desktop/cordis.patch.yml", DSH_PATCH)] },
];

struct Machine {
    root: PathBuf,
    home: PathBuf,
    app: PathBuf,
    running: PathBuf,
    status: PathBuf,
}

impl Machine {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!("fuyu-hook-lifecycle-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let (home, app) = (root.join("home"), root.join("fuyu"));
        fs::create_dir_all(&home).unwrap();
        fs::create_dir_all(&app).unwrap();
        install_agent_hook_scripts(&app).unwrap();
        let (running, status) = (app.join(AGENT_RUNNING_SCRIPT_FILE_NAME), app.join(AGENT_STATUS_SCRIPT_FILE_NAME));
        Self { root, home, app, running, status }
    }

    fn env(&self) -> HookEnv<'_> {
        HookEnv { home_dir: &self.home, running_script: &self.running, status_script: &self.status }
    }

    fn put(&self, files: &[(&str, &str)]) {
        for (file, text) in files {
            let path = self.home.join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
    }
}

impl Drop for Machine {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn tree(root: &Path) -> Tree {
    fn walk(root: &Path, dir: &Path, found: &mut Tree) {
        for entry in fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            let name = path.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/");
            if path.is_dir() {
                found.insert(name, None);
                walk(root, &path, found);
            } else {
                found.insert(name, Some(fs::read(&path).unwrap()));
            }
        }
    }
    let mut found = Tree::new();
    walk(root, root, &mut found);
    found
}

fn differences(expected: &Tree, actual: &Tree) -> String {
    let show = |value: Option<&Option<Vec<u8>>>| match value {
        None => "missing".to_string(),
        Some(None) => "folder".to_string(),
        Some(Some(bytes)) => format!("{:?}", String::from_utf8_lossy(bytes)),
    };
    let mut names: Vec<&String> = expected.keys().chain(actual.keys()).collect();
    names.sort();
    names.dedup();
    names
        .into_iter()
        .filter(|name| expected.get(*name) != actual.get(*name))
        .map(|name| format!("\n    {name}\n      want {}\n      got  {}", show(expected.get(name)), show(actual.get(name))))
        .collect()
}

fn without_spaces(tree: &Tree) -> Tree {
    tree.iter()
        .map(|(name, bytes)| (name.clone(), bytes.as_ref().map(|bytes| bytes.iter().copied().filter(|byte| *byte != b' ').collect())))
        .collect()
}

fn hooks_of(id: &str) -> &'static Hooks {
    harness::with_hooks().find(|(known, _)| *known == id).unwrap_or_else(|| panic!("{id}")).1
}

fn age(machine: &Machine) {
    for (name, bytes) in tree(&machine.home) {
        let Some(text) = bytes.and_then(|bytes| String::from_utf8(bytes).ok()) else { continue };
        let old = if name.ends_with("fuyu-island.js") {
            format!("// an older bridge\n{text}")
        } else {
            text.replace("fuyu-agent-", "focusd-agent-")
                .replace("# BEGIN Fuyu Agent Status Hooks\n", "# BEGIN FocuSD Agent Status Hooks\n")
                .replace("# BEGIN Fuyu Agent Status Hooks\r\n", "# BEGIN FocuSD Agent Status Hooks\r\n")
        };
        let old = if old.contains("# BEGIN FocuSD Agent") { old.replace("# END Fuyu Agent Status Hooks", "# END FocuSD Agent Status Hooks") } else { old };
        fs::write(machine.home.join(name), old).unwrap();
    }
}

#[test]
fn every_agent_gets_its_files_back_after_install_upgrade_and_removal() {
    let covered = harness::with_hooks().filter(|(id, _)| !CASES.iter().any(|case| case.id == *id)).map(|(id, _)| id).collect::<Vec<_>>();
    assert!(covered.is_empty(), "no case for {covered:?}");

    let mut problems = Vec::new();
    for (index, case) in CASES.iter().enumerate() {
        let mut fail = |step: &str, detail: String| problems.push(format!("{} ({}): {step}{detail}", case.id, case.kind));
        let machine = Machine::new(&format!("round-{index}"));
        machine.put(case.files);
        let mine = tree(&machine.home);
        let hooks = hooks_of(case.id);
        let env = machine.env();

        (hooks.install)(&env).unwrap_or_else(|error| panic!("{} ({}): {error}", case.id, case.kind));
        let installed = tree(&machine.home);
        if installed == mine {
            fail("the first install wrote nothing", String::new());
        }
        if (hooks.check)(&env) != HookInstallState::Current {
            fail("not current after the first install", format!(" but {:?}", (hooks.check)(&env)));
        }
        for _ in 0..3 {
            (hooks.install)(&env).unwrap();
        }
        let again = tree(&machine.home);
        if again != installed {
            fail("installing again changed files", differences(&installed, &again));
        }

        age(&machine);
        (hooks.install)(&env).unwrap();
        let upgraded = tree(&machine.home);
        if without_spaces(&upgraded) != without_spaces(&installed) {
            fail("upgrading old hooks differs from a fresh install", differences(&installed, &upgraded));
        }

        (hooks.uninstall)(&env).unwrap();
        let left = tree(&machine.home);
        if left != mine {
            fail("removal did not bring the files back", differences(&mine, &left));
        }
        (hooks.uninstall)(&env).unwrap();
        if tree(&machine.home) != left {
            fail("removing twice changed files", String::new());
        }

        uninstall_local_hooks_in(&machine.app, &machine.home).unwrap();
        let app = tree(&machine.app);
        if !app.is_empty() {
            fail("files stayed in the data folder", differences(&Tree::new(), &app));
        }
    }
    assert!(problems.is_empty(), "{} problems\n{}", problems.len(), problems.join("\n"));
}

#[test]
fn a_computer_without_any_agent_is_left_as_it_was() {
    let machine = Machine::new("bare");
    let mut problems = Vec::new();
    for (id, hooks) in harness::with_hooks() {
        (hooks.install)(&machine.env()).unwrap();
        (hooks.uninstall)(&machine.env()).unwrap();
        let left = tree(&machine.home);
        if !left.is_empty() {
            problems.push(format!("{id}: {}", differences(&Tree::new(), &left)));
            fs::remove_dir_all(&machine.home).unwrap();
            fs::create_dir_all(&machine.home).unwrap();
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn hand_edits_survive_the_repair_and_the_removal() {
    let toml = |text: &str| format!("{text}\n[later]\nadded = \"手改\"\n");
    let json = |text: &str| text.replacen('{', "{ \"added\": \"手改\",", 1);
    let mut problems = Vec::new();
    for (index, case) in CASES.iter().enumerate() {
        let (file, original) = case.files[0];
        let is_toml = file.ends_with("config.toml");
        if !is_toml && !matches!(file.rsplit('/').next(), Some("settings.json" | "hooks.json" | "config.json")) || case.id == "pi" {
            continue;
        }
        let edit = |text: &str| if is_toml { toml(text) } else { json(text) };
        let machine = Machine::new(&format!("edited-{index}"));
        machine.put(case.files);
        let path = machine.home.join(file);
        let hooks = hooks_of(case.id);
        let env = machine.env();
        (hooks.install)(&env).unwrap();
        let installed = fs::read_to_string(&path).unwrap();
        fs::write(&path, edit(&installed).replacen("completed", "compleeted", 1)).unwrap();

        (hooks.install)(&env).unwrap();
        let repaired = tree(&machine.home);
        if (hooks.check)(&env) != HookInstallState::Current {
            problems.push(format!("{} ({}): not current after the repair", case.id, case.kind));
        }
        if String::from_utf8_lossy(&fs::read(&path).unwrap()).contains("compleeted") {
            problems.push(format!("{} ({}): the broken command stayed", case.id, case.kind));
        }
        (hooks.install)(&env).unwrap();
        if tree(&machine.home) != repaired {
            problems.push(format!("{} ({}): installing after the repair changed files", case.id, case.kind));
        }
        (hooks.uninstall)(&env).unwrap();
        let (want, got) = (edit(original), fs::read_to_string(&path).unwrap_or_default());
        if want != got {
            problems.push(format!("{} ({}):\n  want {want:?}\n  got  {got:?}", case.id, case.kind));
        }
    }
    assert!(problems.is_empty(), "{} problems\n{}", problems.len(), problems.join("\n"));
}

#[test]
fn an_unversioned_hooks_file_keeps_working_and_loses_only_our_entries() {
    for (id, file) in [("trae", ".trae/hooks.json"), ("cursor", ".cursor/hooks.json")] {
        let machine = Machine::new(&format!("unversioned-{id}"));
        machine.put(&[(file, UNVERSIONED)]);
        let hooks = hooks_of(id);
        (hooks.uninstall)(&machine.env()).unwrap();
        assert_eq!(fs::read_to_string(machine.home.join(file)).unwrap(), UNVERSIONED, "{id}");
        (hooks.install)(&machine.env()).unwrap();
        (hooks.uninstall)(&machine.env()).unwrap();
        let left = fs::read_to_string(machine.home.join(file)).unwrap();
        assert!(left.contains("\"hooks\":{\"mine\":[{\"command\":\"./mine.sh\"}]}"), "{id}: {left}");
        assert!(!left.contains("fuyu"), "{id}: {left}");
    }
}

#[test]
fn hook_tests_stay_out_of_the_folders_named_by_environment_variables() {
    let canary = std::env::temp_dir().join(format!("fuyu-hook-canary-{}", std::process::id()));
    let _ = fs::remove_dir_all(&canary);
    let managed_json = "{\"hooks\":{\"Stop\":[{\"hooks\":[{\"type\":\"command\",\"command\":\"fuyu-agent-status\"}]}]}}\n";
    let seed = [
        ("claude/settings.json", managed_json),
        ("claude/.claude.json", "{\"mcpServers\":{\"fuyu\":{\"command\":\"fuyu\"}}}\n"),
        ("claude/CLAUDE.md", "<!-- fuyu: reply marker v5 -->\nx\n<!-- /fuyu: reply marker -->\n"),
        ("codex/config.toml", "# BEGIN Fuyu Agent Status Hooks\n[[hooks.Stop]]\n# END Fuyu Agent Status Hooks\n"),
        ("xdg-config/opencode/plugin/fuyu-island.js", KEEP_JS),
        ("xdg-data/opencode/keep.txt", ""),
        ("mimo/config/plugin/fuyu-island.js", KEEP_JS),
        ("mimo/data/keep.txt", ""),
        ("workbuddy/CODEBUDDY.md", "# mine\n"),
        ("dsh/cordis.patch.yml", "- insert:\n    - id: fuyu-island\n      name: \"@fuyu/dsh-plugin\"\n"),
        ("dsh-next/cordis.patch.yml", "- insert:\n    - id: fuyu-island\n      name: \"@fuyu/dsh-plugin\"\n"),
        ("kimi/config.toml", "# BEGIN Fuyu Agent Status Hooks (Kimi Code)\n# END Fuyu Agent Status Hooks (Kimi Code)\n"),
        ("copilot/hooks/fuyu-island.json", "{\"version\":1}\n"),
        ("factory/settings.json", managed_json),
        ("pi/extensions/fuyu-island.js", KEEP_JS),
        ("hermes/keep.txt", ""),
        ("qoder/settings.json", managed_json),
        ("qoder-cn/settings.json", managed_json),
        ("codebuddy/settings.json", managed_json),
        ("qwen/settings.json", managed_json),
        ("grok/hooks/fuyu-island.json", "{\"hooks\":{}}\n"),
        ("grok/rules/fuyu-island.md", "<!-- fuyu: reply marker v5 -->\nx\n<!-- /fuyu: reply marker -->\n"),
        ("zcode/db.sqlite", ""),
    ];
    for (rel, content) in seed {
        let path = canary.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }
    let vars = [
        ("CLAUDE_CONFIG_DIR", canary.join("claude")),
        ("CODEX_HOME", canary.join("codex")),
        ("XDG_CONFIG_HOME", canary.join("xdg-config")),
        ("XDG_DATA_HOME", canary.join("xdg-data")),
        ("WORKBUDDY_CONFIG_DIR", canary.join("workbuddy")),
        ("DSH_HOME", canary.join("dsh")),
        ("DSH_DESKTOP_NEXT_HOME", canary.join("dsh-next")),
        ("KIMI_CODE_HOME", canary.join("kimi")),
        ("COPILOT_HOME", canary.join("copilot")),
        ("FACTORY_HOME", canary.join("factory")),
        ("PI_CODING_AGENT_DIR", canary.join("pi")),
        ("HERMES_HOME", canary.join("hermes")),
        ("QODER_CONFIG_DIR", canary.join("qoder")),
        ("QODERCN_CONFIG_DIR", canary.join("qoder-cn")),
        ("CODEBUDDY_CONFIG_DIR", canary.join("codebuddy")),
        ("QWEN_HOME", canary.join("qwen")),
        ("ZCODE_DB_PATH", canary.join("zcode/db.sqlite")),
        ("ZCODE_SESSION_DB_PATH", canary.join("zcode/db.sqlite")),
        ("MIMOCODE_HOME", canary.join("mimo")),
        ("GROK_HOME", canary.join("grok")),
    ];
    for spec in super::config_dirs::PROVIDERS {
        for &env_name in spec.env_vars {
            assert!(vars.iter().any(|(known, _)| *known == env_name), "missing canary env for {env_name}");
        }
    }
    let before = tree(&canary);
    let cases = [
        "agent_status::hook_lifecycle_tests::every_agent_gets_its_files_back_after_install_upgrade_and_removal",
        "agent_status::hook_lifecycle_tests::hand_edits_survive_the_repair_and_the_removal",
        "agent_status::hook_lifecycle_tests::a_computer_without_any_agent_is_left_as_it_was",
        "agent_status::uninstall::tests::all_harnesses_uninstall_cleanly_while_keeping_user_configs",
        "agent_status::uninstall::tests::app_uninstall_keeps_recovery_marker_and_restores_on_reinstall",
        "agent_status::per_agent_hooks::tests::automatic_install_under_env_home_leaves_existing_global_hooks_untouched",
        "agent_status::tests::reinstall_local_hooks_skips_when_auto_hooks_disallowed_for_env_home",
        "agent_status::claude_compat::tests::installs_hooks_into_every_present_home",
        "agent_status::claude_compat::tests::codebuddy_waits_on_the_permission_prompt_notification",
        "agent_status::grok::tests::installs_its_own_hook_file_without_approval",
        "agent_status::dsh_hooks::tests::generates_cordis_plugin_and_mounts_home_patch_when_safe",
        "agent_status::workbuddy::tests::the_reply_marker_goes_to_both_editions",
    ];
    let mut command = std::process::Command::new(std::env::current_exe().unwrap());
    command.arg("--exact").args(cases);
    let output = command.envs(vars).output().unwrap();
    let report = String::from_utf8_lossy(&output.stdout);
    let after = tree(&canary);
    let _ = fs::remove_dir_all(&canary);
    assert_eq!(before, after, "the agents' own folders changed:{}", differences(&before, &after));
    assert!(report.contains(&format!("{} passed; 0 failed", cases.len())), "{report}");
}

#[test]
fn removing_hooks_from_a_chosen_folder_leaves_the_default_one_alone() {
    for (id, default, file) in [("claudeCode", ".claude", "settings.json"), ("codex", ".codex", "config.toml")] {
        let machine = Machine::new(&format!("chosen-{id}"));
        fs::create_dir_all(machine.home.join(default)).unwrap();
        let chosen = machine.home.join("chosen");
        super::config_dirs::with_test_overrides(&[(id, &chosen)], || {
            let (hooks, env) = (hooks_of(id), machine.env());
            (hooks.install)(&env).unwrap();
            assert!(chosen.join(file).is_file(), "{id}");
            (hooks.uninstall)(&env).unwrap();
        });
        assert!(!chosen.join(file).exists(), "{id}");
        assert!(chosen.is_dir(), "{id}: the user chose this folder");
        assert!(machine.home.join(default).is_dir(), "{id}: the default folder was not ours");
    }
}

#[test]
fn grok_rules_folder_goes_with_the_last_of_our_files() {
    use super::reply_marker::set_local;
    let machine = Machine::new("grok-rules");
    machine.put(&[(".grok/keep.txt", "")]);
    let mine = tree(&machine.home);
    let (hooks, env) = (hooks_of("grok"), machine.env());
    let rules = machine.home.join(".grok/rules");

    (hooks.install)(&env).unwrap();
    set_local(&machine.home, true).unwrap();
    assert!(rules.join("fuyu-island.md").is_file());
    set_local(&machine.home, false).unwrap();
    assert!(rules.is_dir(), "the installed hooks still need the folder");
    set_local(&machine.home, true).unwrap();
    (hooks.uninstall)(&env).unwrap();
    assert!(rules.join("fuyu-island.md").is_file());
    set_local(&machine.home, false).unwrap();
    assert_eq!(tree(&machine.home), mine);

    fs::create_dir_all(&rules).unwrap();
    set_local(&machine.home, false).unwrap();
    assert!(rules.is_dir(), "an empty folder we removed nothing from stays");

    fs::write(rules.join("own.md"), "# mine\n").unwrap();
    set_local(&machine.home, true).unwrap();
    set_local(&machine.home, false).unwrap();
    assert_eq!(fs::read_to_string(rules.join("own.md")).unwrap(), "# mine\n");
}

fn status_line_of(settings: &Path) -> Option<String> {
    let text = fs::read_to_string(settings).ok()?;
    let config: serde_json::Value = serde_json::from_str(&text).ok()?;
    config["statusLine"]["command"].as_str().map(str::to_owned)
}

#[test]
fn the_own_status_line_comes_back_after_the_claude_folder_changed() {
    for recorded in [true, false] {
        let machine = Machine::new(&format!("statusline-moved-{recorded}"));
        machine.put(&[(".claude/settings.json", OWN_STATUSLINE), ("empty/keep.txt", "")]);
        let mine = tree(&machine.home);
        let settings = machine.home.join(".claude/settings.json");
        let (hooks, env) = (hooks_of("claudeCode"), machine.env());
        (hooks.install)(&env).unwrap();
        assert_ne!(status_line_of(&settings).as_deref(), Some("my-line --short"));
        if !recorded {
            let marker = env.running_script.with_file_name(super::claude_statusline::INSTALLED_FILE_NAME);
            fs::write(marker, "1").unwrap();
        }
        super::config_dirs::with_test_overrides(&[("claudeCode", &machine.home.join("empty"))], || (hooks.uninstall)(&env).unwrap());
        assert_eq!(status_line_of(&settings).as_deref(), Some("my-line --short"), "recorded: {recorded}");
        (hooks.uninstall)(&env).unwrap();
        assert_eq!(tree(&machine.home), mine, "recorded: {recorded}");
    }
}

#[test]
fn two_claude_folders_keep_their_own_status_lines() {
    let machine = Machine::new("statusline-two");
    let other = OWN_STATUSLINE.replace("my-line --short", "other-line");
    machine.put(&[(".claude/settings.json", OWN_STATUSLINE), ("work/settings.json", &other)]);
    let mine = tree(&machine.home);
    let (hooks, env) = (hooks_of("claudeCode"), machine.env());
    let work = machine.home.join("work");
    (hooks.install)(&env).unwrap();
    super::config_dirs::with_test_overrides(&[("claudeCode", &work)], || {
        (hooks.install)(&env).unwrap();
        assert_eq!(status_line_of(&machine.home.join(".claude/settings.json")).as_deref(), Some("my-line --short"));
        (hooks.uninstall)(&env).unwrap();
        assert_eq!(status_line_of(&work.join("settings.json")).as_deref(), Some("other-line"));
    });
    (hooks.uninstall)(&env).unwrap();
    assert_eq!(tree(&machine.home), mine);
}

#[test]
fn a_status_line_nobody_can_place_is_kept_for_later() {
    let machine = Machine::new("statusline-unplaced");
    machine.put(&[("work/settings.json", OWN_STATUSLINE), ("empty/keep.txt", "")]);
    let mine = tree(&machine.home);
    let (hooks, env) = (hooks_of("claudeCode"), machine.env());
    let (work, empty) = (machine.home.join("work"), machine.home.join("empty"));
    super::config_dirs::with_test_overrides(&[("claudeCode", &work)], || (hooks.install)(&env).unwrap());
    fs::write(env.running_script.with_file_name(super::claude_statusline::INSTALLED_FILE_NAME), "1").unwrap();
    super::config_dirs::with_test_overrides(&[("claudeCode", &empty)], || (hooks.uninstall)(&env).unwrap());
    super::config_dirs::with_test_overrides(&[("claudeCode", &work)], || (hooks.uninstall)(&env).unwrap());
    assert_eq!(tree(&machine.home), mine);
}

#[test]
fn grok_gets_the_reply_marker_again_after_its_hooks_were_removed() {
    use super::reply_marker::set_local;
    let machine = Machine::new("grok-marker-again");
    machine.put(&[(".grok/keep.txt", "")]);
    let mine = tree(&machine.home);
    let (hooks, env) = (hooks_of("grok"), machine.env());
    (hooks.install)(&env).unwrap();
    set_local(&machine.home, true).unwrap();
    (hooks.uninstall)(&env).unwrap();
    set_local(&machine.home, false).unwrap();
    assert_eq!(tree(&machine.home), mine);
    set_local(&machine.home, true).unwrap();
    assert!(machine.home.join(".grok/rules/fuyu-island.md").is_file());
    set_local(&machine.home, false).unwrap();
    assert_eq!(tree(&machine.home), mine);

    let without_grok = Machine::new("grok-not-here");
    set_local(&without_grok.home, true).unwrap();
    assert!(!without_grok.home.join(".grok").exists());
}

#[test]
fn a_locked_status_line_record_never_drops_the_users_command() {
    for (id, settings, next) in [
        ("claudeCode", ".claude/settings.json", super::claude_statusline::NEXT_FILE_NAME),
        ("antigravity", ".gemini/antigravity-cli/settings.json", super::antigravity_statusline::NEXT_FILE_NAME),
    ] {
        let machine = Machine::new(&format!("statusline-locked-{id}"));
        machine.put(&[(settings, OWN_STATUSLINE)]);
        let mine = tree(&machine.home);
        let (hooks, env) = (hooks_of(id), machine.env());
        (hooks.install)(&env).unwrap();
        let next = env.running_script.with_file_name(next);
        let saved = fs::read_to_string(&next).unwrap();
        fs::remove_file(&next).unwrap();
        fs::create_dir(&next).unwrap();
        assert!((hooks.uninstall)(&env).is_err(), "{id}");
        assert!(status_line_of(&machine.home.join(settings)).is_some_and(|line| line != "my-line --short"), "{id}: left as it was");
        fs::remove_dir(&next).unwrap();
        fs::write(&next, saved).unwrap();
        (hooks.uninstall)(&env).unwrap();
        assert_eq!(tree(&machine.home), mine, "{id}");
    }
}

#[test]
fn the_own_status_line_comes_back_after_the_antigravity_folder_changed() {
    let machine = Machine::new("statusline-moved-antigravity");
    machine.put(&[(".gemini/antigravity-cli/settings.json", OWN_STATUSLINE), ("empty/antigravity-cli/keep.txt", "")]);
    let mine = tree(&machine.home);
    let (hooks, env) = (hooks_of("antigravity"), machine.env());
    (hooks.install)(&env).unwrap();
    super::config_dirs::with_test_overrides(&[("antigravity", &machine.home.join("empty"))], || (hooks.uninstall)(&env).unwrap());
    assert_eq!(status_line_of(&machine.home.join(".gemini/antigravity-cli/settings.json")).as_deref(), Some("my-line --short"));
    (hooks.uninstall)(&env).unwrap();
    assert_eq!(tree(&machine.home), mine);
}

fn dsh_after_removal(name: &str, patch: &str) -> (Result<(), String>, String, bool) {
    let machine = Machine::new(&format!("dsh-patch-{name}"));
    machine.put(&[(".dsh/keep.txt", "")]);
    let (hooks, env) = (hooks_of("dsh"), machine.env());
    (hooks.install)(&env).unwrap();
    let entry = env.running_script.with_file_name(super::dsh_hooks::PLUGIN_DIR_NAME).join(super::dsh_hooks::ENTRY_FILE_NAME);
    let path = machine.home.join(".dsh/cordis.patch.yml");
    fs::write(&path, patch.replace("ENTRY", &serde_json::to_string(&entry.to_string_lossy()).unwrap())).unwrap();
    let removed = (hooks.uninstall)(&env);
    (removed, fs::read_to_string(&path).unwrap_or_default(), entry.exists())
}

#[test]
fn removing_the_dsh_plugin_keeps_what_the_user_put_around_it() {
    let cases = [
        (
            "group",
            "- id: my-group\n  insert:\n    - id: fuyu-island\n      name: ENTRY\n    - id: my-plugin\n      name: my-plugin\n",
            "- id: my-group\n  insert:\n    - id: my-plugin\n      name: my-plugin\n",
        ),
        (
            "flat",
            "- id: my-group\r\n  insert:\r\n  - id: my-plugin\r\n    name: my-plugin\r\n  - id: fuyu-island\r\n    name: ENTRY\r\n- id: other\r\n  disabled: true\r\n",
            "- id: my-group\r\n  insert:\r\n  - id: my-plugin\r\n    name: my-plugin\r\n- id: other\r\n  disabled: true\r\n",
        ),
        (
            "only ours in a group",
            "- id: other\n  disabled: true\n- id: my-group\n  insert:\n    - id: fuyu-island\n      name: ENTRY\n",
            "- id: other\n  disabled: true\n",
        ),
        (
            "nested",
            "- insert:\n    - id: tools\n      name: group\n      group: true\n      config:\n        - name: ENTRY\n          id: fuyu-island\n        - id: mine\n          name: mine\n",
            "- insert:\n    - id: tools\n      name: group\n      group: true\n      config:\n        - id: mine\n          name: mine\n",
        ),
        (
            "comments",
            "# mine\n- id: my-group\n  insert:\n# first\n    - id: fuyu-island\n      name: ENTRY\n# second\n    - id: my-plugin\n      name: my-plugin\n",
            "# mine\n- id: my-group\n  insert:\n# first\n# second\n    - id: my-plugin\n      name: my-plugin\n",
        ),
        (
            "one line",
            "- insert:\n    - { id: fuyu-island, name: ENTRY }\n    - { id: mine, name: mine }\n",
            "- insert:\n    - { id: mine, name: mine }\n",
        ),
        (
            "only a mention",
            "- id: notes\n  config:\n    id: fuyu-island\n",
            "- id: notes\n  config:\n    id: fuyu-island\n",
        ),
        (
            "pasted",
            "- id: session-title\n  config:\n    maxTitleBytes: 120\n- insert:\n    - id: fuyu-island\n      name: ENTRY\n",
            "- id: session-title\n  config:\n    maxTitleBytes: 120\n",
        ),
    ];
    for (name, before, after) in cases {
        let (removed, left, plugin) = dsh_after_removal(name, before);
        assert_eq!((removed, left.as_str(), plugin), (Ok(()), after, false), "{name}");
    }
}

#[test]
fn the_dsh_plugin_stays_while_a_patch_still_loads_it() {
    for (name, patch) in [
        ("flow group", "- { id: my-group, insert: [{ id: fuyu-island, name: ENTRY }, { id: mine, name: mine }] }\n"),
        ("flow insert", "- insert: [{ id: fuyu-island, name: ENTRY }, { id: mine, name: mine }]\n"),
    ] {
        let (removed, left, plugin) = dsh_after_removal(name, patch);
        assert!(removed.is_err() && plugin, "{name}: {removed:?}");
        assert!(left.contains("id: mine"), "{name}: {left}");
    }

    let machine = Machine::new("dsh-unreadable");
    machine.put(&[(".dsh/keep.txt", "")]);
    let (hooks, env) = (hooks_of("dsh"), machine.env());
    (hooks.install)(&env).unwrap();
    let entry = env.running_script.with_file_name(super::dsh_hooks::PLUGIN_DIR_NAME).join(super::dsh_hooks::ENTRY_FILE_NAME);
    let path = machine.home.join(".dsh/cordis.patch.yml");
    let mut bytes = b"# \xd6\xd0\n".to_vec();
    bytes.extend(fs::read(&path).unwrap());
    fs::write(&path, &bytes).unwrap();
    assert!((hooks.uninstall)(&env).is_err());
    assert_eq!(fs::read(&path).unwrap(), bytes);
    assert!(entry.exists());
}

#[cfg(unix)]
#[test]
fn the_dsh_plugin_stays_while_a_linked_patch_cannot_be_changed() {
    let machine = Machine::new("dsh-linked");
    machine.put(&[(".dsh/keep.txt", "")]);
    let (hooks, env) = (hooks_of("dsh"), machine.env());
    (hooks.install)(&env).unwrap();
    let entry = env.running_script.with_file_name(super::dsh_hooks::PLUGIN_DIR_NAME).join(super::dsh_hooks::ENTRY_FILE_NAME);
    let (path, target) = (machine.home.join(".dsh/cordis.patch.yml"), machine.home.join("dotfiles.yml"));
    fs::write(&target, format!("- id: other\n  disabled: true\n{}", fs::read_to_string(&path).unwrap())).unwrap();
    fs::remove_file(&path).unwrap();
    std::os::unix::fs::symlink(&target, &path).unwrap();
    assert!((hooks.uninstall)(&env).is_err());
    assert!(entry.exists());
}

#[test]
fn codex_hooks_written_as_arrays_are_never_mixed_with_ours() {
    let own = "Stop = [{ hooks = [{ type = \"command\", command = \"my-stop\" }] }]\n";
    for (name, config) in [
        ("table", format!("model = \"gpt-5\"\n\n[hooks]\n{own}")),
        ("dotted", format!("hooks.{own}")),
        ("inline", format!("hooks = {{ {} }}\n", own.trim_end())),
        ("quoted", format!("[\"hooks\"]\n{own}")),
    ] {
        toml::from_str::<toml::Value>(&config).unwrap();
        let machine = Machine::new(&format!("codex-array-{name}"));
        machine.put(&[(".codex/config.toml", &config)]);
        let (hooks, env) = (hooks_of("codex"), machine.env());
        let path = machine.home.join(".codex/config.toml");
        let block = super::codex_hooks::build_codex_hook_block(env.running_script, env.status_script, false);
        let mixed = super::codex_hooks::append_hook_block(&config, &block, "\n");
        assert!(toml::from_str::<toml::Value>(&mixed).is_err(), "{name}: the two forms cannot be mixed");

        assert!((hooks.install)(&env).is_err(), "{name}");
        assert_eq!(fs::read_to_string(&path).unwrap(), config, "{name}");

        fs::write(&path, &mixed).unwrap();
        assert_ne!((hooks.check)(&env), HookInstallState::Current, "{name}");
        assert!((hooks.install)(&env).is_err(), "{name}");
        assert_eq!(fs::read_to_string(&path).unwrap(), config, "{name}: a file broken earlier works again");
    }

    let machine = Machine::new("codex-tables");
    let tables = "[[hooks.Stop]]\n[[hooks.Stop.hooks]]\ntype = \"command\"\ncommand = \"my-stop\"\n";
    machine.put(&[(".codex/config.toml", tables)]);
    let (hooks, env) = (hooks_of("codex"), machine.env());
    (hooks.install)(&env).unwrap();
    assert_eq!((hooks.check)(&env), HookInstallState::Current);
    let text = fs::read_to_string(machine.home.join(".codex/config.toml")).unwrap();
    assert_eq!(toml::from_str::<toml::Value>(&text).unwrap()["hooks"]["Stop"].as_array().unwrap().len(), 2);
}

struct TwoFolders {
    id: &'static str,
    machine: Machine,
    folders: [PathBuf; 2],
    settings: [PathBuf; 2],
}

const HOME: usize = 0;
const WORK: usize = 1;

impl TwoFolders {
    fn all(name: &str) -> [Self; 2] {
        [("claudeCode", ".claude", "settings.json"), ("antigravity", ".gemini", "antigravity-cli/settings.json")].map(|(id, folder, file)| {
            let machine = Machine::new(&format!("statusline-{name}-{id}"));
            let other = OWN_STATUSLINE.replace("my-line --short", "other-line");
            machine.put(&[(&format!("{folder}/{file}"), OWN_STATUSLINE), (&format!("work/{file}"), &other)]);
            let folders = [machine.home.join(folder), machine.home.join("work")];
            let settings = [folders[0].join(file), folders[1].join(file)];
            Self { id, machine, folders, settings }
        })
    }

    fn at<T>(&self, folder: usize, run: impl FnOnce(&Hooks, &HookEnv) -> T) -> T {
        super::config_dirs::with_test_overrides(&[(self.id, &self.folders[folder])], || run(hooks_of(self.id), &self.machine.env()))
    }

    fn install(&self, folder: usize) {
        self.at(folder, |hooks, env| (hooks.install)(env)).unwrap_or_else(|error| panic!("{}: {error}", self.id));
    }

    fn uninstall(&self, folder: usize) {
        self.at(folder, |hooks, env| (hooks.uninstall)(env)).unwrap_or_else(|error| panic!("{}: {error}", self.id));
    }

    fn state(&self, folder: usize) -> HookInstallState {
        self.at(folder, |hooks, env| (hooks.check)(env))
    }

    fn file(&self, claude: &str, antigravity: &str) -> PathBuf {
        self.machine.env().running_script.with_file_name(if self.id == "claudeCode" { claude } else { antigravity })
    }

    fn switch(&self, from: usize, to: usize) -> Result<(), fuyu_base::user_error::UserError> {
        let entries = |folder: usize| {
            let overrides = BTreeMap::from([(self.id.to_string(), self.folders[folder].clone())]);
            super::config_dirs::resolve_entries(&self.machine.home, &overrides, &|_: &str| None)
        };
        self.at(from, |_, _| super::config_dirs::clear_left_folders(&self.machine.app, &self.machine.home, &entries(from), &entries(to)))
    }

    fn taken_over_twice(&self, marker: &str) {
        self.install(HOME);
        let taken = fs::read_to_string(&self.settings[HOME]).unwrap();
        self.install(WORK);
        fs::write(&self.settings[HOME], taken).unwrap();
        fs::write(self.marker(), marker).unwrap();
    }

    fn marker(&self) -> PathBuf {
        self.file(super::claude_statusline::INSTALLED_FILE_NAME, super::antigravity_statusline::INSTALLED_FILE_NAME)
    }

    fn parked(&self) -> PathBuf {
        self.file("claude-statusline-parked.json", "antigravity-statusline-parked.json")
    }
}

#[test]
fn installing_in_another_folder_keeps_a_command_with_no_known_folder() {
    for case in TwoFolders::all("legacy-install") {
        let mine = tree(&case.machine.home);
        case.install(WORK);
        fs::write(case.marker(), "1").unwrap();
        case.install(HOME);
        case.install(WORK);
        case.uninstall(WORK);
        assert_eq!(status_line_of(&case.settings[WORK]).as_deref(), Some("other-line"), "{}", case.id);
        case.uninstall(HOME);
        assert_eq!(tree(&case.machine.home), mine, "{}", case.id);
        assert!(!case.parked().exists(), "{}", case.id);
    }
}

#[test]
fn a_folder_that_is_away_gets_its_own_command_back_later() {
    for steps in ["install", "uninstall", "uninstall there, install"] {
        for case in TwoFolders::all(&format!("away-{}", steps.len())) {
            let label = format!("{} {steps}", case.id);
            let mine = tree(&case.machine.home);
            let away = case.machine.home.join("unplugged");
            case.install(WORK);
            fs::rename(&case.folders[WORK], &away).unwrap();
            if steps.contains("there") {
                assert!(case.at(WORK, |hooks, env| (hooks.uninstall)(env)).is_err(), "{label}: says the folder is away");
            }
            if steps.ends_with(" install") || steps == "install" {
                case.install(HOME);
            } else {
                let error = case.at(HOME, |hooks, env| (hooks.uninstall)(env)).unwrap_err();
                assert!(error.contains(&*case.folders[WORK].to_string_lossy()), "{label}: {error}");
            }
            if case.folders[WORK].exists() {
                fs::remove_dir_all(&case.folders[WORK]).unwrap();
            }
            fs::rename(&away, &case.folders[WORK]).unwrap();
            assert_eq!(case.state(WORK), HookInstallState::Outdated, "{label}");
            case.install(WORK);
            assert_eq!(case.state(WORK), HookInstallState::Current, "{label}");
            case.uninstall(WORK);
            assert_eq!(status_line_of(&case.settings[WORK]).as_deref(), Some("other-line"), "{label}");
            case.uninstall(HOME);
            assert_eq!(tree(&case.machine.home), mine, "{label}");
            assert!(!case.parked().exists(), "{label}");
        }
    }
}

#[test]
fn coming_back_to_a_folder_takes_its_status_line_over_again() {
    for case in TwoFolders::all("back") {
        let mine = tree(&case.machine.home);
        case.install(HOME);
        case.install(WORK);
        assert_eq!(case.state(WORK), HookInstallState::Current, "{}", case.id);
        assert_eq!(status_line_of(&case.settings[HOME]).as_deref(), Some("my-line --short"), "{}", case.id);
        assert_eq!(case.state(HOME), HookInstallState::Outdated, "{}", case.id);
        case.install(HOME);
        assert_eq!(case.state(HOME), HookInstallState::Current, "{}", case.id);

        let taken = fs::read_to_string(&case.settings[HOME]).unwrap();
        let changed = OWN_STATUSLINE.replace("my-line --short", "picked-later");
        let mut config: serde_json::Value = serde_json::from_str(&taken).unwrap();
        config["statusLine"] = serde_json::from_str::<serde_json::Value>(&changed).unwrap()["statusLine"].clone();
        fs::write(&case.settings[HOME], config.to_string()).unwrap();
        assert_eq!(case.state(HOME), HookInstallState::Current, "{}: a command the user picked later is left alone", case.id);
        fs::write(&case.settings[HOME], taken).unwrap();

        case.uninstall(HOME);
        case.uninstall(WORK);
        assert_eq!(tree(&case.machine.home), mine, "{}", case.id);
    }
}

#[test]
fn a_broken_file_in_the_old_folder_does_not_stop_the_new_one() {
    for case in TwoFolders::all("broken") {
        let mine = tree(&case.machine.home);
        case.install(WORK);
        let good = fs::read_to_string(&case.settings[WORK]).unwrap();
        fs::write(&case.settings[WORK], "{ \"statusLine\": ").unwrap();
        case.install(HOME);
        assert_eq!(case.state(HOME), HookInstallState::Current, "{}", case.id);
        fs::write(&case.settings[WORK], good).unwrap();
        case.uninstall(HOME);
        case.uninstall(WORK);
        assert_eq!(tree(&case.machine.home), mine, "{}", case.id);
    }
}

fn put_tree(files: &Tree, folder: &Path) {
    fs::create_dir_all(folder).unwrap();
    for (name, bytes) in files {
        match bytes {
            Some(bytes) => fs::write(folder.join(name), bytes).unwrap(),
            None => fs::create_dir_all(folder.join(name)).unwrap(),
        }
    }
}

#[test]
fn switching_to_a_folder_that_already_runs_our_status_line_keeps_its_command() {
    for start in ["old marker", "marker with a path", "copied folder"] {
        for reinstall in [false, true] {
            for case in TwoFolders::all(&format!("switch-{}-{reinstall}", start.len())) {
                let label = format!("{} {start}, reinstall: {reinstall}", case.id);
                let expected = if start == "copied folder" {
                    case.install(HOME);
                    fs::remove_dir_all(&case.folders[WORK]).unwrap();
                    put_tree(&tree(&case.folders[HOME]), &case.folders[WORK]);
                    "my-line --short"
                } else {
                    let path = case.settings[HOME].to_string_lossy().into_owned();
                    case.taken_over_twice(if start == "old marker" { "1" } else { &path });
                    "other-line"
                };
                case.switch(HOME, WORK).unwrap_or_else(|error| panic!("{label}: {error}"));
                assert_eq!(case.state(WORK), HookInstallState::Outdated, "{label}");
                if reinstall {
                    case.install(WORK);
                    assert_eq!(case.state(WORK), HookInstallState::Current, "{label}");
                }
                case.uninstall(WORK);
                assert_eq!(status_line_of(&case.settings[WORK]).as_deref(), Some(expected), "{label}");
                assert!(!case.parked().exists(), "{label}");
            }
        }
    }
}

#[test]
fn switching_away_from_an_unplugged_folder_says_so_and_keeps_its_command() {
    for old_marker in [false, true] {
        for case in TwoFolders::all(&format!("switch-away-{old_marker}")) {
            let label = format!("{} old marker: {old_marker}", case.id);
            if old_marker {
                case.taken_over_twice("1");
            } else {
                case.install(WORK);
            }
            let away = case.machine.home.join("unplugged");
            fs::rename(&case.folders[WORK], &away).unwrap();
            let error = case.switch(WORK, HOME).expect_err(&label);
            assert_eq!(error.code(), "agentConfigDirs.oldHooks", "{label}");
            assert!(error.to_string().contains("cannot be reached"), "{label}: {error}");
            assert!(!case.folders[WORK].exists(), "{label}: the folder is not created again");
            fs::rename(&away, &case.folders[WORK]).unwrap();
            assert_eq!(case.state(WORK), HookInstallState::Outdated, "{label}");
            case.uninstall(WORK);
            assert_eq!(status_line_of(&case.settings[WORK]).as_deref(), Some("other-line"), "{label}");
        }
    }
}

#[test]
fn trying_again_after_a_half_finished_install_keeps_the_saved_command() {
    for case in TwoFolders::all("half") {
        let away = case.machine.home.join("unplugged");
        let own = fs::read_to_string(&case.settings[HOME]).unwrap();
        case.install(WORK);
        fs::rename(&case.folders[WORK], &away).unwrap();
        case.install(HOME);
        fs::write(&case.settings[HOME], own).unwrap();
        fs::write(case.marker(), &*case.settings[WORK].to_string_lossy()).unwrap();
        case.install(HOME);
        fs::rename(&away, &case.folders[WORK]).unwrap();
        case.uninstall(WORK);
        assert_eq!(status_line_of(&case.settings[WORK]).as_deref(), Some("other-line"), "{}", case.id);
        assert_eq!(status_line_of(&case.settings[HOME]).as_deref(), Some("my-line --short"), "{}", case.id);
    }
}

#[test]
fn both_names_of_a_wsl_folder_are_the_same_folder() {
    let same = |left: &str, right: &str| super::statusline_origin::same_file(Path::new(left), Path::new(right));
    let folder = r"\\wsl$\Ubuntu\home\me\.claude";
    for other in [r"\\wsl.localhost\Ubuntu\home\me\.claude", r"\\WSL.LOCALHOST\ubuntu\home\me\.claude\", r"\\?\UNC\wsl.localhost\Ubuntu\home\me\.claude", "//wsl$/Ubuntu/home/me/.claude"] {
        assert!(same(folder, other), "{other}");
    }
    for other in [r"\\wsl.localhost\Debian\home\me\.claude", r"\\wsl.localhost\Ubuntu\home\me\.Claude", r"\\server\Ubuntu\home\me\.claude"] {
        assert!(!same(folder, other), "{other}");
    }
}

#[test]
fn an_install_and_a_folder_change_at_the_same_time_lose_no_command() {
    for round in 0..15 {
        for case in TwoFolders::all(&format!("together-{round}")) {
            case.install(HOME);
            let start = std::sync::Barrier::new(2);
            let id = [case.id.to_string()];
            let install = |folder: usize| {
                let result = case.at(folder, |_, _| super::per_agent_hooks::install_in(&case.machine.app, &case.machine.home, &id)).unwrap();
                assert_eq!(result.results[0].error, None, "{} round {round}", case.id);
            };
            std::thread::scope(|scope| {
                scope.spawn(|| {
                    start.wait();
                    install(HOME);
                });
                scope.spawn(|| {
                    start.wait();
                    case.switch(HOME, WORK).unwrap();
                    install(WORK);
                });
            });
            case.uninstall(HOME);
            case.uninstall(WORK);
            for (folder, command) in [(HOME, "my-line --short"), (WORK, "other-line")] {
                assert_eq!(status_line_of(&case.settings[folder]).as_deref(), Some(command), "{} round {round}", case.id);
            }
            assert!(!case.parked().exists(), "{} round {round}", case.id);
        }
    }
}

#[test]
fn every_way_of_changing_hooks_waits_for_its_turn() {
    for case in TwoFolders::all("turns") {
        let (app, home) = (&case.machine.app, &case.machine.home);
        let id = [case.id.to_string()];
        type Change<'a> = Box<dyn Fn() + Send + Sync + 'a>;
        let changes: [(&str, Change); 5] = [
            ("install", Box::new(|| drop(super::per_agent_hooks::install_in(app, home, &id).unwrap()))),
            ("reinstall", Box::new(|| assert!(super::reinstall_local_hooks_in(app, home, true).unwrap()))),
            ("folder change", Box::new(|| case.switch(HOME, WORK).unwrap())),
            ("remove", Box::new(|| super::per_agent_hooks::uninstall_in(app, home, case.id).unwrap())),
            ("remove all", Box::new(|| super::uninstall::uninstall_local_hooks_in(app, home).unwrap())),
        ];
        for (name, change) in &changes {
            let turn = super::hook_turn::take(home).unwrap();
            let done = std::sync::atomic::AtomicBool::new(false);
            std::thread::scope(|scope| {
                scope.spawn(|| {
                    case.at(HOME, |_, _| change());
                    done.store(true, std::sync::atomic::Ordering::SeqCst);
                });
                std::thread::sleep(std::time::Duration::from_millis(300));
                let early = done.load(std::sync::atomic::Ordering::SeqCst);
                drop(turn);
                assert!(!early, "{} {name}", case.id);
            });
            assert!(done.load(std::sync::atomic::Ordering::SeqCst), "{} {name}", case.id);
        }
    }
}

#[test]
fn removing_again_from_a_folder_that_is_gone_is_not_an_error() {
    for case in TwoFolders::all("gone") {
        let away = case.machine.home.join("deleted");
        case.install(WORK);
        fs::rename(&case.folders[WORK], &away).unwrap();
        assert!(case.at(WORK, |hooks, env| (hooks.uninstall)(env)).is_err(), "{}: says so once", case.id);
        for _ in 0..2 {
            case.uninstall(WORK);
            assert!(case.parked().exists(), "{}: the command is still kept", case.id);
        }
        fs::rename(&away, &case.folders[WORK]).unwrap();
        case.uninstall(WORK);
        assert_eq!(status_line_of(&case.settings[WORK]).as_deref(), Some("other-line"), "{}", case.id);
        assert!(!case.parked().exists(), "{}", case.id);
    }
}
