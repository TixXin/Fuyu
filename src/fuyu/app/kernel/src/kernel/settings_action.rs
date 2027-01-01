mod gesture;

use fuyu_api::{BoxFuture, Command, Failure, SettingsBlock};

use crate::{Kernel, PluginState, unit::{Question, SettingsAction}};

impl Kernel {
    pub fn settings_action_for(
        &self,
        plugin: &str,
        expected: &PluginState,
        block: &SettingsBlock,
        command: &Command,
    ) -> BoxFuture<'static, Result<Vec<u8>, Failure>> {
        let request = SettingsAction::capture(&self.0, plugin, expected, block, command);
        let kernel = self.downgrade();
        Box::pin(async move {
            let (plugin, action) = request?;
            let kernel = kernel.upgrade().ok_or_else(SettingsAction::stale)?;
            let answer = kernel.question(&plugin, Question::SettingsAction(action.clone())).await?;
            action.target(&kernel.0, &plugin)?;
            Ok(answer)
        })
    }
}
