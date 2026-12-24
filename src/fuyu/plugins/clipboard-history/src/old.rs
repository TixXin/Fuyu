use std::sync::Arc;

use fuyu_contracts_clipboard::Kind;
use fuyu_plugin::api::Caller;
use fuyu_plugin::{Cx, Failure};
use fuyu_system_base::{Bytes, Content};
use fuyu_system_data::db::{Close, Db, DbV1, Open, Statement};
use fuyu_system_data::fs::{At, Contents, Fs, FsV1, Put, Read, Stat, State};
use fuyu_system_legacy::{Legacy, LegacyV1};
use serde::Deserialize;

use crate::book::{Book, lock};
use crate::intake::IMAGE_FOLDER;
use crate::item::{Item, file_name};
use crate::rules::Secrets;
use crate::{Act, History, Notice, store};

const DATABASE: &str = "clipboard-history.db";
const FILE: &str = "clipboard-history.json";
const PIECE: u64 = 1 << 20;

#[derive(Deserialize)]
struct Written {
    #[serde(default)]
    version: u32,
    items: Vec<Item>,
}

fn unreadable() -> Failure {
    Failure::new(Failure::BAD_PARAMS, "the old history cannot be understood")
}

async fn piece(fs: &dyn Fs, path: &str, offset: u64) -> Result<(Vec<u8>, u64), Failure> {
    let request = Read { path: path.to_owned(), offset, length: Some(PIECE), blob: false };
    match fs.read(Caller::default(), request).await? {
        Contents { content: Content::Bytes(Bytes(bytes)), size } => Ok((bytes, size)),
        _ => Err(unreadable()),
    }
}

async fn texts(db: &dyn Db, handle: u64, sql: &str) -> Result<Vec<String>, Failure> {
    let statement = Statement { sql: sql.to_owned(), params: Vec::new() };
    let rows = store::rows(db, handle, statement).await?;
    Ok(rows.into_iter().filter_map(store::first_text).collect())
}

async fn from_database(db: &dyn Db, path: String) -> Result<Vec<Item>, Failure> {
    let request = Open { path, read_only: true, ..Open::default() };
    let handle = db.open(Caller::default(), request).await?.db;
    let schema = texts(db, handle, "SELECT value FROM meta WHERE key = 'schema'").await;
    let bodies = texts(db, handle, "SELECT body FROM items ORDER BY copied_at DESC").await;
    db.close(Caller::default(), Close { db: handle }).await?;
    if schema?.first().map(String::as_str) != Some("1") {
        return Err(unreadable());
    }
    bodies?.iter().map(|body| serde_json::from_str(body).map_err(|_| unreadable())).collect()
}

async fn from_file(fs: &dyn Fs, path: &str) -> Result<Option<Vec<Item>>, Failure> {
    let mut bytes = Vec::new();
    loop {
        match piece(fs, path, bytes.len() as u64).await {
            Ok((more, size)) => {
                let done = more.is_empty() || (bytes.len() + more.len()) as u64 >= size;
                bytes.extend(more);
                if done {
                    break;
                }
            }
            Err(failure) if failure.code == Failure::NOT_FOUND && bytes.is_empty() => return Ok(None),
            Err(failure) => return Err(failure),
        }
    }
    let text = std::str::from_utf8(&bytes).map_err(|_| unreadable())?;
    let written: Written = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|_| unreadable())?;
    if written.version > 3 {
        return Err(unreadable());
    }
    Ok(Some(written.items))
}

async fn copy(fs: &dyn Fs, from: &str) -> Result<Option<String>, Failure> {
    if from.is_empty() {
        return Ok(None);
    }
    let from = from.replace('\\', "/");
    let to = format!("{IMAGE_FOLDER}/{}", file_name(&from));
    let Ok((mut bytes, size)) = piece(fs, &from, 0).await else {
        return Ok(None);
    };
    let mut done = 0;
    loop {
        let length = bytes.len() as u64;
        let put = Put { path: to.clone(), content: Content::Bytes(Bytes(bytes)) };
        if done == 0 {
            fs.write(Caller::default(), put).await?;
        } else {
            fs.append(Caller::default(), put).await?;
        }
        done += length;
        if length == 0 || done >= size {
            return Ok(Some(to));
        }
        bytes = piece(fs, &from, done).await?.0;
    }
}

async fn keep_pictures(fs: &dyn Fs, items: Vec<Item>) -> Result<Vec<Item>, Failure> {
    if items.iter().any(|item| item.image.is_some()) {
        fs.create_dir(Caller::default(), At { path: IMAGE_FOLDER.to_owned() }).await?;
    }
    let mut kept = Vec::with_capacity(items.len());
    for mut item in items {
        if let Some(image) = &mut item.image {
            let Some(original) = copy(fs, &image.original_path).await? else {
                continue;
            };
            image.original_path = original;
            image.thumbnail_path = copy(fs, &image.thumbnail_path).await?.unwrap_or_default();
        }
        kept.push(item);
    }
    Ok(kept)
}

async fn fetch(legacy: Arc<dyn Legacy>, db: Arc<dyn Db>, fs: Arc<dyn Fs>) -> Result<Option<Vec<Item>>, Failure> {
    let Ok(Some(home)) = legacy.home(Caller::default(), ()).await.map(|home| home.path) else {
        return Ok(None);
    };
    let path = format!("{home}/{DATABASE}");
    let stat = Stat { paths: vec![path.clone()] };
    let mut items = match fs.stat(Caller::default(), stat).await?.first().map(|status| status.state) {
        Some(State::Present) => from_database(&*db, path).await?,
        Some(State::Missing) => match from_file(&*fs, &format!("{home}/{FILE}")).await? {
            Some(items) => items,
            None => return Ok(None),
        },
        _ => return Err(unreadable()),
    };
    items.retain(|item| !item.private && !item.id.is_empty());
    keep_pictures(&*fs, items).await.map(Some)
}

impl Book {
    pub(crate) fn import(&mut self, mut items: Vec<Item>) {
        let skip = self.rules.secrets == Secrets::Skip;
        items.retain(|item| !(skip && item.masked && item.kind == Kind::Text));
        for item in &mut items {
            item.other.remove("fileImage");
            item.other.remove("missing");
        }
        let ids: Vec<String> = items.iter().map(|item| item.id.clone()).collect();
        let paused = self.paused_until;
        self.load(items, paused);
        for id in ids {
            if self.find(&id).is_some() {
                self.writes.items.insert(id);
            }
        }
        self.imported = true;
        self.writes.upgraded = true;
    }
}

impl History {
    pub(crate) fn import(&mut self, cx: &mut Cx<Act>) {
        if !lock(&self.book).imported {
            let found = fetch(cx.service::<LegacyV1>(), cx.service::<DbV1>(), cx.service::<FsV1>());
            cx.run(found, Act::OldRead);
        }
    }

    pub(crate) fn old_read(&mut self, found: Result<Option<Vec<Item>>, Failure>, cx: &mut Cx<Act>) {
        match found {
            Ok(Some(items)) => {
                let mut book = lock(&self.book);
                if book.db.is_some() && !book.imported {
                    book.import(items);
                }
            }
            Ok(None) => return,
            Err(failure) => {
                eprintln!("the old history could not be read: {}", failure.code);
                self.screen.notice = Some(Notice::OldUnread);
            }
        }
        self.settle(cx);
    }
}
