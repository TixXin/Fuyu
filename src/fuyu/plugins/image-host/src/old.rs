use std::sync::Arc;

use fuyu_plugin::Failure;
use fuyu_plugin::api::Caller;
use fuyu_system_base::Content;
use fuyu_system_data::fs::Read;
use serde_json::Value;

use crate::model::{HostConfig, LastUpload, normalize_stored};
use crate::services::{Fs, Legacy};

const FILE: &str = "plugins-v3/data/@fuyu/image-host/config.json";
const MAX_OLD_CONFIG_BYTES: u64 = 1024 * 1024;

#[derive(Debug, Default)]
pub struct Imported {
    pub config: Option<HostConfig>,
    pub last: Option<LastUpload>,
    pub adopted_secrets: bool,
}

async fn read_text(fs: &dyn Fs, path: String) -> Result<Option<String>, Failure> {
    let request = Read::new(path).with_offset(0).with_length(Some(MAX_OLD_CONFIG_BYTES)).with_blob(false);
    match fs.read(Caller::default(), request).await {
        Ok(read) => Ok(match read.content {
            Content::Text(text) => Some(text),
            Content::Bytes(bytes) => String::from_utf8(bytes.0).ok(),
            Content::Blob(_) => None,
        }),
        Err(failure) if failure.is(Failure::NOT_FOUND) => Ok(None),
        Err(failure) => Err(failure),
    }
}

fn parse_object(text: &str) -> Option<Value> {
    let value: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    value.is_object().then_some(value)
}

pub async fn fetch(legacy: Arc<dyn Legacy>, fs: Arc<dyn Fs>) -> Result<Imported, Failure> {
    let adopted = legacy.adopt_secrets(Caller::default(), ()).await?;
    let mut imported = Imported {
        config: None,
        last: None,
        adopted_secrets: !adopted.is_empty(),
    };
    let Some(home) = legacy.home(Caller::default(), ()).await?.path else {
        return Ok(imported);
    };
    let home = home.replace('\\', "/");
    let home = home.trim_end_matches('/');
    let mut damaged = false;
    for path in [format!("{home}/{FILE}"), format!("{home}/{FILE}.bak")] {
        let Some(found) = read_text(&*fs, path).await? else {
            continue;
        };
        match parse_object(&found) {
            Some(value) => {
                let (config, last) = normalize_stored(&value);
                imported.config = Some(config);
                imported.last = last;
                damaged = false;
                break;
            }
            None => damaged = true,
        }
    }
    if damaged {
        return Err(Failure::new(Failure::BAD_PARAMS, "the old image-host config cannot be read"));
    }
    Ok(imported)
}
