use std::{path::PathBuf, sync::Arc};

use plugin_base::ServeError;
use serde::Deserialize;

use crate::{
    builtins::BuiltinRegistry,
    commands::{CommandError, CommandTable},
};

use super::{
    execute_media_command_in, host, is_source_frontmost_in, players, read_audio_level_in,
    read_media_state_in, read_source_app_in, seek_media_in, service, set_media_volume_in,
    MediaCommand,
};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct EmptyParams {}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TargetParams {
    #[serde(default)]
    target: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct MediaSeekParams {
    position_ms: i64,
    #[serde(default)]
    target: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SetVolumeParams {
    level: f32,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AddCustomPlayerParams {
    id: String,
    #[serde(default)]
    label: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RemoveCustomPlayerParams {
    id: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SourceParams {
    source: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SourceAppParams {
    source: String,
    #[serde(default)]
    icon: Option<bool>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct NowPlayingParams {
    #[serde(default)]
    session_id: Option<String>,
    #[serde(default)]
    include_cover: Option<bool>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct HostSessionParams {
    #[serde(default)]
    session_id: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct HostSeekParams {
    position_ms: i64,
    #[serde(default)]
    session_id: Option<String>,
}

fn from_serve_error(error: ServeError) -> CommandError {
    let status = match error.code.as_str() {
        "bad-params" => Some(400),
        "inactive" => Some(503),
        _ => Some(500),
    };
    CommandError::new(error.code, error.message, status)
}

pub fn register(
    table: &mut CommandTable,
    home: PathBuf,
    builtins: Arc<BuiltinRegistry>,
) -> Result<(), String> {
    let reg = Arc::clone(&builtins);
    table.register_typed("get_media_state", move |params: TargetParams, _| {
        read_media_state_in(&reg, params.target).map_err(CommandError::failed)
    })?;

    let reg = Arc::clone(&builtins);
    table.register_typed("get_audio_level", move |_: EmptyParams, _| {
        read_audio_level_in(&reg).map_err(CommandError::failed)
    })?;

    for (name, command) in [
        ("media_play_pause", MediaCommand::PlayPause),
        ("media_next", MediaCommand::Next),
        ("media_previous", MediaCommand::Previous),
        ("media_toggle_shuffle", MediaCommand::ToggleShuffle),
        ("media_cycle_repeat", MediaCommand::CycleRepeat),
    ] {
        let reg = Arc::clone(&builtins);
        table.register_typed(name, move |params: TargetParams, _| {
            execute_media_command_in(&reg, command, params.target).map_err(CommandError::failed)
        })?;
    }

    let reg = Arc::clone(&builtins);
    table.register_typed("media_seek", move |params: MediaSeekParams, _| {
        seek_media_in(&reg, params.position_ms, params.target).map_err(CommandError::failed)
    })?;

    let reg = Arc::clone(&builtins);
    table.register_typed("media_set_volume", move |params: SetVolumeParams, _| {
        set_media_volume_in(&reg, params.level).map_err(CommandError::failed)
    })?;

    let read_home = home.clone();
    table.register_typed("get_custom_media_players", move |_: EmptyParams, _| {
        players::get_custom_players(&read_home).map_err(CommandError::failed)
    })?;

    let add_home = home.clone();
    table.register_typed("add_custom_media_player", move |params: AddCustomPlayerParams, _| {
        players::add_custom_player(&add_home, &params.id, params.label.as_deref())
            .map_err(CommandError::failed)
    })?;

    table.register_typed("remove_custom_media_player", move |params: RemoveCustomPlayerParams, _| {
        players::remove_custom_player(&home, &params.id).map_err(CommandError::failed)
    })?;

    table.register_typed("list_media_player_candidates", |_: EmptyParams, _| {
        Ok(service::list_candidates())
    })?;

    let reg = Arc::clone(&builtins);
    table.register_typed("get_media_source_app", move |params: SourceAppParams, _| {
        Ok(read_source_app_in(&reg, &params.source, params.icon.unwrap_or(true)))
    })?;

    let reg = Arc::clone(&builtins);
    table.register_typed("is_media_source_frontmost", move |params: SourceParams, _| {
        Ok(is_source_frontmost_in(&reg, &params.source))
    })?;

    let reg = Arc::clone(&builtins);
    table.register_typed("media.nowPlaying", move |params: NowPlayingParams, _| {
        host::now_playing_in(&reg, params.session_id, params.include_cover)
            .map_err(from_serve_error)
    })?;

    let reg = Arc::clone(&builtins);
    table.register_typed("media.sessions", move |_: EmptyParams, _| {
        host::sessions_in(&reg).map_err(from_serve_error)
    })?;

    for (method, command) in [
        ("media.playPause", MediaCommand::PlayPause),
        ("media.next", MediaCommand::Next),
        ("media.previous", MediaCommand::Previous),
    ] {
        let reg = Arc::clone(&builtins);
        table.register_typed(method, move |params: HostSessionParams, _| {
            host::command_in(&reg, command, params.session_id, method).map_err(from_serve_error)
        })?;
    }

    table.register_typed("media.seek", move |params: HostSeekParams, _| {
        host::seek_in(&builtins, params.position_ms, params.session_id).map_err(from_serve_error)
    })?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use serde_json::json;

    use super::register;
    use crate::{builtins::BuiltinRegistry, commands::CommandTable};

    #[test]
    fn registers_all_twenty_one_media_commands_once() {
        let mut table = CommandTable::new();
        let builtins = Arc::new(BuiltinRegistry::new());
        register(&mut table, std::env::temp_dir(), Arc::clone(&builtins)).unwrap();
        assert_eq!(table.names().len(), 21);
        for name in [
            "get_media_state",
            "get_audio_level",
            "media_play_pause",
            "media_next",
            "media_previous",
            "media_toggle_shuffle",
            "media_cycle_repeat",
            "media_seek",
            "media_set_volume",
            "get_custom_media_players",
            "add_custom_media_player",
            "remove_custom_media_player",
            "list_media_player_candidates",
            "get_media_source_app",
            "is_media_source_frontmost",
            "media.nowPlaying",
            "media.sessions",
            "media.playPause",
            "media.next",
            "media.previous",
            "media.seek",
        ] {
            assert!(table.has(name), "{name} missing");
        }
        assert!(register(&mut table, std::env::temp_dir(), builtins).is_err());

        let bad_seek = table
            .call("media.seek", json!({ "positionMs": -5 }))
            .unwrap_err();
        assert_eq!(bad_seek.code, "bad-params");
        assert_eq!(bad_seek.status, Some(400));
    }
}
