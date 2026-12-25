use std::collections::BTreeMap;
use std::sync::Arc;

use fuyu_plugin::api::{Caller, Failure};
use fuyu_system_base::timer::{TURN_BYTES, Wait};
use fuyu_system_legacy::Wanted;
use serde_json::Value;

use crate::config::{HostChats, MAX_LEGACY_BYTES, PushConfig};
use crate::services::{Legacy, Timer};

pub const LEGACY_KEY: &str = "fuyu-agent-push";

#[derive(Debug, Default)]
pub struct Imported {
    pub cc_connect: BTreeMap<String, HostChats>,
    pub settings_carried: usize,
    pub paced: bool,
}

async fn pace_if_large(timer: &dyn Timer, bytes: usize) -> bool {
    if bytes >= TURN_BYTES {
        let _ = timer.wait(Caller::default(), Wait { millis: 0 }).await;
        true
    } else {
        false
    }
}

pub async fn fetch(legacy: Arc<dyn Legacy>, timer: Arc<dyn Timer>) -> Result<Option<Imported>, Failure> {
    let wanted = Wanted { keys: vec![LEGACY_KEY.to_owned()] };
    let settings = legacy.settings(Caller::default(), wanted).await?;
    if !settings.complete {
        return Ok(None);
    }
    let Some(raw) = settings.values.get(LEGACY_KEY) else {
        return Ok(Some(Imported::default()));
    };
    let mut paced = pace_if_large(&*timer, raw.len()).await;
    if raw.len() > MAX_LEGACY_BYTES {
        return Ok(Some(Imported { paced: true, ..Imported::default() }));
    }
    let parsed = PushConfig::from_legacy_raw(Some(raw));
    paced |= pace_if_large(&*timer, raw.len()).await;
    let carried: BTreeMap<String, Value> = parsed.to_manifest_values();
    let written = legacy.adopt_settings(Caller::default(), carried).await?;
    Ok(Some(Imported {
        cc_connect: parsed.cc_connect,
        settings_carried: written.len(),
        paced,
    }))
}

pub async fn adopt_secrets(legacy: Arc<dyn Legacy>) -> Result<Vec<String>, Failure> {
    legacy.adopt_secrets(Caller::default(), ()).await
}
