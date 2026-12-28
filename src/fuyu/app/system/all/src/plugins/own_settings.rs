use app_kernel::SettingsError;
use fuyu_contracts_plugins::own_settings::{OwnSettings, Patch};
use fuyu_system_base::{Caller, Failure};

use super::{Answer, Desk};

fn why(error: SettingsError) -> Failure {
    let (code, message) = match error {
        SettingsError::NotInstalled => (Failure::NOT_FOUND, "plugin not found".to_owned()),
        SettingsError::Busy => (Failure::NOT_READY, "settings are busy".to_owned()),
        SettingsError::Unavailable => (Failure::NOT_READY, "plugin not available".to_owned()),
        SettingsError::Conflict => (Failure::CONFLICT, "the setting has changed".to_owned()),
        SettingsError::Invalid { key, reason } => (Failure::BAD_PARAMS, format!("setting {key}: {reason:?}")),
        SettingsError::TooLarge { bytes, limit } => (Failure::TOO_LARGE, format!("settings would be {bytes} bytes, the limit is {limit}")),
        SettingsError::ReadFailed => ("io", "settings cannot be read".to_owned()),
        SettingsError::SaveFailed => ("io", "settings cannot be saved".to_owned()),
    };
    Failure::new(code, message)
}

impl OwnSettings for Desk {
    fn patch(&self, caller: Caller, patch: Patch) -> Answer<'_, ()> {
        Box::pin(async move {
            let plugin = caller.plugin()
                .ok_or_else(|| Failure::new(Failure::UNSUPPORTED, "only a plugin has settings of its own"))?;
            let clear = patch.clear.into_iter().collect();
            self.kernel()?.patch_own_settings(plugin, patch.seen, patch.set, clear).await.map_err(why)
        })
    }
}
