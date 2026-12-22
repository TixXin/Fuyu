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
