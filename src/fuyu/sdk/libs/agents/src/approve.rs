//! Whether the island answers approvals: the switch on an agent's page, kept in the plugin's data
//! folder.

use fuyu_plugin::api::Caller;
use fuyu_system_base::Content;
use fuyu_system_data::fs::{Fs, Put};
use fuyu_system_legacy::{Legacy, Wanted};
use serde_json::{Value, json};

use crate::files::read;

const KEPT: &str = "approve.json";
const OLD_KEY: &str = "fuyu-agent-approval";
const OLD_RAN: &str = "fuyu-settings";

/// What the switch says. The first time it is carried over from the old Fuyu, which had one switch for
/// all agents: on only for someone who had it on there, or on a computer with nothing old. What cannot
/// be read is off, and is asked for again at the next start.
pub(crate) async fn load(fs: &dyn Fs, legacy: &dyn Legacy) -> bool {
    match read(fs, KEPT).await {
        Ok(Some(text)) => return on_island(&text),
        Ok(None) => {}
        Err(_) => return false,
    }
    let Some(on) = carried(legacy).await else { return false };
    let _ = keep(fs, on).await;
    on
}

pub(crate) async fn keep(fs: &dyn Fs, on: bool) -> Result<(), String> {
    let content = Content::Text(json!({ "onIsland": on }).to_string());
    let put = Put { path: KEPT.to_owned(), content };
    fs.write(Caller::default(), put).await.map_err(|failure| failure.to_string())
}

async fn carried(legacy: &dyn Legacy) -> Option<bool> {
    let wanted = Wanted { keys: vec![OLD_KEY.to_owned(), OLD_RAN.to_owned()] };
    let old = legacy.settings(Caller::default(), wanted).await.ok()?;
    if let Some(saved) = old.values.get(OLD_KEY) {
        return Some(on_island(saved));
    }
    if !old.complete {
        return None;
    }
    if old.values.contains_key(OLD_RAN) {
        return Some(false);
    }
    let home = legacy.home(Caller::default(), ()).await.ok()?;
    Some(home.path.is_none())
}

fn on_island(text: &str) -> bool {
    serde_json::from_str::<Value>(text).is_ok_and(|saved| saved["onIsland"] == true)
}
