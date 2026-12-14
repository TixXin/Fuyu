use std::path::Path;

use serde::Deserialize;

use crate::commands::{CommandError, CommandTable};

use super::delivery::{self, ExportRequest};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PathParams {
    path: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ExportParams {
    request: ExportRequest,
}

pub fn register(table: &mut CommandTable) -> Result<(), String> {
    table.register_typed("screen_recording_copy_file", |params: PathParams, _| {
        delivery::copy_file_to_clipboard(Path::new(&params.path)).map_err(CommandError::from)
    })?;

    table.register_typed("screen_recording_export_mp4", |params: ExportParams, _| {
        let range = delivery::validate_trim_range(
            params.request.start_sec,
            params.request.end_sec,
            params.request.duration_sec,
        )
        .map_err(CommandError::from)?;
        delivery::export_mp4(
            Path::new(&params.request.source_path),
            range,
            params.request.destination_path.as_deref().map(Path::new),
        )
        .map_err(CommandError::from)
    })?;

    table.register_typed("screen_recording_export_gif", |params: ExportParams, _| {
        let range = delivery::validate_trim_range(
            params.request.start_sec,
            params.request.end_sec,
            params.request.duration_sec,
        )
        .map_err(CommandError::from)?;
        delivery::export_gif(
            Path::new(&params.request.source_path),
            range,
            params.request.destination_path.as_deref().map(Path::new),
        )
        .map_err(CommandError::from)
    })?;

    table.register_typed("screen_recording_discard", |params: PathParams, _| {
        delivery::discard_recording(Path::new(&params.path), &delivery::cache_dir()).map_err(CommandError::from)
    })?;

    Ok(())
}
