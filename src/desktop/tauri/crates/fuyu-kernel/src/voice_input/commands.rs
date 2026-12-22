use std::{path::PathBuf, sync::Arc};

use fuyu_base::user_error::UserError;
use serde::Deserialize;

use crate::{
    commands::{CommandError, CommandTable},
    events::EventSink,
};

use super::{
    download, engine,
    model::{self, VoiceModelStatus},
    session::{self, Purpose},
};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct EmptyParams {}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ToggleParams {
    #[serde(default)]
    purpose: Option<Purpose>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CancelParams {
    #[serde(default)]
    purpose: Option<Purpose>,
    #[serde(default)]
    recording: Option<u64>,
}

pub fn delete_model(root: &std::path::Path) -> Result<VoiceModelStatus, UserError> {
    if download::is_downloading() {
        return Err(UserError::new("voiceInput.downloadBusy", "The speech model is already downloading."));
    }
    session::cancel(None, None);
    engine::unload();
    model::remove(root)?;
    Ok(model::status(root, false))
}

pub fn register(table: &mut CommandTable, home: PathBuf, events: Arc<dyn EventSink>) -> Result<(), String> {
    let root = model::root_dir_in(&home);

    table.register_typed("voice_input_state", |_: EmptyParams, _| Ok(session::current()))?;

    let toggle_root = root.clone();
    let toggle_events = Arc::clone(&events);
    table.register_typed("voice_input_toggle", move |params: ToggleParams, _| {
        session::toggle(Ok(toggle_root.clone()), Arc::clone(&toggle_events), params.purpose)
            .map_err(CommandError::from)
    })?;

    table.register_typed("voice_input_cancel", |params: CancelParams, _| {
        session::cancel(params.purpose, params.recording);
        Ok(())
    })?;

    let status_root = root.clone();
    table.register_typed("voice_input_model_status", move |_: EmptyParams, _| {
        Ok(model::status(&status_root, download::is_downloading()))
    })?;

    table.register_typed("voice_input_cancel_download", |_: EmptyParams, _| {
        download::cancel();
        Ok(())
    })?;

    table.register_typed("voice_input_delete_model", move |_: EmptyParams, _| {
        delete_model(&root).map_err(CommandError::from)
    })?;

    Ok(())
}
