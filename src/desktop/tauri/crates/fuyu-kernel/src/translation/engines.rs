use fuyu_base::user_error::UserError;
use serde::Serialize;

use super::provider::{self, providers, Provider};

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct EngineSecret {
    pub engine: &'static str,
    pub has_secret: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
pub struct TranslatorEngines {
    pub engines: Vec<EngineSecret>,
}

pub fn engines_with(
    has_secret: impl Fn(&Provider) -> Result<bool, UserError>,
    custom_address: impl FnOnce() -> Result<Option<String>, UserError>,
) -> Result<TranslatorEngines, UserError> {
    let mut custom_address = Some(custom_address);
    let engines = providers()
        .iter()
        .map(|provider| {
            let mut ready = has_secret(provider)?;
            if !ready && provider.id == "custom" {
                if let Some(read_address) = custom_address.take() {
                    ready = provider::is_loopback_custom_address(read_address()?.as_deref());
                }
            }
            Ok(EngineSecret { engine: provider.id, has_secret: ready })
        })
        .collect::<Result<_, UserError>>()?;
    Ok(TranslatorEngines { engines })
}
