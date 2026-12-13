use std::sync::Arc;

use serde::Deserialize;

use crate::commands::{CommandError, CommandTable};

use super::{
    config::SyncCategory,
    crypto::commands as crypto_commands,
    engine::SyncService,
    lan::commands as lan_commands,
};

pub const COMMAND_NAMES: [&str; 21] = [
    "get_sync_status",
    "set_sync_config",
    "set_sync_webdav",
    "test_sync_webdav",
    "stop_sync",
    "sync_now",
    "confirm_sync_deletions",
    "enable_sync_encryption",
    "unlock_sync_encryption",
    "change_sync_passphrase",
    "disable_sync_encryption",
    "copy_sync_recovery_key",
    "save_sync_recovery_key",
    "reset_sync_remote",
    "set_sync_lan",
    "get_sync_lan_state",
    "start_sync_lan_pairing",
    "cancel_sync_lan_pairing",
    "join_sync_lan",
    "remove_sync_lan_peer",
    "set_sync_lan_clip_push",
];

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct EmptyParams {}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SetSyncConfigParams {
    #[serde(default)]
    folder: Option<String>,
    #[serde(default)]
    categories: Vec<SyncCategory>,
    #[serde(default)]
    optional_groups: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SetSyncWebdavParams {
    url: String,
    username: String,
    #[serde(default)]
    password: Option<String>,
    #[serde(default)]
    categories: Vec<SyncCategory>,
    #[serde(default)]
    optional_groups: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TestSyncWebdavParams {
    url: String,
    username: String,
    #[serde(default)]
    password: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct StopSyncParams {
    #[serde(default)]
    forget_webdav: Option<bool>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PassphraseParams {
    passphrase: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SecretParams {
    secret: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ChangePassphraseParams {
    current_secret: String,
    new_passphrase: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ResetRemoteParams {
    #[serde(default)]
    passphrase: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SetSyncLanParams {
    #[serde(default)]
    categories: Vec<SyncCategory>,
    #[serde(default)]
    optional_groups: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct JoinSyncLanParams {
    address: String,
    code: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RemoveLanPeerParams {
    fingerprint: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SetLanClipPushParams {
    enabled: bool,
}

pub fn register(table: &mut CommandTable, service: Arc<SyncService>) -> Result<(), String> {
    let svc = Arc::clone(&service);
    table.register_typed("get_sync_status", move |_: EmptyParams, _| Ok(svc.status()))?;

    let svc = Arc::clone(&service);
    table.register_typed("set_sync_config", move |params: SetSyncConfigParams, _| {
        svc.configure(params.folder, params.categories, params.optional_groups)
            .map_err(CommandError::from)
    })?;

    let svc = Arc::clone(&service);
    table.register_typed("set_sync_webdav", move |params: SetSyncWebdavParams, _| {
        svc.configure_webdav(
            params.url,
            params.username,
            params.password,
            params.categories,
            params.optional_groups,
        )
        .map_err(CommandError::from)
    })?;

    let svc = Arc::clone(&service);
    table.register_typed("test_sync_webdav", move |params: TestSyncWebdavParams, _| {
        svc.test_webdav_blocking(&params.url, &params.username, params.password.as_deref())
            .map_err(CommandError::from)
    })?;

    let svc = Arc::clone(&service);
    table.register_typed("stop_sync", move |params: StopSyncParams, _| {
        svc.stop(params.forget_webdav.unwrap_or(false))
            .map_err(CommandError::from)
    })?;

    let svc = Arc::clone(&service);
    table.register_typed("sync_now", move |_: EmptyParams, _| {
        svc.sync_now();
        Ok(())
    })?;

    let svc = Arc::clone(&service);
    table.register_typed("confirm_sync_deletions", move |_: EmptyParams, _| {
        svc.confirm();
        Ok(())
    })?;

    let svc = Arc::clone(&service);
    table.register_typed("enable_sync_encryption", move |params: PassphraseParams, _| {
        crypto_commands::enable(&svc, params.passphrase).map_err(CommandError::from)
    })?;

    let svc = Arc::clone(&service);
    table.register_typed("unlock_sync_encryption", move |params: SecretParams, _| {
        crypto_commands::unlock(&svc, params.secret).map_err(CommandError::from)
    })?;

    let svc = Arc::clone(&service);
    table.register_typed(
        "change_sync_passphrase",
        move |params: ChangePassphraseParams, _| {
            crypto_commands::change_passphrase(&svc, params.current_secret, params.new_passphrase)
                .map_err(CommandError::from)
        },
    )?;

    let svc = Arc::clone(&service);
    table.register_typed("disable_sync_encryption", move |params: SecretParams, _| {
        crypto_commands::disable(&svc, params.secret).map_err(CommandError::from)
    })?;

    let svc = Arc::clone(&service);
    table.register_typed("copy_sync_recovery_key", move |_: EmptyParams, _| {
        crypto_commands::copy_recovery_key(&svc).map_err(CommandError::from)
    })?;

    let svc = Arc::clone(&service);
    table.register_typed("save_sync_recovery_key", move |_: EmptyParams, _| {
        crypto_commands::save_recovery_key(&svc).map_err(CommandError::from)
    })?;

    let svc = Arc::clone(&service);
    table.register_typed("reset_sync_remote", move |params: ResetRemoteParams, _| {
        crypto_commands::reset_remote(&svc, params.passphrase).map_err(CommandError::from)
    })?;

    let svc = Arc::clone(&service);
    table.register_typed("set_sync_lan", move |params: SetSyncLanParams, _| {
        svc.configure_lan(params.categories, params.optional_groups)
            .map_err(CommandError::from)
    })?;

    table.register_typed("get_sync_lan_state", |_: EmptyParams, _| {
        Ok(lan_commands::state())
    })?;

    table.register_typed("start_sync_lan_pairing", |_: EmptyParams, _| {
        lan_commands::start_pairing().map_err(CommandError::from)
    })?;

    table.register_typed("cancel_sync_lan_pairing", |_: EmptyParams, _| {
        Ok(lan_commands::cancel_pairing())
    })?;

    table.register_typed("join_sync_lan", |params: JoinSyncLanParams, _| {
        lan_commands::join(&params.address, &params.code).map_err(CommandError::from)
    })?;

    let svc = Arc::clone(&service);
    table.register_typed("remove_sync_lan_peer", move |params: RemoveLanPeerParams, _| {
        lan_commands::remove_peer(&svc.lan_home(), &params.fingerprint)
            .map_err(CommandError::from)
    })?;

    table.register_typed(
        "set_sync_lan_clip_push",
        |params: SetLanClipPushParams, _| {
            lan_commands::set_clip_push(params.enabled).map_err(CommandError::from)
        },
    )?;

    Ok(())
}
