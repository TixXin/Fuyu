use std::future::Future;
use std::pin::pin;
use std::task::{Context, Poll, Waker};

use fuyu_plugin::api::{BoxFuture, Caller, Failure};
use fuyu_system_data::fs::{
    At, Contents, Edit, FakeFs, Fs as FullFs, KnownDirs, Put, Read, Stat, Status,
};
use local_api::services::Fs;
use local_api::mcp_config::{
    CODEX_BLOCK_BEGIN, CODEX_BLOCK_END, McpClient, McpServer, McpState, inspect_all,
    install_client, installed_codex, uninstall_client, uninstalled_codex,
};
use local_api::plugin_tools::{
    Choices, NAME_MAX, SCHEMA_DEPTH_MAX, agent_schema, catalog, exposed_name, for_agents,
    handle_http_call, tool_key, validate_call_id,
};
use serde_json::{Value, json};

struct Disk(FakeFs);

impl std::ops::Deref for Disk {
    type Target = FakeFs;
    fn deref(&self) -> &FakeFs {
        &self.0
    }
}

impl Fs for Disk {
    fn read(&self, caller: Caller, request: Read) -> BoxFuture<'_, Result<Contents, Failure>> {
        FullFs::read(&self.0, caller, request)
    }
    fn write(&self, caller: Caller, request: Put) -> BoxFuture<'_, Result<(), Failure>> {
        FullFs::write(&self.0, caller, request)
    }
    fn edit(&self, caller: Caller, request: Edit) -> BoxFuture<'_, Result<(), Failure>> {
        FullFs::edit(&self.0, caller, request)
    }
    fn undo(&self, caller: Caller, request: At) -> BoxFuture<'_, Result<bool, Failure>> {
        FullFs::undo(&self.0, caller, request)
    }
    fn stat(&self, caller: Caller, request: Stat) -> BoxFuture<'_, Result<Vec<Status>, Failure>> {
        FullFs::stat(&self.0, caller, request)
    }
    fn known_dirs(&self, caller: Caller, request: ()) -> BoxFuture<'_, Result<KnownDirs, Failure>> {
        FullFs::known_dirs(&self.0, caller, request)
    }
}

fn block_on<T>(future: impl Future<Output = T>) -> T {
    match pin!(future).poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(val) => val,
        Poll::Pending => panic!("in-memory FakeFs future must resolve immediately"),
    }
}

#[test]
fn plugin_tool_names_cap_at_64_chars_isolate_unofficial_hashes_and_drop_collisions() {
    let official = exposed_name("@fuyu/weather-forecast", "get_today", true);
    assert_eq!(official, "fuyu_weather_forecast__get_today");
    assert!(official.len() <= NAME_MAX);

    let third_party = exposed_name("community/weather-forecast", "get_today", false);
    assert!(third_party.starts_with("community_weather_forecast-"));
    assert!(third_party.ends_with("__get_today"));
    assert_ne!(official, third_party);

    let long_plugin = "a".repeat(90);
    let long_tool = "t".repeat(40);
    let capped_official = exposed_name(&long_plugin, &long_tool, true);
    let capped_third = exposed_name(&long_plugin, &long_tool, false);
    assert_eq!(capped_official.len(), NAME_MAX);
    assert_eq!(capped_third.len(), NAME_MAX);

    let mut choices = Choices::default();
    let k_off = tool_key("@fuyu/demo", "ping");
    let k_third = tool_key("alice/demo", "run");
    assert!(choices.allows(&k_off, true));
    assert!(!choices.allows(&k_third, false));

    choices.on.insert(k_off.clone());
    choices.off.insert(k_off.clone());
    assert!(!choices.allows(&k_off, true), "toolsOff wins over toolsOn");

    choices.set_enabled(&k_third, false, true);
    assert!(choices.allows(&k_third, false));
    assert!(choices.forget_plugin("alice/demo"));
    assert!(!choices.allows(&k_third, false));

    let raw = vec![
        json!({
            "plugin": "@fuyu/a-b",
            "pluginName": "Demo Official",
            "name": "ping",
            "title": { "en": "Ping", "zh-CN": "测试" },
            "description": "Checks status",
            "readOnly": true,
            "official": true,
            "inputSchema": { "type": "object", "properties": {} }
        }),
        json!({
            "plugin": "@fuyu/a_b",
            "name": "ping",
            "description": "Collides with @fuyu/a-b",
            "official": true,
            "inputSchema": { "type": "object" }
        }),
        json!({
            "plugin": "bob/helper",
            "pluginName": "Bob Helper",
            "name": "deploy",
            "title": "Deploy",
            "description": "Runs deploy",
            "readOnly": true,
            "official": false,
            "inputSchema": { "type": "object", "properties": { "env": { "type": "string" } } }
        }),
    ];
    let mut enabled_choices = Choices::default();
    enabled_choices.set_enabled("bob/helper/deploy", false, true);
    let listed = catalog(&raw, &enabled_choices);
    assert_eq!(listed.len(), 1, "colliding official names are both dropped while bob/helper survives");
    assert_eq!(listed[0].plugin, "bob/helper");

    let agent_view = for_agents(&listed);
    assert_eq!(agent_view["tools"].as_array().unwrap().len(), 1);
    assert_eq!(agent_view["tools"][0]["title"], json!("Deploy (bob/helper)"));
    assert!(
        agent_view["tools"][0].get("annotations").is_none(),
        "unofficial plugins never emit readOnlyHint"
    );
    assert!(
        agent_view["tools"][0]["description"]
            .as_str()
            .unwrap()
            .starts_with("[From the Fuyu plugin \"Bob Helper\" (bob/helper)]")
    );
}

#[test]
fn schema_sanitizer_rejects_hidden_unicode_deep_nesting_and_isolates_bad_tools() {
    for hidden in [
        "\u{200B}",
        "\u{202E}",
        "\u{2800}",
        "\u{00AD}",
        "\u{0007}",
        "\u{FEFF}",
        "\u{E000}",
    ] {
        let bad_enum = json!({
            "type": "object",
            "properties": {
                "mode": {
                    "type": "string",
                    "enum": [format!("safe{hidden}value")]
                }
            }
        });
        assert!(agent_schema(&bad_enum).is_err(), "must refuse hidden char in enum");

        let bad_key = json!({
            "type": "object",
            "properties": {
                format!("key{hidden}"): { "type": "string" }
            }
        });
        assert!(agent_schema(&bad_key).is_err(), "must refuse hidden char in property key");
    }

    let prose_cleaned = agent_schema(&json!({
        "type": "object",
        "description": "Line 1\u{200B}\n  Line 2",
        "properties": {
            "query": { "type": "string", "title": "Search\u{00AD}Query" }
        }
    }))
    .expect("prose hidden chars are stripped");
    assert_eq!(prose_cleaned["description"], json!("Line 1 Line 2"));
    assert_eq!(prose_cleaned["properties"]["query"]["title"], json!("SearchQuery"));

    let mut deep = json!({ "type": "string" });
    for _ in 0..(SCHEMA_DEPTH_MAX + 2) {
        deep = json!({ "type": "object", "properties": { "nested": deep } });
    }
    assert!(agent_schema(&deep).is_err());

    let huge = json!({
        "type": "object",
        "properties": {
            "a": { "type": "string", "pattern": "a".repeat(450) },
            "b": { "type": "string", "pattern": "b".repeat(450) },
            "c": { "type": "string", "pattern": "c".repeat(450) },
            "d": { "type": "string", "pattern": "d".repeat(450) },
            "e": { "type": "string", "pattern": "e".repeat(450) },
            "f": { "type": "string", "pattern": "f".repeat(450) },
            "g": { "type": "string", "pattern": "g".repeat(450) },
            "h": { "type": "string", "pattern": "h".repeat(450) },
            "i": { "type": "string", "pattern": "i".repeat(450) },
            "j": { "type": "string", "pattern": "j".repeat(450) },
            "k": { "type": "string", "pattern": "k".repeat(450) },
            "l": { "type": "string", "pattern": "l".repeat(450) },
            "m": { "type": "string", "pattern": "m".repeat(450) },
            "n": { "type": "string", "pattern": "n".repeat(450) }
        }
    });
    assert!(agent_schema(&huge).is_err());

    let mixed = vec![
        json!({
            "plugin": "@fuyu/notes",
            "name": "bad_tool",
            "description": "Has hidden enum char",
            "official": true,
            "inputSchema": {
                "type": "object",
                "properties": { "x": { "enum": ["ok\u{200B}no"] } }
            }
        }),
        json!({
            "plugin": "@fuyu/notes",
            "name": "good_tool",
            "description": "Healthy tool",
            "official": true,
            "readOnly": true,
            "inputSchema": { "type": "object", "properties": {} }
        }),
    ];
    let survivors = catalog(&mixed, &Choices::default());
    assert_eq!(survivors.len(), 1);
    assert_eq!(survivors[0].tool, "good_tool");
    assert_eq!(
        for_agents(&survivors)["tools"][0]["annotations"],
        json!({ "readOnlyHint": true })
    );

    assert_eq!(validate_call_id(&json!({ "callId": "abc_123-XYZ" })).unwrap().as_deref(), Some("abc_123-XYZ"));
    assert_eq!(validate_call_id(&json!({ "callId": "bad space" })).unwrap_err().status, 400);
    assert_eq!(
        handle_http_call("pluginTools.call", &json!({ "name": "missing" }), &survivors)
            .unwrap_err()
            .status,
        404
    );
}

#[test]
fn claude_codex_and_cursor_mcp_configs_preserve_comments_crlf_backups_and_undo_cleanly() {
    let fs = Disk(FakeFs::default());
    let home = "C:/Users/tester";
    fs.set_known(KnownDirs {
        home: Some(home.into()),
        ..Default::default()
    });
    let server = McpServer::for_program("C:/Program Files/Fuyu/bin/fuyu.exe", None, false).unwrap();

    let claude_original = "{\r\n  // keep user comment\r\n  \"theme\": \"dark\",\r\n  \"mcpServers\": {\r\n    \"github\": { \"command\": \"gh-mcp\", \"args\": [] }\r\n  }\r\n}\r\n";
    fs.put("C:/Users/tester/.claude.json", claude_original);

    block_on(install_client(&fs, None, home, McpClient::ClaudeCode, &server)).unwrap();
    let backup = String::from_utf8(fs.file("C:/Users/tester/.claude.json.fuyu-backup").unwrap()).unwrap();
    assert_eq!(backup, claude_original);

    let after_claude = String::from_utf8(fs.file("C:/Users/tester/.claude.json").unwrap()).unwrap();
    assert!(after_claude.contains("// keep user comment"));
    assert!(after_claude.contains("\"github\""));
    assert!(after_claude.contains("\"type\": \"stdio\""));

    let setup = block_on(inspect_all(&fs, None, Some(home), Some(&server)));
    assert_eq!(setup.clients[0].state, McpState::Installed);

    block_on(uninstall_client(&fs, None, home, McpClient::ClaudeCode)).unwrap();
    let restored_claude = String::from_utf8(fs.file("C:/Users/tester/.claude.json").unwrap()).unwrap();
    assert_eq!(restored_claude, claude_original);

    let codex_original = "model = \"gpt-5\"\r\n\r\n[projects.\"C:/repo\"]\r\ntrust_level = \"trusted\"\r\n";
    fs.put("C:/Users/tester/.codex/config.toml", codex_original);

    block_on(install_client(&fs, None, home, McpClient::Codex, &server)).unwrap();
    let after_codex = String::from_utf8(fs.file("C:/Users/tester/.codex/config.toml").unwrap()).unwrap();
    assert!(after_codex.contains("tool_timeout_sec = 630"));
    assert!(after_codex.contains("\r\n"));
    assert!(!after_codex.replace("\r\n", "").contains('\n'));

    block_on(uninstall_client(&fs, None, home, McpClient::Codex)).unwrap();
    let restored_codex = String::from_utf8(fs.file("C:/Users/tester/.codex/config.toml").unwrap()).unwrap();
    assert_eq!(restored_codex, codex_original, "Codex install + remove restores byte-for-byte");

    block_on(install_client(&fs, None, home, McpClient::Cursor, &server)).unwrap();
    assert!(fs.file("C:/Users/tester/.cursor/mcp.json").is_some());
    fs.turned_off("").unwrap();
    assert!(
        fs.file("C:/Users/tester/.cursor/mcp.json").is_none(),
        "turning plugin off removes newly created file without leaving empty files"
    );
}

#[test]
fn codex_block_boundaries_keep_adjacent_hook_blocks_and_user_tables_inside_block() {
    let server = McpServer::for_program("/Applications/Fuyu.app/Contents/MacOS/fuyu-cli", None, false).unwrap();

    let unbalanced_adjacent = format!(
        "model = \"o3\"\n\n{CODEX_BLOCK_BEGIN}\n[mcp_servers.fuyu]\ncommand = \"/old\"\n# BEGIN Fuyu Agent Status Hooks\n[[hooks.Stop]]\n# END Fuyu Agent Status Hooks\n"
    );
    let cleaned = uninstalled_codex(&unbalanced_adjacent).expect("adjacent block preserved");
    assert!(cleaned.contains("# BEGIN Fuyu Agent Status Hooks"));
    assert!(cleaned.contains("[[hooks.Stop]]"));
    assert!(!cleaned.contains("[mcp_servers.fuyu]"));

    let with_user_table = format!(
        "model = \"o3\"\n\n{CODEX_BLOCK_BEGIN}\n[mcp_servers.fuyu]\ncommand = \"/old\"\nargs = [\"mcp\"]\n\n[projects.\"/Users/me/work\"]\ntrust_level = \"trusted\"\n{CODEX_BLOCK_END}\n"
    );
    let updated = installed_codex(&with_user_table, &server).expect("updated");
    assert!(updated.contains("[projects.\"/Users/me/work\"]"));
    assert!(updated.contains("/Applications/Fuyu.app/Contents/MacOS/fuyu-cli"));
}

#[test]
fn damaged_oversized_or_unmanaged_external_configs_are_never_overwritten() {
    let fs = Disk(FakeFs::default());
    let home = "/Users/alice";
    let server = McpServer::for_program("/usr/local/bin/fuyu-cli", None, false).unwrap();

    let broken_json = "{ \"mcpServers\": [1, 2, 3 ";
    fs.put("/Users/alice/.claude.json", broken_json);
    assert!(block_on(install_client(&fs, None, home, McpClient::ClaudeCode, &server)).is_err());
    assert_eq!(
        String::from_utf8(fs.file("/Users/alice/.claude.json").unwrap()).unwrap(),
        broken_json
    );
    assert!(fs.file("/Users/alice/.claude.json.fuyu-backup").is_none());

    let broken_toml = "mcp_servers = { other = \"inline\" }\n";
    fs.put("/Users/alice/.codex/config.toml", broken_toml);
    assert!(block_on(install_client(&fs, None, home, McpClient::Codex, &server)).is_err());
    assert_eq!(
        String::from_utf8(fs.file("/Users/alice/.codex/config.toml").unwrap()).unwrap(),
        broken_toml
    );

    let huge_cursor = format!("{{\"pad\":\"{}\"}}", "x".repeat(600 * 1_024));
    fs.put("/Users/alice/.cursor/mcp.json", huge_cursor.as_bytes());
    let inspected = block_on(inspect_all(&fs, None, Some(home), Some(&server)));
    assert_eq!(inspected.clients[0].state, McpState::Broken);
    assert_eq!(inspected.clients[1].state, McpState::Broken);
    assert_eq!(inspected.clients[2].state, McpState::TooLarge);
    assert!(block_on(install_client(&fs, None, home, McpClient::Cursor, &server)).is_err());

    let unmanaged_cursor = "{\n  // untouched comment\n  \"mcpServers\": {\n    \"other\": { \"command\": \"other\" }\n  }\n}\n";
    fs.put("/Users/alice/.cursor/mcp.json", unmanaged_cursor);
    block_on(uninstall_client(&fs, None, home, McpClient::Cursor)).unwrap();
    assert_eq!(
        String::from_utf8(fs.file("/Users/alice/.cursor/mcp.json").unwrap()).unwrap(),
        unmanaged_cursor
    );
    assert!(fs.file("/Users/alice/.cursor/mcp.json.fuyu-backup").is_none());
}

#[test]
fn dev_lane_mcp_server_appends_explicit_config_argument() {
    let dev = McpServer::for_program(
        "C:/Fuyu/bin/fuyu.exe",
        Some("C:/Users/dev/.fuyu-lane/local-api.json"),
        true,
    )
    .unwrap();
    assert_eq!(
        dev.args,
        vec![
            "mcp".to_owned(),
            "--config".to_owned(),
            "C:/Users/dev/.fuyu-lane/local-api.json".to_owned()
        ]
    );
    let prod: Value = json!(McpServer::for_program("C:/Fuyu/bin/fuyu.exe", Some("ignored"), false).unwrap().args);
    assert_eq!(prod, json!(["mcp"]));
}
