use std::{cell::RefCell, collections::BTreeMap, fs, path::PathBuf};

use super::host::{connection, usable_servers};
use super::import::{apply, collect, parse_codex_config, parse_json_config};
use super::store::{McpAuditEntry, McpAuditOutcome, McpFieldInput, McpServerInput, McpTransport, Store, VAULT_SERVICE};
use crate::plugin_kernel::secrets::Vault;

#[derive(Default)]
struct MemoryVault {
    entries: RefCell<BTreeMap<(String, String), String>>,
}

impl Vault for MemoryVault {
    fn get(&self, service: &str, name: &str) -> Result<Option<String>, String> {
        Ok(self.entries.borrow().get(&(service.to_owned(), name.to_owned())).cloned())
    }

    fn set(&self, service: &str, name: &str, value: &str) -> Result<(), String> {
        self.entries.borrow_mut().insert((service.to_owned(), name.to_owned()), value.to_owned());
        Ok(())
    }

    fn delete(&self, service: &str, name: &str) -> Result<(), String> {
        self.entries.borrow_mut().remove(&(service.to_owned(), name.to_owned()));
        Ok(())
    }
}

impl MemoryVault {
    fn names(&self) -> Vec<String> {
        self.entries.borrow().keys().map(|(_, name)| name.clone()).collect()
    }
}

struct Dir(PathBuf);

impl Dir {
    fn new(tag: &str) -> Self {
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|elapsed| elapsed.as_nanos()).unwrap_or(0);
        let path = std::env::temp_dir().join(format!("fuyu-mcp-{tag}-{}-{nanos}", std::process::id()));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn field(name: &str, value: Option<&str>, secret: bool) -> McpFieldInput {
    McpFieldInput { name: name.to_owned(), value: value.map(str::to_owned), secret }
}

fn stdio(name: &str, env: Vec<McpFieldInput>) -> McpServerInput {
    McpServerInput {
        id: None,
        name: name.to_owned(),
        enabled: true,
        transport: McpTransport::Stdio,
        command: Some("npx".to_owned()),
        args: vec!["-y".to_owned(), "@example/server".to_owned()],
        cwd: None,
        env,
        url: None,
        headers: Vec::new(),
    }
}

fn http(name: &str, url: &str, headers: Vec<McpFieldInput>) -> McpServerInput {
    McpServerInput { transport: McpTransport::Http, command: None, args: Vec::new(), url: Some(url.to_owned()), headers, env: Vec::new(), ..stdio(name, Vec::new()) }
}

#[test]
fn a_secret_goes_to_the_vault_and_never_into_the_file_or_the_settings_view() {
    let dir = Dir::new("secret");
    let vault = MemoryVault::default();
    let mut store = Store::load(dir.0.join("mcp-servers.json"));
    let id = store.save_server(&vault, stdio("GitHub", vec![field("GITHUB_TOKEN", Some("ghp_secret"), true), field("LOG", Some("debug"), false)]), None).unwrap();
    assert_eq!(id, "github");
    let file = fs::read_to_string(dir.0.join("mcp-servers.json")).unwrap();
    assert!(!file.contains("ghp_secret"), "{file}");
    assert!(file.contains("debug"));
    assert_eq!(vault.names(), vec!["github/env/GITHUB_TOKEN".to_owned()]);
    let view = &store.views()[0];
    assert_eq!(view.env[0].value, None);
    assert!(view.env[0].secret);
    assert_eq!(view.env[1].value.as_deref(), Some("debug"));
    let reloaded = Store::load(dir.0.join("mcp-servers.json"));
    assert_eq!(reloaded.views(), store.views());
}

#[test]
fn editing_keeps_a_secret_left_blank_and_drops_one_removed_or_made_plain() {
    let dir = Dir::new("edit");
    let vault = MemoryVault::default();
    let mut store = Store::load(dir.0.join("mcp-servers.json"));
    let id = store.save_server(&vault, stdio("Notes", vec![field("A_KEY", Some("one"), true), field("B_KEY", Some("two"), true)]), None).unwrap();
    let mut edit = stdio("Notes renamed", vec![field("A_KEY", None, true), field("B_KEY", Some("plain"), false)]);
    edit.id = Some(id.clone());
    assert_eq!(store.save_server(&vault, edit, None).unwrap(), id);
    assert_eq!(vault.names(), vec!["notes/env/A_KEY".to_owned()]);
    assert_eq!(vault.get(&crate::dev_lane::service(VAULT_SERVICE), "notes/env/A_KEY").unwrap().as_deref(), Some("one"));
    assert_eq!(store.views()[0].name, "Notes renamed");
    let missing = store.save_server(&vault, stdio("Other", vec![field("C_KEY", None, true)]), None).unwrap_err();
    assert_eq!(missing.code(), "mcp.secretMissing");
}

#[test]
fn bad_servers_are_refused_with_a_code() {
    let dir = Dir::new("bad");
    let vault = MemoryVault::default();
    let mut store = Store::load(dir.0.join("mcp-servers.json"));
    assert_eq!(store.save_server(&vault, stdio("  ", Vec::new()), None).unwrap_err().code(), "mcp.name");
    let mut no_command = stdio("x", Vec::new());
    no_command.command = Some(" ".to_owned());
    assert_eq!(store.save_server(&vault, no_command, None).unwrap_err().code(), "mcp.command");
    assert_eq!(store.save_server(&vault, http("x", "ftp://example.com", Vec::new()), None).unwrap_err().code(), "mcp.url");
    assert_eq!(store.save_server(&vault, stdio("x", vec![field("1BAD", Some("v"), false)]), None).unwrap_err().code(), "mcp.field");
    assert_eq!(store.save_server(&vault, http("x", "https://example.com/mcp", vec![field("X-Key", Some("a\nb"), true)]), None).unwrap_err().code(), "mcp.field");
    let mut ghost = stdio("x", Vec::new());
    ghost.id = Some("gone".to_owned());
    assert_eq!(store.save_server(&vault, ghost, None).unwrap_err().code(), "mcp.notFound");
}

#[test]
fn a_plugin_only_sees_servers_it_was_granted_that_are_switched_on() {
    let dir = Dir::new("grants");
    let vault = MemoryVault::default();
    let mut store = Store::load(dir.0.join("mcp-servers.json"));
    let github = store.save_server(&vault, stdio("GitHub", vec![field("GITHUB_TOKEN", Some("ghp"), true)]), None).unwrap();
    let mut off = http("Docs", "https://docs.example.com/mcp", vec![field("Authorization", Some("Bearer t"), true)]);
    off.enabled = false;
    let docs = store.save_server(&vault, off, None).unwrap();
    assert!(usable_servers(&store, "@acme/agent").servers.is_empty());
    store.set_grant("@acme/agent", &github, true).unwrap();
    store.set_grant("@acme/agent", &docs, true).unwrap();
    let listed = serde_json::to_value(usable_servers(&store, "@acme/agent")).unwrap();
    assert_eq!(listed["servers"].as_array().unwrap().len(), 1);
    assert_eq!(listed["servers"][0]["id"], "github");
    assert!(usable_servers(&store, "@acme/other").servers.is_empty());
    let spec = serde_json::to_value(connection(&store, &vault, "@acme/agent", &github, Some("/usr/bin".to_owned())).unwrap()).unwrap();
    assert_eq!(spec["env"]["GITHUB_TOKEN"], "ghp");
    assert_eq!(spec["command"], "npx");
    assert_eq!(spec["path"], "/usr/bin");
    assert_eq!(connection(&store, &vault, "@acme/agent", &docs, None).unwrap_err().code, "not-granted");
    assert_eq!(connection(&store, &vault, "@acme/other", &github, None).unwrap_err().code, "not-granted");
    assert_eq!(store.views()[0].plugins, vec!["@acme/agent".to_owned()]);
    store.delete_server(&vault, &github).unwrap();
    assert!(vault.names().iter().all(|name| !name.starts_with("github/")));
    assert_eq!(store.views()[0].plugins, vec!["@acme/agent".to_owned()]);
    assert!(store.clear_grants("@acme/agent").unwrap());
    assert!(store.views()[0].plugins.is_empty());
}

#[test]
fn the_audit_keeps_who_which_server_which_tool_and_the_outcome() {
    let dir = Dir::new("audit");
    let mut store = Store::load(dir.0.join("mcp-servers.json"));
    store.record(McpAuditEntry { at: 1, plugin_id: "a".to_owned(), server_id: "s".to_owned(), server_name: "S".to_owned(), tool: "search".to_owned(), outcome: McpAuditOutcome::Succeeded });
    store.record(McpAuditEntry { at: 2, plugin_id: "b".to_owned(), server_id: "s".to_owned(), server_name: "S".to_owned(), tool: "write".to_owned(), outcome: McpAuditOutcome::Denied });
    assert_eq!(store.audit(Some("a")).len(), 1);
    assert_eq!(store.audit(None)[0].tool, "write");
    let json = serde_json::to_value(&store.audit(None)[0]).unwrap();
    assert_eq!(json["outcome"], "denied");
    assert!(json.get("arguments").is_none());
}

#[test]
fn claude_code_and_cursor_configs_import_stdio_and_http_but_not_sse() {
    let text = r#"{
      "mcpServers": {
        "github": { "type": "stdio", "command": "npx", "args": ["-y", "gh"], "env": { "GITHUB_TOKEN": "ghp", "EMPTY": "" } },
        "remote": { "type": "http", "url": "https://mcp.example.com/mcp", "headers": { "Authorization": "Bearer abc" } },
        "legacy": { "type": "sse", "url": "https://old.example.com/sse" }
      },
      "projects": { "/x": { "mcpServers": { "local": { "command": "node" } } } }
    }"#;
    let (found, skipped) = parse_json_config("claude-code", text);
    assert_eq!(found.len(), 2);
    assert_eq!(skipped, vec!["legacy".to_owned()]);
    let github = found.iter().find(|item| item.input.name == "github").unwrap();
    assert!(!github.input.enabled);
    let mut flags = github.input.env.iter().map(|field| (field.name.as_str(), field.secret)).collect::<Vec<_>>();
    flags.sort();
    assert_eq!(flags, vec![("EMPTY", false), ("GITHUB_TOKEN", true)]);
    let remote = found.iter().find(|item| item.input.name == "remote").unwrap();
    assert_eq!(remote.input.transport, McpTransport::Http);
    assert!(remote.input.headers[0].secret);
    let (cursor, _) = parse_json_config("cursor", r#"{ "mcpServers": { "fs": { "command": "fs-mcp" }, "web": { "url": "https://w.example.com/mcp" } } }"#);
    assert_eq!(cursor.len(), 2);
    assert!(parse_json_config("cursor", "not json").0.is_empty());
}

#[test]
fn codex_toml_imports_and_turns_the_bearer_env_var_into_a_secret_header() {
    let text = r#"
model = "o4"
[mcp_servers.docs]
command = "docs-mcp"
args = ["--stdio"]
env = { DOCS_KEY = "k" }

[mcp_servers.linear]
url = "https://mcp.linear.app/mcp"
bearer_token_env_var = "LINEAR_TOKEN"
"#;
    let env = |name: &str| (name == "LINEAR_TOKEN").then(|| "lin_123".to_owned());
    let (found, skipped) = parse_codex_config(text, &env);
    assert!(skipped.is_empty());
    let linear = found.iter().find(|item| item.input.name == "linear").unwrap();
    assert_eq!(linear.input.headers[0].name, "Authorization");
    assert_eq!(linear.input.headers[0].value.as_deref(), Some("Bearer lin_123"));
    assert!(linear.input.headers[0].secret);
    assert_eq!(found.iter().find(|item| item.input.name == "docs").unwrap().input.args, vec!["--stdio".to_owned()]);
}

#[test]
fn importing_adds_servers_switched_off_once_and_skips_duplicates() {
    let dir = Dir::new("import");
    fs::create_dir_all(dir.0.join(".cursor")).unwrap();
    fs::write(dir.0.join(".claude.json"), r#"{ "mcpServers": { "github": { "command": "npx", "args": ["gh"], "env": { "GITHUB_TOKEN": "ghp" } } } }"#).unwrap();
    fs::write(dir.0.join(".cursor").join("mcp.json"), r#"{ "mcpServers": { "github-again": { "command": "npx", "args": ["gh"] } } }"#).unwrap();
    let vault = MemoryVault::default();
    let mut store = Store::load(dir.0.join("data").join("mcp-servers.json"));
    let no_env = |_: &str| None;
    let (candidates, skipped, sources) = collect(&dir.0, None, &no_env);
    assert_eq!(sources, vec!["claude-code".to_owned(), "cursor".to_owned()]);
    let result = apply(&mut store, &vault, candidates, skipped, sources).unwrap();
    assert_eq!(result.added, vec!["github".to_owned()]);
    assert_eq!(result.skipped, vec!["github-again".to_owned()]);
    let view = &store.views()[0];
    assert!(!view.enabled);
    assert_eq!(view.source.as_deref(), Some("claude-code"));
    assert!(usable_servers(&store, "@acme/agent").servers.is_empty());
    assert_eq!(vault.names(), vec!["github/env/GITHUB_TOKEN".to_owned()]);
    let file = fs::read_to_string(dir.0.join("data").join("mcp-servers.json")).unwrap();
    assert!(!file.contains("ghp"));
    let (again, skipped, sources) = collect(&dir.0, None, &no_env);
    assert!(apply(&mut store, &vault, again, skipped, sources).unwrap().added.is_empty());
}
