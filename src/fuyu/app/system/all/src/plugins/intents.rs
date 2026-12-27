use std::sync::Arc;

use app_system_base::blob::Blobs;
use fuyu_contracts_plugins::intents::{Choices, Dispatch, Find, Intents, Payload, Receipt, Target};
pub(super) use fuyu_contracts_plugins::intents::IntentsV1;
use fuyu_system_base::{Caller, Failure};

use super::{Answer, Desk};

pub(super) struct Delivery {
    desk: Arc<Desk>,
    blobs: Option<Blobs>,
    choices: Choices,
}

impl Delivery {
    pub(super) fn new(desk: Arc<Desk>, blobs: Option<Blobs>) -> Self {
        Self { desk, blobs, choices: Choices::default() }
    }

    pub(super) fn forget(&self, plugin: &str) {
        self.choices.forget(plugin);
    }
}

impl Intents for Delivery {
    fn find(&self, caller: Caller, query: Find) -> Answer<'_, Vec<Target>> {
        Box::pin(async move {
            query.check()?;
            let kernel = self.desk.kernel()?;
            let locale = kernel.locale();
            let kind = query.kind.name();
            let commands = kernel.receivers(|command| command.accepts.iter().any(|item| item == kind));
            let targets = commands.into_iter()
                .filter(|(plugin, _)| !caller.path.contains(plugin))
                .map(|(plugin, command)| Target {
                    plugin: plugin.to_string(),
                    command: command.id,
                    title: command.title.get(&locale).to_owned(),
                    ticket: 0,
                }).collect();
            Ok(self.choices.offer(caller.plugin().unwrap_or_default(), query, targets))
        })
    }

    fn dispatch(&self, caller: Caller, request: Dispatch) -> Answer<'_, Receipt> {
        Box::pin(async move {
            let kernel = self.desk.kernel()?;
            let owner = caller.plugin().unwrap_or_default();
            let (receipt, kind) = self.choices.take(owner, &request)?;
            let input = serde_json::to_value(&request.payload)
                .map_err(|e| Failure::new(Failure::BAD_PARAMS, e.to_string()))?;
            let _loan = match request.payload {
                Payload::Image(id) => {
                    let blobs = self.blobs.as_ref().ok_or_else(|| Failure::new(Failure::NOT_READY, "blob/v1"))?;
                    Some(blobs.lend_for_command(owner, id, &receipt.plugin).map_err(Failure::from)?)
                }
                _ => None,
            };
            kernel.dispatch(&receipt.plugin, &receipt.command, kind.name(), input, caller).await?;
            Ok(receipt)
        })
    }
}
