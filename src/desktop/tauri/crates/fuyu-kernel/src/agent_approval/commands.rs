use serde::Deserialize;

use crate::commands::{CommandError, CommandTable};

use super::{
    decide_user, list_plugin_audit, list_plugin_grants, pending_requests, set_enabled,
    set_plugin_grant, Answers, ApprovalGrantLevel, Decision,
};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct EmptyParams {}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SetEnabledParams {
    enabled: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct DecideParams {
    id: u64,
    decision: Decision,
    #[serde(default)]
    message: Option<String>,
    #[serde(default)]
    answers: Option<Answers>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SetPluginGrantParams {
    plugin_id: String,
    #[serde(default)]
    level: Option<ApprovalGrantLevel>,
}

pub fn register(table: &mut CommandTable) -> Result<(), String> {
    table.register_typed("set_agent_approval_enabled", move |params: SetEnabledParams, _| {
        set_enabled(params.enabled).map_err(CommandError::failed)
    })?;

    table.register_typed("agent_approval_decide", move |params: DecideParams, _| {
        decide_user(params.id, params.decision, params.message, params.answers)
            .map_err(CommandError::failed)
    })?;

    table.register_typed("agent_approval_pending", move |_: EmptyParams, _| {
        pending_requests().map_err(CommandError::failed)
    })?;

    table.register_typed("get_plugin_approval_grants", move |_: EmptyParams, ctx| {
        list_plugin_grants(ctx.caller.as_deref().unwrap_or_default()).map_err(CommandError::failed)
    })?;

    table.register_typed("set_plugin_approval_grant", move |params: SetPluginGrantParams, ctx| {
        set_plugin_grant(
            ctx.caller.as_deref().unwrap_or_default(),
            &params.plugin_id,
            params.level,
        )
        .map_err(CommandError::failed)
    })?;

    table.register_typed("get_plugin_approval_audit", move |_: EmptyParams, ctx| {
        list_plugin_audit(ctx.caller.as_deref().unwrap_or_default()).map_err(CommandError::failed)
    })?;

    Ok(())
}
