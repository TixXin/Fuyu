use std::{path::PathBuf, sync::Arc};

use serde::Deserialize;

use crate::builtins::BuiltinRegistry;
use crate::commands::{CommandError, CommandTable};
use crate::runtime::KernelHooks;

use super::{check_in_home, client, load_snapshot};

const PLUGIN_ID: &str = "claude-usage";

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct EmptyParams {}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CheckParams {
    force: Option<bool>,
}

fn wait<T>(future: impl std::future::Future<Output = T>) -> Result<T, CommandError> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map(|runtime| runtime.block_on(future))
        .map_err(|error| CommandError::failed(format!("could not start the reset feed runtime: {error}")))
}

pub fn register(table: &mut CommandTable, home: PathBuf, builtins: Arc<BuiltinRegistry>, hooks: Arc<dyn KernelHooks>) -> Result<(), String> {
    let dir = home.clone();
    table.register_typed("get_official_reset_feed", move |_: EmptyParams, _| {
        wait(load_snapshot(dir.clone()))?.map_err(CommandError::failed)
    })?;
    table.register_typed("check_official_reset_feed", move |params: CheckParams, _| {
        let manual = params.force.unwrap_or(false);
        let build = {
            let (builtins, hooks) = (Arc::clone(&builtins), Arc::clone(&hooks));
            move || client::build(&builtins.config(PLUGIN_ID), hooks.as_ref())
        };
        wait(check_in_home(home.clone(), manual, build))?.map_err(CommandError::failed)
    })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use serde_json::json;

    use super::register;
    use crate::{builtins::BuiltinRegistry, commands::CommandTable, runtime::DefaultHooks};

    #[test]
    fn the_cached_feed_is_readable_through_the_command_table() {
        let dir = std::env::temp_dir().join(format!("fuyu-reset-feed-table-{}", std::process::id()));
        let mut table = CommandTable::new();
        register(&mut table, dir, Arc::new(BuiltinRegistry::new()), Arc::new(DefaultHooks)).unwrap();
        let snapshot = table.call("get_official_reset_feed", json!({})).unwrap();
        assert_eq!(snapshot["events"], json!([]));
        assert!(table.call("check_official_reset_feed", json!({ "force": "no" })).is_err());
    }
}
