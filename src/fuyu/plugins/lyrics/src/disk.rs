use fuyu_plugin::api::Caller;
use fuyu_system_base::Content;
use fuyu_system_data::fs::{At, Entry, Kind, Read};

use crate::uses::Fs;

pub fn slashed(path: &str) -> String {
    let path = path.trim().replace('\\', "/");
    let short = path.trim_end_matches('/');
    if short.is_empty() || short.ends_with(':') { format!("{short}/") } else { short.to_owned() }
}

pub fn inside(folder: &str, name: &str) -> String {
    format!("{}/{name}", folder.trim_end_matches('/'))
}

pub fn name_parts(name: &str) -> Option<(&str, String)> {
    let (stem, ending) = name.rsplit_once('.')?;
    Some((stem, ending.to_ascii_lowercase()))
}

pub async fn files(fs: &dyn Fs, folder: &str) -> Vec<Entry> {
    match fs.list(Caller::default(), At::new(folder.to_owned())).await {
        Ok(listing) => listing.entries.into_iter().filter(|entry| matches!(entry.kind, Kind::File | Kind::Link)).collect(),
        Err(_) => Vec::new(),
    }
}

pub async fn read(fs: &dyn Fs, path: String, limit: u64) -> Option<Vec<u8>> {
    let request = Read::new(path).with_offset(0).with_length(Some(limit + 1)).with_blob(false);
    let contents = fs.read(Caller::default(), request).await.ok()?;
    match contents.content {
        Content::Bytes(bytes) if bytes.0.len() as u64 <= limit => Some(bytes.0),
        Content::Text(text) if text.len() as u64 <= limit => Some(text.into_bytes()),
        _ => None,
    }
}
