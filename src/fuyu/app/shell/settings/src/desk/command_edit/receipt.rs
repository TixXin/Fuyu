use app_kernel::{KeyError, KeyOutcome};

use super::{CommandKey, Desk, Origin};

impl Desk {
    pub(crate) fn write_command_key(
        &self, original: &CommandKey, key: Option<&str>,
    ) -> Result<(KeyOutcome, Option<CommandKey>), KeyError> {
        let kernel = self.plugin_kernel().ok_or(KeyError::Unavailable)?;
        let Origin::Plugin(owner, expected) = &original.origin else {
            return Err(KeyError::Unavailable);
        };
        let (outcome, saved) = kernel.set_key_if_with_receipt(expected, key)?;
        let receipt = saved.map(|after| {
            let mut receipt = CommandKey::plugin(owner, &after, &self.refused_keys());
            receipt.written_from = Some(expected.clone());
            receipt
        });
        Ok((outcome, original.receipt(outcome, key, receipt)))
    }
}

impl CommandKey {
    pub(crate) fn receipt(
        &self, outcome: KeyOutcome, key: Option<&str>, supplied: Option<Self>,
    ) -> Option<Self> {
        let Origin::Plugin(owner, before) = &self.origin else { return None };
        if outcome != KeyOutcome::Saved || before.override_key() == key {
            return None;
        }
        supplied.filter(|saved| {
            let Origin::Plugin(installed, after) = &saved.origin else { return false };
            saved.written_from.as_ref() == Some(before)
                && owner.same_installation(installed)
                && before.plugin() == after.plugin()
                && before.command() == after.command()
                && before.runtime() == after.runtime()
                && before.default_key() == after.default_key()
                && after.override_key() == key
        })
    }
}
