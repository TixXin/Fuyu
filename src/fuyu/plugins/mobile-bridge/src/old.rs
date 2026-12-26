use std::sync::Arc;

use fuyu_plugin::api::{Caller, Failure};
use fuyu_system_base::Content;
use fuyu_system_data::fs::Read;
use fuyu_system_machine::secrets::{Get, Remove, Secrets, Set};

use crate::book::Book;
use crate::config::carried;
use crate::rooms::{Rooms, read_old};
use crate::services::{Fs, Legacy};
use crate::state::Trouble;

pub const OLD_DIR: &str = "plugins-v3/data/@fuyu/mobile-bridge";
pub const OLD_ROOMS: &str = "relayRooms";
pub const TAKEN: &str = "oldTaken";

const MAX_OLD: u64 = 1024 * 1024;

#[derive(Debug, Default)]
pub struct Found {
    pub book: Book,
    pub rooms: Rooms,
}

async fn secret(secrets: &dyn Secrets, name: &str) -> Result<Option<String>, Failure> {
    match secrets.get(Caller::default(), Get::new(name.to_owned()).with_plugin(None)).await {
        Ok(secret) => Ok(Some(secret.value)),
        Err(failure) if failure.code == "not-found" => Ok(None),
        Err(failure) => Err(failure),
    }
}

async fn read(fs: &dyn Fs, path: String) -> Result<Option<String>, Trouble> {
    let read = Read::new(path).with_offset(0).with_length(Some(MAX_OLD)).with_blob(false);
    match fs.read(Caller::default(), read).await {
        Ok(contents) => match contents.content {
            Content::Bytes(bytes) => String::from_utf8(bytes.0).map(Some).map_err(|_| Trouble::BookDamaged),
            Content::Text(text) => Ok(Some(text)),
            Content::Blob(_) => Err(Trouble::BookUnreadable),
        },
        Err(failure) if failure.code == "not-found" => Ok(None),
        Err(_) => Err(Trouble::BookUnreadable),
    }
}

pub async fn fetch(legacy: Arc<dyn Legacy>, fs: Arc<dyn Fs>, secrets: Arc<dyn Secrets>, skip_book: bool, now_ms: u64) -> Result<Found, Trouble> {
    legacy.adopt_secrets(Caller::default(), ()).await.map_err(|failure| Trouble::with_keys(&failure))?;
    if secret(&*secrets, TAKEN).await.map_err(|failure| Trouble::with_keys(&failure))?.is_some() {
        return Ok(Found::default());
    }
    let home = legacy.home(Caller::default(), ()).await.map_err(|_| Trouble::BookUnreadable)?;
    let Some(home) = home.path else { return Ok(Found::default()) };
    let kept = if skip_book { None } else { read(&*fs, format!("{home}/{OLD_DIR}/devices.json")).await? };
    let (book, room) = match kept {
        Some(text) => Book::read_old(&text).map_err(|_| Trouble::BookDamaged)?,
        None => Default::default(),
    };
    if let Ok(Some(text)) = read(&*fs, format!("{home}/{OLD_DIR}/config.json")).await {
        let _ = legacy.adopt_settings(Caller::default(), carried(&text)).await;
    }
    let rooms = take_rooms(&*secrets, &book, &room, now_ms).await.map_err(|failure| Trouble::with_keys(&failure))?;
    Ok(Found { book, rooms })
}

async fn take_rooms(secrets: &dyn Secrets, book: &Book, room: &str, now_ms: u64) -> Result<Rooms, Failure> {
    let kept = secret(secrets, OLD_ROOMS).await?;
    let devices: Vec<String> = book.devices.iter().map(|device| device.id.clone()).collect();
    let old = read_old(kept.as_deref(), room, &devices, now_ms);
    for (name, value) in old.secrets {
        secrets.set(Caller::default(), Set::new(name, value)).await?;
    }
    Ok(old.rooms)
}

pub async fn mark_taken(secrets: Arc<dyn Secrets>) -> Result<(), Failure> {
    secrets.set(Caller::default(), Set::new(TAKEN.to_owned(), "1".to_owned())).await
}

pub async fn tidy(secrets: Arc<dyn Secrets>) -> bool {
    if mark_taken(secrets.clone()).await.is_err() {
        return false;
    }
    let removed = secrets.remove(Caller::default(), Remove::new(OLD_ROOMS.to_owned())).await;
    removed.is_ok() || matches!(secret(&*secrets, OLD_ROOMS).await, Ok(None))
}
