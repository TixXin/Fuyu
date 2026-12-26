use std::collections::BTreeMap;
use std::sync::Arc;

use fuyu_plugin::Failure;
use fuyu_plugin::api::Caller;
use fuyu_system_base::Content;
use fuyu_system_data::fs::Read;
use fuyu_system_legacy::Wanted;
use serde_json::Value;

use crate::model::{MAX_EXCLUDED, MAX_FOLDERS, Usage, Use, key, typed_folder};
use crate::quick::{Item, read_old};
use crate::services::{Fs, Legacy};

pub const QUICK_KEY: &str = "fuyu-quick-launch";
const FILE: &str = "plugins-v3/data/@fuyu/launcher/launcher.json";
const ALLOWED: &str = "quick-launch-network.json";

#[derive(Debug, Default)]
pub struct Old {
    pub usage: Usage,
    pub excluded: Vec<String>,
    pub folders: Vec<String>,
    pub quick: Option<Vec<Item>>,
    pub network: Vec<String>,
    pub settings: BTreeMap<String, Value>,
}

async fn text(fs: &dyn Fs, path: String) -> Result<Option<String>, Failure> {
    let request = Read { path, ..Read::default() };
    match fs.read(Caller::default(), request).await {
        Ok(read) => Ok(match read.content {
            Content::Text(text) => Some(text),
            Content::Bytes(bytes) => String::from_utf8(bytes.0).ok(),
            Content::Blob(_) => None,
        }),
        Err(failure) if failure.code == Failure::NOT_FOUND => Ok(None),
        Err(failure) => Err(failure),
    }
}

fn parse(text: &str) -> Option<Value> {
    let value: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    value.is_object().then_some(value)
}

fn words(value: &Value, most: usize) -> Vec<String> {
    let all = value.as_array().into_iter().flatten().filter_map(Value::as_str);
    all.map(str::trim).filter(|word| !word.is_empty()).take(most).map(str::to_owned).collect()
}

fn usage(value: &Value) -> Usage {
    let entries = value.as_object().into_iter().flatten();
    let used = entries.filter_map(|(path, used)| {
        let count = used["count"].as_f64()?;
        let at = used["lastLaunchedAt"].as_f64()?;
        (count >= 1.0 && at >= 1.0).then(|| (key(path), Use { count: count as u32, last_launched_at: at as u64 }))
    });
    used.collect()
}

fn stored(old: &mut Old, value: &Value) {
    let wrapped = value.get("usage").is_some() || value.get("settings").is_some();
    old.usage = usage(if wrapped { &value["usage"] } else { value });
    let settings = &value["settings"];
    old.excluded = words(&settings["excluded"], MAX_EXCLUDED);
    old.folders = words(&settings["extraDirs"], MAX_FOLDERS).iter().map(|folder| typed_folder(folder)).collect();
    for name in ["emptyView", "recentShown", "recordRecent", "historyLimit", "showFolder", "showCount", "autoCollapse"] {
        if let Some(value) = settings.get(name) {
            let value = match value.as_f64() {
                Some(number) if number.fract() == 0.0 => Value::from(number as i64),
                _ => value.clone(),
            };
            old.settings.insert(name.to_owned(), value);
        }
    }
}

pub async fn fetch(legacy: Arc<dyn Legacy>, fs: Arc<dyn Fs>) -> Result<Option<Old>, Failure> {
    let mut old = Old::default();
    let wanted = Wanted { keys: vec![QUICK_KEY.to_owned()] };
    let settings = legacy.settings(Caller::default(), wanted).await?;
    old.quick = settings.values.get(QUICK_KEY).and_then(|raw| read_old(raw));
    if old.quick.is_none() && !settings.complete {
        return Ok(None);
    }
    let Some(home) = legacy.home(Caller::default(), ()).await?.path else {
        return Ok(Some(old));
    };
    let home = home.replace('\\', "/");
    let home = home.trim_end_matches('/');
    let mut damaged = false;
    for path in [format!("{home}/{FILE}"), format!("{home}/{FILE}.bak")] {
        let Some(found) = text(&*fs, path).await? else { continue };
        match parse(&found) {
            Some(value) => {
                stored(&mut old, &value);
                damaged = false;
                break;
            }
            None => damaged = true,
        }
    }
    if damaged {
        return Err(Failure::new(Failure::BAD_PARAMS, "the old launcher file cannot be read"));
    }
    if let Some(allowed) = text(&*fs, format!("{home}/{ALLOWED}")).await?.as_deref().and_then(parse)
        && allowed["version"] == 1
    {
        old.network = words(&allowed["paths"], MAX_EXCLUDED).iter().map(|path| key(path)).collect();
    }
    Ok(Some(old))
}
