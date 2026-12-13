use std::path::PathBuf;

use serde::Deserialize;

use crate::commands::{CommandError, CommandTable};

use super::{
    download_mirrors::{self, SaveGithubMirrorsInput},
    power_mode::{self, PowerMode},
    settings_backup, todo_export,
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

pub fn register(table: &mut CommandTable, home: PathBuf) -> Result<(), String> {
    table.register_typed("get_system_low_power_mode", |_: EmptyParams, _| {
        Ok(power_mode::read_system_low_power_mode())
    })?;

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

    Ok(())
}
