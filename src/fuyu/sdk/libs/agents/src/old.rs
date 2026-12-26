use std::{collections::BTreeMap, sync::Arc};

use fuyu_plugin::{Failure, api::Caller};
use fuyu_system_base::Content;
use fuyu_system_data::fs::{Fs, Read};
use fuyu_system_legacy::Legacy;
use serde_json::Value;

const FILE: &str = "agent-config-dirs.json";
const LIMIT: usize = 256 * 1024;

fn chosen(text: &str, agent: &str, home: &str) -> Result<Option<String>, ()> {
    let found: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|_| ())?;
    if found["version"] != 1 {
        return Err(());
    }
    let Some(raw) = found["overrides"][agent].as_str().map(str::trim) else {
        return Ok(None);
    };
    let expanded = match raw.strip_prefix('~') {
        Some(rest) if rest.is_empty() || rest.starts_with(['/', '\\']) => {
            format!("{}{rest}", home.trim_end_matches(['/', '\\']))
        }
        _ => raw.to_owned(),
    };
    let whole = expanded.starts_with(['/', '\\'])
        || expanded.get(1..3).is_some_and(|after| after == ":/" || after == ":\\");
    Ok(Some(expanded).filter(|folder| whole && !folder.contains('\0')))
}

pub(crate) async fn take_folder(legacy: Arc<dyn Legacy>, fs: Arc<dyn Fs>, agent: &str, home: &str) -> bool {
    let Ok(old) = legacy.home(Caller::default(), ()).await else {
        return false;
    };
    let Some(old) = old.path else { return true };
    let path = format!("{}/{FILE}", old.replace('\\', "/").trim_end_matches('/'));
    let request = Read { path, ..Read::default() };
    let text = match fs.read(Caller::default(), request).await {
        Ok(read) => match read.content {
            Content::Text(text) => Some(text),
            Content::Bytes(bytes) => String::from_utf8(bytes.0).ok(),
            Content::Blob(_) => None,
        },
        Err(failure) => return failure.code == Failure::NOT_FOUND,
    };
    let Some(text) = text.filter(|text| text.len() <= LIMIT) else {
        return false;
    };
    match chosen(&text, agent, home) {
        Ok(Some(folder)) => {
            let values = BTreeMap::from([("configDir".to_owned(), Value::from(folder))]);
            legacy.adopt_settings(Caller::default(), values).await.is_ok()
        }
        Ok(None) => true,
        Err(()) => false,
    }
}
