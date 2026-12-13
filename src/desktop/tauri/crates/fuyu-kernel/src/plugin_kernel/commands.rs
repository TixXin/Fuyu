use std::path::PathBuf;

use plugin_base::{official_download, DownloadError, ImportError};
use serde::Deserialize;
use serde_json::json;

use crate::{
    commands::{CommandError, CommandTable},
    events::Target,
    runtime::KernelEnv,
};

use super::{
    node_import, notifications, plugin_id_list::PluginIdList, plugin_link,
    system_control_grants::{self, GrantStore, SystemControlScope},
    v2_migration,
};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct EmptyParams {}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct DismissV2MigrationParams {
    target: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SetPluginSystemGrantParams {
    plugin_id: String,
    scope: SystemControlScope,
    granted: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PluginIdParams {
    plugin_id: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SetPluginNotificationsParams {
    plugin_id: String,
    enabled: bool,
}

pub fn register(table: &mut CommandTable, home: PathBuf, env: KernelEnv) -> Result<(), String> {
    let scan_home = home.clone();
    table.register_typed("get_v2_plugin_migration", move |_: EmptyParams, _| {
        Ok(v2_migration::migrate_and_scan(&scan_home))
    })?;

    let dismiss_home = home.clone();
    let dismiss_env = env.clone();
    table.register_typed("dismiss_v2_plugin_migration", move |params: DismissV2MigrationParams, _| {
        let snapshot = v2_migration::dismiss(&dismiss_home, &params.target)?;
        if let Ok(payload) = serde_json::to_value(&snapshot) {
            dismiss_env.events.send(Target::Everywhere, v2_migration::CHANGED_EVENT, payload);
        }
        Ok(snapshot)
    })?;

    table.register_typed("get_plugin_host_node_archive", |_: EmptyParams, _| {
        let download = official_download(None).map_err(|error| match error {
            DownloadError::Unsupported { os, arch } => {
                CommandError::from(node_import::map_import_error(ImportError::Unsupported { os, arch }))
            }
            other => CommandError::failed(format!("Could not read Node.js archive metadata: {other}")),
        })?;
        Ok(node_import::guide_from(&download))
    })?;

    let grants_path = home.join(system_control_grants::GRANTS_FILE_NAME);
    let read_grants_path = grants_path.clone();
    table.register_typed("get_plugin_system_grants", move |_: EmptyParams, ctx| {
        if let Some(caller) = ctx.caller.as_deref() {
            system_control_grants::authorize_read_window(caller, false).map_err(CommandError::bad_params)?;
        }
        Ok(GrantStore::load(read_grants_path.clone()).list())
    })?;

    let set_grants_path = grants_path.clone();
    let set_grants_env = env.clone();
    table.register_typed("set_plugin_system_grant", move |params: SetPluginSystemGrantParams, ctx| {
        if let Some(caller) = ctx.caller.as_deref() {
            system_control_grants::authorize_grant_window(caller, params.granted).map_err(CommandError::bad_params)?;
        }
        let mut store = GrantStore::load(set_grants_path.clone());
        store
            .set_scope(&params.plugin_id, params.scope, params.granted, system_control_grants::unix_millis())
            .map_err(CommandError::failed)?;
        let list = store.list();
        if let Ok(payload) = serde_json::to_value(&list) {
            set_grants_env
                .events
                .send(Target::Everywhere, system_control_grants::GRANTS_CHANGED_EVENT, payload);
        }
        Ok(list)
    })?;

    let revoke_grants_env = env.clone();
    table.register_typed("revoke_plugin_system_grants", move |params: PluginIdParams, ctx| {
        if let Some(caller) = ctx.caller.as_deref() {
            system_control_grants::authorize_grant_window(caller, false).map_err(CommandError::bad_params)?;
        }
        let mut store = GrantStore::load(grants_path.clone());
        let cleared = store.clear(&params.plugin_id).map_err(CommandError::failed)?;
        if cleared {
            if let Ok(payload) = serde_json::to_value(store.list()) {
                revoke_grants_env
                    .events
                    .send(Target::Everywhere, system_control_grants::GRANTS_CHANGED_EVENT, payload);
            }
        }
        Ok(cleared)
    })?;

    let mutes_path = home.join(notifications::MUTES_FILE_NAME);
    let read_mutes_path = mutes_path.clone();
    table.register_typed("get_plugin_notification_mutes", move |_: EmptyParams, ctx| {
        if let Some(caller) = ctx.caller.as_deref() {
            notifications::authorize_window(caller).map_err(CommandError::bad_params)?;
        }
        Ok(PluginIdList::load(read_mutes_path.clone()).ids())
    })?;

    let mutes_env = env.clone();
    table.register_typed("set_plugin_notifications_enabled", move |params: SetPluginNotificationsParams, ctx| {
        if let Some(caller) = ctx.caller.as_deref() {
            notifications::authorize_window(caller).map_err(CommandError::bad_params)?;
        }
        let mut list = PluginIdList::load(mutes_path.clone());
        let changed = list
            .set(&params.plugin_id, !params.enabled, system_control_grants::unix_millis())
            .map_err(CommandError::failed)?;
        let ids = list.ids();
        if changed {
            mutes_env.events.send(Target::Everywhere, notifications::MUTES_CHANGED_EVENT, json!(ids));
        }
        Ok(ids)
    })?;

    let approvals_path = home.join(plugin_link::APPROVALS_FILE_NAME);
    let read_approvals_path = approvals_path.clone();
    table.register_typed("get_plugin_link_approvals", move |_: EmptyParams, ctx| {
        if let Some(caller) = ctx.caller.as_deref() {
            plugin_link::authorize_window(caller).map_err(CommandError::bad_params)?;
        }
        Ok(PluginIdList::load(read_approvals_path.clone()).ids())
    })?;

    let approvals_env = env;
    table.register_typed("revoke_plugin_link_approval", move |params: PluginIdParams, ctx| {
        if let Some(caller) = ctx.caller.as_deref() {
            plugin_link::authorize_window(caller).map_err(CommandError::bad_params)?;
        }
        let mut list = PluginIdList::load(approvals_path.clone());
        let changed = list
            .set(&params.plugin_id, false, system_control_grants::unix_millis())
            .map_err(CommandError::failed)?;
        let ids = list.ids();
        if changed {
            approvals_env
                .events
                .send(Target::Everywhere, plugin_link::APPROVALS_CHANGED_EVENT, json!(ids));
        }
        Ok(ids)
    })?;

    Ok(())
}
