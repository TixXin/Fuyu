use std::path::PathBuf;

use serde::Deserialize;

use crate::commands::{CommandError, CommandTable};

use super::{
    displays_awake,
    download_mirrors::{self, SaveGithubMirrorsInput},
    keep_awake_service,
    power_mode::{self, PowerMode},
    settings_backup, todo_export,
    update_backup::{
        self,
        rollback::{self, Rollback},
        store as backup_store,
    },
};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct EmptyParams {}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SetPowerRuntimeStateParams {
    mode: PowerMode,
    active: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SaveGithubMirrorsParams {
    input: SaveGithubMirrorsInput,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SaveTodoMarkdownParams {
    directory: String,
    date: String,
    content: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SaveSettingsBackupParams {
    file_name: String,
    content: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct KeepAwakeManualParams {
    enabled: bool,
    #[serde(default)]
    duration_minutes: Option<u32>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct KeepAwakePolicyParams {
    agent_active: bool,
    keep_display: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RollbackParams {
    #[serde(flatten)]
    versions: Rollback,
    local_storage: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RestoreBackupParams {
    id: String,
    #[serde(default)]
    from_version: String,
    #[serde(default)]
    local_storage: Option<String>,
    #[serde(default)]
    rollback: Option<RollbackParams>,
}

pub fn register(table: &mut CommandTable, home: PathBuf) -> Result<(), String> {
    table.register_typed("get_system_low_power_mode", |_: EmptyParams, _| {
        Ok(power_mode::read_system_low_power_mode())
    })?;

    table.register_typed("get_displays_awake", |_: EmptyParams, _| Ok(displays_awake::displays_awake()))?;

    table.register_typed("set_power_runtime_state", |params: SetPowerRuntimeStateParams, _| {
        power_mode::apply_runtime(params.mode, params.active);
        Ok(())
    })?;

    let mirrors_path = home.join(download_mirrors::FILE_NAME);
    let read_path = mirrors_path.clone();
    table.register_typed("get_github_mirrors", move |_: EmptyParams, _| {
        let settings = download_mirrors::load_file(&read_path);
        Ok(download_mirrors::build_view(&settings))
    })?;

    table.register_typed("save_github_mirrors", move |params: SaveGithubMirrorsParams, _| {
        let mut settings = download_mirrors::load_file(&mirrors_path);
        settings.enabled = params.input.enabled;
        settings.mode = params.input.mode;
        settings.fixed_id = params.input.fixed_id;
        let normalized = download_mirrors::normalize_settings(settings);
        download_mirrors::save_file(&mirrors_path, &normalized).map_err(CommandError::failed)?;
        Ok(download_mirrors::build_view(&normalized))
    })?;

    table.register_typed("save_todo_markdown", |params: SaveTodoMarkdownParams, _| {
        todo_export::save_todo_markdown(params.directory, params.date, params.content)
            .map_err(CommandError::failed)
    })?;

    table.register_typed("save_settings_backup", |params: SaveSettingsBackupParams, _| {
        settings_backup::save_settings_backup(params.file_name, params.content).map_err(CommandError::from)
    })?;

    table.register_typed("get_legacy_todo_save_directory", |_: EmptyParams, _| {
        todo_export::legacy_default_directory()
            .map(|path| path.to_string_lossy().to_string())
            .map_err(CommandError::failed)
    })?;

    table.register_typed("get_keep_awake_state", |_: EmptyParams, _| Ok(keep_awake_service::global().state()))?;

    table.register_typed("set_keep_awake_manual", |params: KeepAwakeManualParams, _| {
        keep_awake_service::global()
            .set_manual(params.enabled, params.duration_minutes)
            .map_err(CommandError::failed)
    })?;

    table.register_typed("set_keep_awake_policy", |params: KeepAwakePolicyParams, _| {
        keep_awake_service::global()
            .set_agent_policy(params.agent_active, params.keep_display)
            .map_err(CommandError::failed)
    })?;

    let list_home = home.clone();
    table.register_typed("update_backup_list", move |_: EmptyParams, _| Ok(backup_store::list(&list_home)))?;

    let cancel_home = home.clone();
    table.register_typed("update_backup_cancel_restore", move |_: EmptyParams, _| {
        backup_store::cancel_restore(&cancel_home).map_err(CommandError::from)
    })?;

    let state_home = home.clone();
    table.register_typed("update_backup_rollback_state", move |_: EmptyParams, _| Ok(rollback::state(&state_home)))?;

    let told_home = home.clone();
    table.register_typed("update_backup_page_not_put_back", move |_: EmptyParams, _| {
        update_backup::page_not_put_back(&told_home);
        Ok(())
    })?;

    let confirmed_home = home.clone();
    table.register_typed("update_backup_confirm_put_back", move |_: EmptyParams, _| {
        update_backup::confirm_put_back(&confirmed_home);
        Ok(())
    })?;

    table.register_typed("update_backup_restore", move |params: RestoreBackupParams, _| {
        match &params.rollback {
            Some(asked) => rollback::prepare(&home, &params.id, &asked.versions, &asked.local_storage),
            None => rollback::prepare_restore(&home, &params.id, &params.from_version, params.local_storage.as_deref()),
        }
        .map_err(CommandError::from)
    })?;

    Ok(())
}
