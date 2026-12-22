use super::*;

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fuyu-mcp-config-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn server() -> McpServer {
    McpServer { command: r"C:\Program Files\Fuyu\bin\fuyu.exe".into(), args: vec!["mcp".into()] }
}

fn read_json(path: &Path) -> Value {
    serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
}

#[test]
fn json_install_keeps_other_servers_and_settings_and_backs_up() {
    let dir = temp_dir("json-keep");
    let path = dir.join(".claude.json");
    fs::write(&path, r#"{ "numStartups": 3, "mcpServers": { "github": { "command": "gh-mcp" } } }"#).unwrap();
    install(McpClient::ClaudeCode, &path, &server()).unwrap();
    let config = read_json(&path);
    assert_eq!(config["numStartups"], 3);
    assert_eq!(config["mcpServers"]["github"], json!({ "command": "gh-mcp" }));
    assert_eq!(config["mcpServers"]["fuyu"], json!({ "type": "stdio", "command": server().command, "args": ["mcp"], "env": {} }));
    assert!(dir.join(".claude.json.fuyu-backup").is_file());
    assert_eq!(state(McpClient::ClaudeCode, &path, Some(&server())), McpState::Installed);

    uninstall(McpClient::ClaudeCode, &path).unwrap();
    let config = read_json(&path);
    assert_eq!(config["mcpServers"], json!({ "github": { "command": "gh-mcp" } }));
    assert_eq!(config["numStartups"], 3);
    assert_eq!(state(McpClient::ClaudeCode, &path, Some(&server())), McpState::Missing);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn json_install_creates_a_missing_file_and_uninstall_leaves_no_file_behind() {
    let dir = temp_dir("json-new");
    let path = dir.join(".cursor").join("mcp.json");
    uninstall(McpClient::Cursor, &path).unwrap();
    assert!(!path.exists());
    install(McpClient::Cursor, &path, &server()).unwrap();
    assert_eq!(read_json(&path), json!({ "mcpServers": { "fuyu": { "command": server().command, "args": ["mcp"] } } }));
    uninstall(McpClient::Cursor, &path).unwrap();
    assert_eq!(fs::read_dir(dir.join(".cursor")).unwrap().count(), 0);

    let mine = "{\n  // 我的\n  \"numStartups\": 3\n}\n";
    fs::write(&path, mine).unwrap();
    install(McpClient::Cursor, &path, &server()).unwrap();
    uninstall(McpClient::Cursor, &path).unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), mine);

    let config = dir.join("config.toml");
    install(McpClient::Codex, &config, &server()).unwrap();
    uninstall(McpClient::Codex, &config).unwrap();
    assert!(!config.exists() && !dir.join("config.toml.fuyu-backup").exists());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn json_entry_pointing_elsewhere_is_other_and_gets_replaced() {
    let dir = temp_dir("json-other");
    let path = dir.join("mcp.json");
    fs::write(&path, r#"{ "mcpServers": { "fuyu": { "command": "npx", "args": ["-y", "fuyu-plugin", "mcp"] } } }"#).unwrap();
    assert_eq!(state(McpClient::Cursor, &path, Some(&server())), McpState::Other);
    install(McpClient::Cursor, &path, &server()).unwrap();
    assert_eq!(state(McpClient::Cursor, &path, Some(&server())), McpState::Installed);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn broken_json_is_left_alone() {
    let dir = temp_dir("json-broken");
    let path = dir.join(".claude.json");
    fs::write(&path, "{ not json").unwrap();
    assert!(install(McpClient::ClaudeCode, &path, &server()).is_err());
    assert!(uninstall(McpClient::ClaudeCode, &path).is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), "{ not json");
    fs::write(&path, r#"{ "mcpServers": [] }"#).unwrap();
    assert!(install(McpClient::ClaudeCode, &path, &server()).is_err());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn codex_block_is_appended_once_and_removed_cleanly() {
    let original = "model = \"gpt-5\"\n\n[mcp_servers.github]\ncommand = \"gh-mcp\"\n";
    let installed = installed_codex(original, &server());
    assert!(installed.starts_with(original.trim_end()));
    assert!(installed.ends_with(
        "# BEGIN Fuyu MCP\n[mcp_servers.fuyu]\ncommand = \"C:\\\\Program Files\\\\Fuyu\\\\bin\\\\fuyu.exe\"\nargs = [\"mcp\"]\ntool_timeout_sec = 630\n# END Fuyu MCP\n"
    ));
    assert_eq!(installed_codex(&installed, &server()), installed);
    assert_eq!(state_codex(&installed, Some(&server())), McpState::Installed);
    assert_eq!(uninstalled_codex(&installed), original);
    assert_eq!(state_codex(original, Some(&server())), McpState::Missing);
}

#[test]
fn codex_replaces_a_hand_written_fuyu_table_and_keeps_crlf() {
    let original = "[mcp_servers.fuyu]\r\ncommand = \"npx\"\r\nargs = [\"-y\", \"fuyu-plugin\", \"mcp\"]\r\n\r\n[mcp_servers.fuyu.env]\r\nA = \"1\"\r\n\r\n[profiles.fast]\r\nmodel = \"o4\"\r\n";
    assert_eq!(state_codex(original, Some(&server())), McpState::Other);
    let installed = installed_codex(original, &server());
    assert!(!installed.contains("npx") && !installed.contains("A = \"1\""));
    assert!(installed.contains("[profiles.fast]\r\nmodel = \"o4\"\r\n\r\n# BEGIN Fuyu MCP\r\n"));
    assert!(!installed.replace("\r\n", "").contains('\n'));
    assert_eq!(installed.matches("[mcp_servers.fuyu]").count(), 1);
    assert_eq!(uninstalled_codex(&installed), "[profiles.fast]\r\nmodel = \"o4\"\r\n");
}

#[test]
fn codex_files_round_trip_on_disk() {
    let dir = temp_dir("codex");
    let path = dir.join("config.toml");
    install(McpClient::Codex, &path, &server()).unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), codex_block(&server()));
    assert!(!dir.join("config.toml.fuyu-backup").exists());
    fs::write(&path, format!("model = \"x\"\n\n{}", codex_block(&server()))).unwrap();
    uninstall(McpClient::Codex, &path).unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "model = \"x\"\n");
    assert!(dir.join("config.toml.fuyu-backup").is_file());
    let untouched = fs::metadata(&path).unwrap().modified().unwrap();
    uninstall(McpClient::Codex, &path).unwrap();
    assert_eq!(fs::metadata(&path).unwrap().modified().unwrap(), untouched);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn the_command_is_looked_up_next_to_the_island() {
    let dir = temp_dir("cli");
    assert_eq!(cli_in(&dir), None);
    let path = if cfg!(windows) { dir.join("bin").join("fuyu.exe") } else { dir.join("fuyu-cli") };
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, "").unwrap();
    assert_eq!(cli_in(&dir), Some(path));
    fs::remove_dir_all(dir).unwrap();
}
