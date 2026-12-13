use std::{
    path::PathBuf,
    sync::{Arc, Mutex, PoisonError},
};

use fuyu_base::user_error::UserError;
use serde::Deserialize;
use serde_json::json;

use crate::{
    commands::{CommandContext, CommandError, CommandTable},
    events::{EventSink, Target},
};

use super::{import, McpServerInput, Store, Vault, HOST_CHANGED_EVENT};

const SETTINGS_WINDOW_LABEL: &str = "settings";

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct EmptyParams {}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SaveMcpServerParams {
    server: McpServerInput,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct DeleteMcpServerParams {
    id: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SetMcpServerGrantParams {
    plugin_id: String,
    server_id: String,
    granted: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RevokeMcpServerGrantsParams {
    plugin_id: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GetMcpAuditParams {
    #[serde(default)]
    plugin_id: Option<String>,
}

#[derive(Clone)]
pub struct McpCommandEnv {
    pub store: Arc<Mutex<Store>>,
    pub vault: Arc<dyn Vault + Send + Sync>,
    pub events: Arc<dyn EventSink>,
    pub real_home: Arc<dyn Fn() -> Option<PathBuf> + Send + Sync>,
}

fn require_settings(ctx: &CommandContext) -> Result<(), CommandError> {
    if ctx.caller.as_deref() == Some(SETTINGS_WINDOW_LABEL) {
        Ok(())
    } else {
        Err(CommandError::from(UserError::new(
            "mcp.window",
            "Only the settings window can change MCP servers.",
        )))
    }
}

fn emit_changed(events: &Arc<dyn EventSink>) {
    events.send(Target::PluginHost, HOST_CHANGED_EVENT, json!({}));
}

fn with_store<T>(store: &Mutex<Store>, read: impl FnOnce(&mut Store) -> T) -> T {
    let mut guard = store.lock().unwrap_or_else(PoisonError::into_inner);
    read(&mut guard)
}

pub fn register(table: &mut CommandTable, env: McpCommandEnv) -> Result<(), String> {
    let store = Arc::clone(&env.store);
    table.register_typed("get_mcp_servers", move |_: EmptyParams, ctx| {
        require_settings(ctx)?;
        Ok(with_store(&store, |state| state.views()))
    })?;

    let store = Arc::clone(&env.store);
    let vault = Arc::clone(&env.vault);
    let events = Arc::clone(&env.events);
    table.register_typed("save_mcp_server", move |params: SaveMcpServerParams, ctx| {
        require_settings(ctx)?;
        let views = with_store(&store, |state| {
            state
                .save_server(vault.as_ref(), params.server, None)
                .map(|_| state.views())
        })?;
        emit_changed(&events);
        Ok(views)
    })?;

    let store = Arc::clone(&env.store);
    let vault = Arc::clone(&env.vault);
    let events = Arc::clone(&env.events);
    table.register_typed("delete_mcp_server", move |params: DeleteMcpServerParams, ctx| {
        require_settings(ctx)?;
        let views = with_store(&store, |state| {
            state
                .delete_server(vault.as_ref(), &params.id)
                .map(|_| state.views())
        })?;
        emit_changed(&events);
        Ok(views)
    })?;

    let store = Arc::clone(&env.store);
    let vault = Arc::clone(&env.vault);
    let events = Arc::clone(&env.events);
    let real_home = Arc::clone(&env.real_home);
    table.register_typed("import_mcp_servers", move |_: EmptyParams, ctx| {
        require_settings(ctx)?;
        let home = real_home()
            .ok_or_else(|| UserError::new("mcp.home", "Could not find the home folder."))?;
        let codex_home = std::env::var_os("CODEX_HOME")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute());
        let read_env = |name: &str| std::env::var(name).ok();
        let (candidates, skipped, sources) = import::collect(&home, codex_home, &read_env);
        let result = with_store(&store, |state| {
            import::apply(state, vault.as_ref(), candidates, skipped, sources)
        })?;
        if !result.added.is_empty() {
            emit_changed(&events);
        }
        Ok(result)
    })?;

    let store = Arc::clone(&env.store);
    let events = Arc::clone(&env.events);
    table.register_typed("set_mcp_server_grant", move |params: SetMcpServerGrantParams, ctx| {
        require_settings(ctx)?;
        let views = with_store(&store, |state| {
            state
                .set_grant(params.plugin_id.trim(), &params.server_id, params.granted)
                .map(|_| state.views())
        })?;
        emit_changed(&events);
        Ok(views)
    })?;

    let store = Arc::clone(&env.store);
    let events = Arc::clone(&env.events);
    table.register_typed(
        "revoke_mcp_server_grants",
        move |params: RevokeMcpServerGrantsParams, ctx| {
            require_settings(ctx)?;
            let (cleared, views) = with_store(&store, |state| {
                state
                    .clear_grants(params.plugin_id.trim())
                    .map(|cleared| (cleared, state.views()))
            })?;
            if cleared {
                emit_changed(&events);
            }
            Ok(views)
        },
    )?;

    let store = Arc::clone(&env.store);
    table.register_typed("get_mcp_audit", move |params: GetMcpAuditParams, ctx| {
        require_settings(ctx)?;
        Ok(with_store(&store, |state| state.audit(params.plugin_id.as_deref())))
    })?;

    Ok(())
}
