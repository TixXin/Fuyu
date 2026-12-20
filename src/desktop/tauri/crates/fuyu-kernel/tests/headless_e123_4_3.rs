#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::{
    collections::HashMap,
    fs,
    path::PathBuf,
    sync::{Arc, Mutex, OnceLock, PoisonError},
};

use fuyu_base::user_error::UserError;
use serde_json::json;

use fuyu_kernel::{
    agent_approval::{
        self,
        commands as approval_commands,
        config::CONFIG_FILE_NAME,
        Audience, Kind, PluginApprovalGrant, ServiceEnv,
    },
    agent_status::{
        commands::{self as status_commands, AgentStatusCommandEnv},
        tide::TIDE_SLOTS,
    },
    commands::{CommandContext, CommandTable},
    events::{RecordedEvents, Target},
    mcp_client::{
        commands::{self as mcp_commands, McpCommandEnv},
        Store as McpStore, Vault as McpVault, FILE_NAME as MCP_FILE_NAME, HOST_CHANGED_EVENT,
    },
    phone_push::{
        commands::{self as push_commands, PhonePushCommandEnv},
        BarkVault,
    },
};

fn temp_dir(name: &str) -> std::io::Result<PathBuf> {
    let dir = std::env::temp_dir().join(format!(
        "fuyu-kernel-headless-e123-4-3-{name}-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

#[derive(Default)]
struct MemoryBarkVault {
    key: Mutex<Option<String>>,
}

impl BarkVault for MemoryBarkVault {
    fn read(&self) -> Result<Option<String>, UserError> {
        Ok(self.key.lock().unwrap_or_else(PoisonError::into_inner).clone())
    }

    fn write(&self, key: &str) -> Result<(), UserError> {
        *self.key.lock().unwrap_or_else(PoisonError::into_inner) = Some(key.to_owned());
        Ok(())
    }

    fn delete(&self) -> Result<(), UserError> {
        *self.key.lock().unwrap_or_else(PoisonError::into_inner) = None;
        Ok(())
    }
}

#[derive(Default)]
struct MemoryMcpVault {
    secrets: Mutex<HashMap<(String, String), String>>,
}

impl McpVault for MemoryMcpVault {
    fn get(&self, service: &str, name: &str) -> Result<Option<String>, String> {
        Ok(self
            .secrets
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&(service.to_owned(), name.to_owned()))
            .cloned())
    }

    fn set(&self, service: &str, name: &str, value: &str) -> Result<(), String> {
        self.secrets
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert((service.to_owned(), name.to_owned()), value.to_owned());
        Ok(())
    }

    fn delete(&self, service: &str, name: &str) -> Result<(), String> {
        self.secrets
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&(service.to_owned(), name.to_owned()));
        Ok(())
    }
}

struct HeadlessAudience;

impl Audience for HeadlessAudience {
    fn island_open(&self) -> bool {
        true
    }

    fn wanted(&self) -> bool {
        true
    }

    fn others_can_answer(&self, _kind: Kind) -> bool {
        false
    }
}

fn ensure_approval_initialized() -> Arc<Mutex<Vec<Vec<PluginApprovalGrant>>>> {
    type GrantsLog = (PathBuf, Arc<Mutex<Vec<Vec<PluginApprovalGrant>>>>);
    static GRANTS_LOG: OnceLock<GrantsLog> =
        OnceLock::new();
    let (_, log) = GRANTS_LOG.get_or_init(|| {
        let dir = temp_dir("approval").expect("create approval temp dir");
        let log = Arc::new(Mutex::new(Vec::new()));
        let log_sink = Arc::clone(&log);
        agent_approval::init_service(ServiceEnv {
            config_path: dir.join(CONFIG_FILE_NAME),
            resolve_port: Box::new(|saved, preferred| if saved > 0 { saved } else { preferred }),
            switched_on: || true,
            dev_lane: || None,
            real_home: || None,
            yielding: || false,
            audience: Arc::new(HeadlessAudience),
            on_notification: Arc::new(|_| {}),
            emit_grants: Arc::new(move |grants| {
                log_sink
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .push(grants);
            }),
            emit_plugin_host: Arc::new(|_, _| {}),
        })
        .expect("init headless approval service");
        (dir, log)
    });
    Arc::clone(log)
}

#[test]
fn headless_phone_push_commands_roundtrip_and_validate_keys() {
    let vault = Arc::new(MemoryBarkVault::default());
    let mut table = CommandTable::new();
    push_commands::register(&mut table, PhonePushCommandEnv::new(vault.clone(), "Fuyu/test"))
        .expect("register phone_push commands");

    assert_eq!(table.call("has_bark_key", json!({})).expect("has_bark_key"), json!(false));

    let bad_key = table
        .call("save_bark_key", json!({ "key": "has space" }))
        .expect_err("reject invalid bark key");
    assert_eq!(bad_key.code, "bark.key");

    let missing_key = table
        .call(
            "send_bark_push",
            json!({ "server": "", "title": "hi", "body": "there", "group": "Fuyu" }),
        )
        .expect_err("missing bark key fails before network");
    assert_eq!(missing_key.code, "bark.noKey");

    table
        .call("save_bark_key", json!({ "key": "https://api.day.app/abcDEF123/test" }))
        .expect("save bark key");
    assert_eq!(table.call("has_bark_key", json!({})).expect("has saved key"), json!(true));
    assert_eq!(vault.read().expect("vault read").as_deref(), Some("abcDEF123"));

    let bad_scheme = table
        .call(
            "send_bark_push",
            json!({ "server": "ftp://example.com", "title": "hi", "body": "there", "group": "Fuyu" }),
        )
        .expect_err("reject non-http bark server");
    assert_eq!(bad_scheme.code, "bark.scheme");

    table.call("delete_bark_key", json!({})).expect("delete bark key");
    assert_eq!(table.call("has_bark_key", json!({})).expect("deleted key"), json!(false));
    assert!(table.call("is_session_locked", json!({})).expect("session locked").is_boolean());
    let idle = table.call("get_user_idle_seconds", json!({})).expect("idle seconds");
    assert!(idle.is_null() || idle.is_u64());
}

#[test]
fn headless_mcp_client_commands_guard_caller_persist_servers_and_emit_host_events() {
    let dir = temp_dir("mcp").expect("create mcp temp dir");
    let home = dir.join("home");
    fs::create_dir_all(&home).expect("create fake home");

    let store = Arc::new(Mutex::new(McpStore::load_with_service(
        dir.join(MCP_FILE_NAME),
        "com.tixxin.fuyu.mcp.headless-test".to_owned(),
    )));
    let vault = Arc::new(MemoryMcpVault::default());
    let events = Arc::new(RecordedEvents::default());
    let home_for_env = home.clone();

    let mut table = CommandTable::new();
    mcp_commands::register(
        &mut table,
        McpCommandEnv {
            store,
            vault,
            events: events.clone(),
            real_home: Arc::new(move || Some(home_for_env.clone())),
        },
    )
    .expect("register mcp_client commands");

    let rejected = table
        .call_with("get_mcp_servers", json!({}), &CommandContext::with_caller("main"))
        .expect_err("non-settings caller rejected");
    assert_eq!(rejected.code, "mcp.window");

    let settings_ctx = CommandContext::with_caller("settings");
    assert_eq!(
        table
            .call_with("get_mcp_servers", json!({}), &settings_ctx)
            .expect("empty mcp servers"),
        json!([])
    );

    let saved = table
        .call_with(
            "save_mcp_server",
            json!({
                "server": {
                    "name": "Local Docs",
                    "enabled": true,
                    "transport": "http",
                    "url": "https://docs.example.com/mcp",
                    "args": [],
                    "env": [],
                    "headers": [
                        { "name": "Authorization", "secret": true, "value": "Bearer top-secret" }
                    ]
                }
            }),
            &settings_ctx,
        )
        .expect("save mcp server");
    let servers = saved.as_array().expect("servers array");
    assert_eq!(servers.len(), 1);
    let server_id = servers[0]["id"].as_str().expect("server id").to_owned();
    assert_eq!(servers[0]["name"], "Local Docs");

    let emitted = events.take();
    assert_eq!(emitted.len(), 1);
    assert_eq!(emitted[0].0, Target::PluginHost);
    assert_eq!(emitted[0].1, HOST_CHANGED_EVENT);

    let granted = table
        .call_with(
            "set_mcp_server_grant",
            json!({ "pluginId": "com.example.notes", "serverId": server_id, "granted": true }),
            &settings_ctx,
        )
        .expect("grant server to plugin");
    assert_eq!(granted[0]["plugins"], json!(["com.example.notes"]));
    assert_eq!(events.take().len(), 1);

    let revoked = table
        .call_with(
            "revoke_mcp_server_grants",
            json!({ "pluginId": "com.example.notes" }),
            &settings_ctx,
        )
        .expect("revoke plugin grants");
    assert_eq!(revoked[0]["plugins"], json!([]));
    assert_eq!(events.take().len(), 1);

    let audit = table
        .call_with("get_mcp_audit", json!({}), &settings_ctx)
        .expect("read empty audit");
    assert_eq!(audit, json!([]));

    let imported = table
        .call_with("import_mcp_servers", json!({}), &settings_ctx)
        .expect("import from empty home");
    assert_eq!(imported["added"], json!([]));
    assert!(events.take().is_empty());

    let after_delete = table
        .call_with("delete_mcp_server", json!({ "id": server_id }), &settings_ctx)
        .expect("delete mcp server");
    assert_eq!(after_delete, json!([]));
    assert_eq!(events.take().len(), 1);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn headless_agent_approval_commands_enforce_window_labels_and_manage_grants() {
    let grants_log = ensure_approval_initialized();
    grants_log.lock().unwrap_or_else(PoisonError::into_inner).clear();

    let mut table = CommandTable::new();
    approval_commands::register(&mut table).expect("register agent_approval commands");

    table
        .call("set_agent_approval_enabled", json!({ "enabled": true }))
        .expect("enable approval");
    assert_eq!(
        table
            .call("agent_approval_pending", json!({}))
            .expect("pending requests"),
        json!([])
    );

    let unknown_decide = table
        .call(
            "agent_approval_decide",
            json!({ "id": 999_999, "decision": "deny" }),
        )
        .expect_err("unknown approval request id fails");
    assert_eq!(unknown_decide.code, "failed");

    let denied_window = table
        .call_with(
            "set_plugin_approval_grant",
            json!({ "pluginId": "com.example.reviewer", "level": "allow-and-deny" }),
            &CommandContext::with_caller("main"),
        )
        .expect_err("main window cannot grant plugin approval rights");
    assert_eq!(denied_window.code, "failed");

    let settings_ctx = CommandContext::with_caller("settings");
    let granted = table
        .call_with(
            "set_plugin_approval_grant",
            json!({ "pluginId": "com.example.reviewer", "level": "deny-only" }),
            &settings_ctx,
        )
        .expect("settings window grants deny-only");
    assert_eq!(granted["pluginId"], "com.example.reviewer");
    assert_eq!(granted["level"], "deny-only");

    let listed = table
        .call_with("get_plugin_approval_grants", json!({}), &CommandContext::with_caller("main"))
        .expect("main window can read grants");
    assert_eq!(listed.as_array().expect("grants array").len(), 1);

    let audit_denied = table
        .call_with("get_plugin_approval_audit", json!({}), &CommandContext::with_caller("main"))
        .expect_err("main window cannot read plugin approval audit");
    assert_eq!(audit_denied.code, "failed");

    let audit_ok = table
        .call_with("get_plugin_approval_audit", json!({}), &settings_ctx)
        .expect("settings window reads audit");
    assert!(audit_ok.is_array());

    let revoked = table
        .call_with(
            "set_plugin_approval_grant",
            json!({ "pluginId": "com.example.reviewer", "level": null }),
            &CommandContext::with_caller("main"),
        )
        .expect("main window may revoke plugin grant");
    assert!(revoked.is_null());
    assert_eq!(
        grants_log
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .len(),
        2
    );
}

#[test]
fn headless_agent_status_commands_dispatch_without_tauri() {
    let dir = temp_dir("status").expect("create status temp dir");
    let fuyu_home = dir.join("fuyu");
    let agent_home = dir.join("agent");
    let user_home = dir.join("home");
    fs::create_dir_all(user_home.join(".ssh")).expect("create ssh dir");
    fs::write(
        user_home.join(".ssh").join("config"),
        "Host devbox\n  HostName 10.0.0.5\n",
    )
    .expect("write ssh config");

    let events = Arc::new(RecordedEvents::default());
    let home_for_env = user_home.clone();
    let mut env = AgentStatusCommandEnv::new(fuyu_home.clone(), agent_home.clone(), events.clone());
    env.home_dir = Arc::new(move || Ok(home_for_env.clone()));

    let mut table = CommandTable::new();
    status_commands::register(&mut table, env).expect("register agent_status commands");
    assert_eq!(table.names().len(), 42);

    let resets_at = chrono::Utc::now().timestamp_millis() + 60_000;
    let subs = json!([{ "agent": "codex", "window": "sevenDay", "resetsAt": resets_at, "createdAt": 1 }]);
    let saved = table.call("set_quota_reset_subs", json!({ "subs": subs })).expect("set_quota_reset_subs");
    assert_eq!(saved, subs);
    assert_eq!(table.call("get_quota_reset_subs", json!({})).expect("get_quota_reset_subs"), subs);
    assert!(events.take().iter().any(|(_, name, payload)| name == "quota-reset-subs-changed" && payload == &subs));

    let status = table.call("get_agent_status", json!({})).expect("get_agent_status");
    assert!(status["statusPath"].as_str().is_some());

    let cleared = table
        .call("clear_agent_status", json!({ "provider": "codex" }))
        .expect("clear_agent_status");
    assert_eq!(cleared["codex"]["phase"], "idle");

    let ssh_hosts = table.call("list_ssh_hosts", json!({})).expect("list_ssh_hosts");
    assert_eq!(ssh_hosts, json!(["devbox"]));

    let added = table
        .call(
            "add_agent_remote_host",
            json!({ "host": { "name": "workstation", "user": "me", "host": "10.0.0.9", "port": 22 } }),
        )
        .expect("add custom remote host");
    assert_eq!(added.as_array().expect("custom hosts").len(), 1);
    assert_eq!(
        table
            .call("get_agent_custom_hosts", json!({}))
            .expect("get custom hosts")[0]["name"],
        "workstation"
    );
    let removed = table
        .call("remove_agent_remote_host", json!({ "name": "workstation" }))
        .expect("remove custom remote host");
    assert_eq!(removed, json!([]));

    let tide = table.call("get_agent_tide", json!({})).expect("get_agent_tide");
    assert!(tide["day"].as_str().is_some());
    assert_eq!(
        tide["slots"]["claude"]
            .as_array()
            .expect("claude tide slots")
            .len(),
        TIDE_SLOTS
    );

    let token_history = table
        .call("get_agent_token_history", json!({}))
        .expect("get_agent_token_history");
    assert!(token_history["days"].is_array());
    assert!(token_history["scanning"].is_boolean());

    let effort_labels = table
        .call("list_agent_effort_labels", json!({}))
        .expect("list_agent_effort_labels");
    assert_eq!(effort_labels, json!({}));

    let packs = table.call("list_sound_packs", json!({})).expect("list_sound_packs");
    assert_eq!(packs, json!([]));

    let denied_cfg = table
        .call_with(
            "set_agent_config_dir",
            json!({ "provider": "codex", "path": null }),
            &CommandContext::with_caller("main"),
        )
        .expect_err("non-settings caller rejected for config dirs");
    assert_eq!(denied_cfg.code, "internal");

    let cfg_dirs = table
        .call("get_agent_config_dirs", json!({}))
        .expect("get_agent_config_dirs");
    assert!(!cfg_dirs.as_array().expect("config dirs").is_empty());

    let _ = fs::remove_dir_all(&dir);
}
