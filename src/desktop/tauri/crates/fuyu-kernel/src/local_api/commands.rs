use serde::Deserialize;

use super::{activities, ask, bridge, info, plugin_tools, reset_token, BridgeResponse};
use crate::commands::{CommandError, CommandTable};

#[derive(Deserialize)]
struct EmptyParams {}

#[derive(Deserialize)]
struct RequestAnswer {
    id: u64,
    response: BridgeResponse,
}

#[derive(Deserialize)]
struct ActivityPress {
    sender: String,
    id: String,
    button: String,
}

#[derive(Deserialize)]
struct AskAnswer {
    id: u64,
    #[serde(default)]
    option: Option<String>,
    #[serde(default)]
    text: Option<String>,
}

#[derive(Deserialize)]
struct AskClose {
    id: u64,
    declined: bool,
}

pub fn close_ask(id: u64, declined: bool) -> Result<(), String> {
    if declined {
        ask::decline(id)
    } else {
        ask::dismiss(id)
    }
}

pub fn register(table: &mut CommandTable) -> Result<(), String> {
    table.register_typed("answer_local_api_request", |params: RequestAnswer, _| {
        bridge::complete(params.id, params.response);
        Ok(())
    })?;
    table.register_typed("get_local_api_activities", |_: EmptyParams, _| Ok(activities::island_list()))?;
    table.register_typed("press_local_api_activity", |params: ActivityPress, _| {
        activities::press(&params.sender, &params.id, &params.button).map_err(CommandError::failed)
    })?;
    table.register_typed("get_local_api_asks", |_: EmptyParams, _| Ok(ask::island_list()))?;
    table.register_typed("answer_local_api_ask", |params: AskAnswer, _| {
        ask::answer(params.id, params.option.as_deref(), params.text.as_deref()).map_err(CommandError::failed)
    })?;
    table.register_typed("close_local_api_ask", |params: AskClose, _| {
        close_ask(params.id, params.declined).map_err(CommandError::failed)
    })?;
    table.register_typed("get_local_api_plugin_tools", |_: EmptyParams, _| {
        plugin_tools::for_settings().map_err(CommandError::failed)
    })?;
    table.register_typed("get_local_api_info", |_: EmptyParams, _| info().map_err(CommandError::failed))?;
    table.register_typed("reset_local_api_token", |_: EmptyParams, _| reset_token().map_err(CommandError::failed))?;
    Ok(())
}
