use std::collections::BTreeMap;
use std::sync::Arc;

use fuyu_contracts_ai::direction::{AUTO, normalize};
use fuyu_plugin::api::Caller;
use fuyu_plugin::{Cx, Failure};
use fuyu_system_legacy::{Legacy, LegacyV1, Wanted};
use serde_json::{Map, Value};

use crate::{Act, Translation, WINDOW};

const STORAGE_KEY: &str = "fuyu-translation-settings";
const SYSTEM_KEY: &str = "fuyu-settings";
const SWITCHES: [&str; 3] = ["pasteClipboardOnOpen", "autoTranslate", "keepOpenWithContent"];

#[derive(Default)]
pub struct Found {
    pub direction: Option<String>,
}

pub(crate) fn is_false(value: &bool) -> bool {
    !*value
}

fn carried(object: &Map<String, Value>) -> BTreeMap<String, Value> {
    let mut map = BTreeMap::new();
    for key in SWITCHES {
        if let Some(value) = object.get(key).and_then(Value::as_bool) {
            map.insert(key.to_owned(), Value::Bool(value));
        }
    }
    map
}

fn opened_in_a_window(settings: Option<&str>) -> bool {
    let settings = settings.and_then(|raw| serde_json::from_str::<Value>(raw).ok());
    settings.is_some_and(|settings| settings["translationTarget"] == "window")
}

async fn fetch(legacy: Arc<dyn Legacy>) -> Result<Option<Found>, Failure> {
    let home = legacy.home(Caller::default(), ()).await?;
    let wanted = Wanted { keys: vec![STORAGE_KEY.to_owned(), SYSTEM_KEY.to_owned()] };
    let settings = legacy.settings(Caller::default(), wanted).await?;
    if !settings.complete {
        return Ok(None);
    }
    if opened_in_a_window(settings.values.get(SYSTEM_KEY).map(String::as_str)) {
        let choice = BTreeMap::from([("openIn".to_owned(), Value::from(WINDOW))]);
        legacy.adopt_settings(Caller::default(), choice).await?;
    }
    let Some(raw) = settings.values.get(STORAGE_KEY) else {
        return Ok(home.path.is_some().then(Found::default));
    };
    let Ok(parsed) = serde_json::from_str::<Value>(raw) else {
        eprintln!("the old translation settings are damaged: parse");
        return Ok(Some(Found::default()));
    };
    let Some(object) = parsed.as_object() else {
        eprintln!("the old translation settings are damaged: type");
        return Ok(Some(Found::default()));
    };
    let choices = carried(object);
    if !choices.is_empty() {
        legacy.adopt_settings(Caller::default(), choices).await?;
    }
    let direction = object
        .get("direction")
        .and_then(Value::as_str)
        .map(|value| normalize(value).to_owned())
        .filter(|value| value != AUTO);
    Ok(Some(Found { direction }))
}

impl Translation {
    pub(crate) fn import(&mut self, cx: &mut Cx<Act>) {
        if self.imported {
            return;
        }
        cx.run(fetch(cx.service::<LegacyV1>()), Act::OldRead);
    }

    pub(crate) fn old_read(&mut self, found: Result<Option<Found>, Failure>) {
        let old = match found {
            Ok(Some(old)) => old,
            Ok(None) => return,
            Err(failure) => {
                eprintln!("the old translation settings were not read: {}", failure.code);
                return;
            }
        };
        if self.imported {
            return;
        }
        if let Some(direction) = old.direction
            && self.direction == AUTO
            && !self.direction_touched
        {
            self.direction = direction;
        }
        self.imported = true;
    }
}
