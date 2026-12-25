use std::sync::Arc;

use fuyu_plugin::api::Caller;
use fuyu_plugin::{Cx, Failure};
use fuyu_system_legacy::{Legacy, LegacyV1, Wanted};
use fuyu_system_machine::secrets::{List, Secrets, SecretsV1};
use serde_json::Value;

use crate::choices::Choices;
use crate::{Act, AiServices};

pub const SETTINGS_KEY: &str = "fuyu-translation-settings";

#[derive(Default)]
pub struct Found {
    pub choices: Option<Box<Choices>>,
    pub keys_owed: bool,
    pub moved: bool,
}

async fn adopt_keys(legacy: &dyn Legacy) -> (bool, bool) {
    match legacy.adopt_secrets(Caller::default(), ()).await {
        Ok(moved) => (false, !moved.is_empty()),
        Err(failure) => {
            eprintln!("the old AI service keys were not moved: {}", failure.code);
            (true, false)
        }
    }
}

async fn has_new_keys(secrets: &dyn Secrets) -> bool {
    secrets
        .list(Caller::default(), List::default())
        .await
        .is_ok_and(|listed| !listed.names.is_empty())
}

fn parse_old(raw: &str) -> Option<Box<Choices>> {
    let trimmed = raw.trim_start_matches('\u{feff}');
    match serde_json::from_str::<Value>(trimmed) {
        Ok(Value::Object(_)) => Some(Box::new(Choices::from_old(trimmed))),
        _ => {
            eprintln!("the old AI service settings are damaged");
            None
        }
    }
}

async fn fetch(
    legacy: Arc<dyn Legacy>,
    secrets: Arc<dyn Secrets>,
    imported: bool,
    chosen: bool,
) -> Result<Option<Found>, Failure> {
    if imported {
        let (keys_owed, moved) = adopt_keys(&*legacy).await;
        return Ok(Some(Found { keys_owed, moved, ..Found::default() }));
    }
    let wanted = Wanted { keys: vec![SETTINGS_KEY.to_owned()] };
    let settings = legacy.settings(Caller::default(), wanted).await?;
    if !settings.complete {
        return Ok(None);
    }
    let choices = match settings.values.get(SETTINGS_KEY) {
        Some(raw) if !chosen && !has_new_keys(&*secrets).await => parse_old(raw),
        _ => None,
    };
    let (keys_owed, moved) = adopt_keys(&*legacy).await;
    Ok(Some(Found { choices, keys_owed, moved }))
}

impl AiServices {
    pub(crate) fn import(&mut self, cx: &mut Cx<Act>) {
        if !self.imported || self.keys_owed {
            let work = fetch(
                cx.service::<LegacyV1>(),
                cx.service::<SecretsV1>(),
                self.imported,
                self.chosen,
            );
            cx.run(work, Act::OldRead);
        }
    }

    pub(crate) fn old_read(&mut self, found: Result<Option<Found>, Failure>) -> bool {
        match found {
            Ok(Some(old)) => {
                if !self.imported {
                    if let Some(choices) = old.choices.filter(|_| !self.chosen) {
                        self.choices = *choices;
                    }
                    self.imported = true;
                }
                self.keys_owed = old.keys_owed;
                old.moved
            }
            Ok(None) => false,
            Err(failure) => {
                eprintln!("the old AI service settings could not be read: {}", failure.code);
                false
            }
        }
    }
}
