use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use fuyu_contracts_clipboard::Kind;
use fuyu_plugin::api::Caller;
use fuyu_plugin::{Cx, Failure};
use fuyu_system_base::pieces::{Text, fields, items};
use fuyu_system_base::timer::{Pace, Timer, TimerV1};
use fuyu_system_base::{Bytes, Content};
use fuyu_system_data::db::{Close, Db, DbV1, Open, Statement, Value as Cell};
use fuyu_system_data::fs::{At, Contents, Fs, FsV1, Put, Read, Stat, State};
use fuyu_system_legacy::{Legacy, LegacyV1};
use serde_json::Value;

use crate::book::{Book, lock};
use crate::intake::IMAGE_FOLDER;
use crate::item::{Item, file_name};
use crate::rules::{Rules, Secrets};
use crate::{Act, History, Notice, store};

const DATABASE: &str = "clipboard-history.db";
const FILE: &str = "clipboard-history.json";
const PIECE: u64 = 1 << 20;
const SWITCHES: [&str; 11] = [
    "enabled",
    "captureImages",
    "captureFiles",
    "captureHtml",
    "ocr",
    "autoPaste",
    "terminalImagePath",
    "flattenTerminalCommands",
    "pinFavorites",
    "forgetCleared",
    "recordRemote",
];
const STEPS: [(&str, &[u64]); 4] = [
    ("retentionDays", &[1, 7, 30, 90]),
    ("secretExpiryMinutes", &[10, 60, 1440, 10080]),
    ("maxTextKb", &[256, 1024, 4096]),
    ("copyCardSeconds", &[3, 5, 8, 15, 30]),
];

pub struct Found {
    items: Vec<Item>,
    carried: BTreeMap<String, Value>,
}

fn unreadable() -> Failure {
    Failure::new(Failure::BAD_PARAMS, "the old history cannot be understood")
}

async fn piece(fs: &dyn Fs, path: &str, offset: u64) -> Result<(Vec<u8>, u64), Failure> {
    let request = Read::new(path.to_owned()).with_offset(offset).with_length(Some(PIECE)).with_blob(false);
    match fs.read(Caller::default(), request).await? {
        Contents { content: Content::Bytes(Bytes(bytes)), size, .. } => Ok((bytes, size)),
        _ => Err(unreadable()),
    }
}

async fn texts(db: &dyn Db, handle: u64, sql: &str) -> Result<Vec<String>, Failure> {
    let statement = Statement::new().with_sql(sql.to_owned()).with_params(Vec::new());
    let rows = store::rows(db, handle, statement).await?;
    Ok(rows.into_iter().filter_map(store::first_text).collect())
}

async fn long_entries(db: &dyn Db, handle: u64) -> Result<Vec<Item>, Failure> {
    let sql = "SELECT id, CASE WHEN json_valid(body) THEN json_remove(body, '$.text', '$.html') END, \
        CASE WHEN json_valid(body) THEN octet_length(json_extract(body, '$.text')) END, \
        CASE WHEN json_valid(body) THEN octet_length(json_extract(body, '$.html')) END \
        FROM items WHERE octet_length(body) > 1048576";
    let mut items = Vec::new();
    for row in store::rows(db, handle, Statement::new().with_sql(sql.to_owned()).with_params(Vec::new())).await? {
        let [Cell::Text(id), Cell::Text(rest), text, html] = row.as_slice() else {
            return Err(unreadable());
        };
        let mut item: Item = serde_json::from_str(rest).map_err(|_| unreadable())?;
        for (size, side, column) in
            [(text, &mut item.text, "json_extract(body, '$.text')"), (html, &mut item.html, "json_extract(body, '$.html')")]
        {
            if let Cell::Integer(size) = size {
                *side = Some(store::cell(db, handle, ("items", column), id, size.unsigned_abs()).await?);
            }
        }
        items.push(item);
    }
    Ok(items)
}

async fn from_database(db: &dyn Db, path: String) -> Result<(Vec<Item>, Value), Failure> {
    let request = Open::new(path).with_read_only(true);
    let handle = db.open(Caller::default(), request).await?.db;
    let schema = texts(db, handle, "SELECT value FROM meta WHERE key = 'schema'").await;
    let entries = store::entries(db, handle, "SELECT body FROM items WHERE octet_length(body) <= 1048576 ORDER BY copied_at DESC").await;
    let settings = texts(db, handle, "SELECT value FROM meta WHERE key = 'settings'").await.unwrap_or_default();
    let long = long_entries(db, handle).await;
    db.close(Caller::default(), Close::new(handle)).await?;
    if schema?.first().map(String::as_str) != Some("1") {
        return Err(unreadable());
    }
    let (mut items, broken) = entries?;
    if broken > 0 {
        return Err(unreadable());
    }
    items.extend(long?);
    items.sort_by_key(|item| std::cmp::Reverse(item.copied_at));
    let settings = settings.first().and_then(|text| serde_json::from_str(text).ok()).unwrap_or_default();
    Ok((items, settings))
}

async fn read(fs: &dyn Fs, path: &str) -> Result<Option<String>, Failure> {
    let mut text = Text::default();
    loop {
        match piece(fs, path, text.read()).await {
            Ok((more, size)) => {
                if text.add(&more, size).ok_or_else(unreadable)? {
                    return Ok(Some(text.done()));
                }
            }
            Err(failure) if failure.code == Failure::NOT_FOUND && text.read() == 0 => return Ok(None),
            Err(failure) => return Err(failure),
        }
    }
}

async fn written(text: &str, pace: &mut Pace) -> Option<(Vec<Item>, Value)> {
    let file = fields(text.trim_start_matches('\u{feff}'), pace).await?;
    let part = |name: &str| file.iter().rfind(|(known, _)| known == name).map(|(_, value)| *value);
    let version: u32 = part("version").map_or(Some(0), |value| serde_json::from_str(value).ok())?;
    if version > 3 {
        return None;
    }
    let settings = part("settings").and_then(|value| serde_json::from_str(value).ok()).unwrap_or_default();
    let mut all = Vec::new();
    for raw in items(part("items")?, pace).await? {
        all.push(serde_json::from_str(raw).ok()?);
        pace.spend(raw.len()).await;
    }
    Some((all, settings))
}

async fn from_file(fs: &dyn Fs, timer: Arc<dyn Timer>, path: &str) -> Result<Option<(Vec<Item>, Value)>, Failure> {
    let Some(text) = read(fs, path).await? else {
        return Ok(None);
    };
    written(&text, &mut Pace::new(timer)).await.map(Some).ok_or_else(unreadable)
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
        let put = Put::new(to.clone(), Content::Bytes(Bytes(bytes)));
        if done == 0 {
            fs.write(Caller::default(), put).await?;
        } else {
            fs.append(Caller::default(), put).await?;
        }
        done += length;
        if length == 0 || done >= size {
            return Ok(Some(to));
        }
        let Ok((next, _)) = piece(fs, &from, done).await else {
            return Ok(None);
        };
        bytes = next;
    }
}

async fn keep_pictures(fs: &dyn Fs, items: Vec<Item>) -> Result<Vec<Item>, Failure> {
    if items.iter().any(|item| item.image.is_some()) {
        fs.create_dir(Caller::default(), At::new(IMAGE_FOLDER.to_owned())).await?;
    }
    let mut kept = Vec::with_capacity(items.len());
    for mut item in items {
        if let Some(image) = &mut item.image {
            let original = copy(fs, &image.original_path).await?;
            item.lost = original.is_none();
            image.original_path = original.unwrap_or_default();
            image.thumbnail_path = copy(fs, &image.thumbnail_path).await?.unwrap_or_default();
        }
        kept.push(item);
    }
    Ok(kept)
}

fn step(value: u64, steps: &[u64]) -> u64 {
    steps.iter().copied().find(|step| value > 0 && *step >= value).unwrap_or(0)
}

fn choices(old: &Value) -> BTreeMap<String, Value> {
    let mut choices = BTreeMap::new();
    let mut put = |key: &str, value: Option<Value>| {
        if let Some(value) = value {
            choices.insert(key.to_owned(), value);
        }
    };
    for key in SWITCHES {
        put(key, old[key].as_bool().map(Value::from));
    }
    put("maxItems", old["maxItems"].as_u64().map(|most| most.clamp(5, 500).into()));
    for (key, steps) in STEPS {
        put(key, old[key].as_u64().map(|value| step(value, steps).into()));
    }
    let secrets = old["secrets"].as_str().filter(|word| ["mask", "skip", "keep"].contains(word));
    put("secrets", secrets.map(Value::from));
    let named = |key: &str, names: [(&str, &'static str); 2]| {
        let old = old[key].as_str();
        names.into_iter().find(|(name, _)| old == Some(name)).map(|(_, now)| Value::from(now))
    };
    put("openIn", named("openIn", [("window", "popup"), ("island", "main")]));
    put("popupPosition", named("popupPosition", [("cursor", "pointer"), ("center", "center")]));
    let excluded = old["excludedApps"].as_array();
    put("excludedApps", excluded.map(|names| names.iter().filter(|name| name.is_string()).cloned().collect()));
    choices
}

async fn fetch(
    legacy: Arc<dyn Legacy>,
    db: Arc<dyn Db>,
    fs: Arc<dyn Fs>,
    timer: Arc<dyn Timer>,
) -> Result<Option<Found>, Failure> {
    let Ok(Some(home)) = legacy.home(Caller::default(), ()).await.map(|home| home.path) else {
        return Ok(None);
    };
    let path = format!("{home}/{DATABASE}");
    let stat = Stat::new(vec![path.clone()]);
    let (mut items, settings) = match fs.stat(Caller::default(), stat).await?.first().map(|status| status.state) {
        Some(State::Present) => from_database(&*db, path).await?,
        Some(State::Missing) => match from_file(&*fs, timer, &format!("{home}/{FILE}")).await? {
            Some(found) => found,
            None => return Ok(None),
        },
        _ => return Err(unreadable()),
    };
    items.retain(|item| !item.private && !item.id.is_empty());
    let counted = items.iter().filter(|item| !item.favorite).count();
    let mut carried = choices(&settings);
    if counted > Rules::default().max_items {
        carried.entry("maxItems".to_owned()).or_insert_with(|| counted.min(500).into());
    }
    let written = legacy.adopt_settings(Caller::default(), carried.clone()).await;
    let Ok(written) = written.inspect_err(|failure| eprintln!("the old settings were not carried over: {}", failure.code)) else {
        return Ok(None);
    };
    carried.retain(|key, _| written.contains(key));
    let items = keep_pictures(&*fs, items).await?;
    Ok(Some(Found { items, carried }))
}

impl Rules {
    fn follow(&mut self, carried: &BTreeMap<String, Value>) {
        if let Some(most) = carried.get("maxItems").and_then(Value::as_u64) {
            self.max_items = usize::try_from(most).unwrap_or(self.max_items);
        }
        if let Some(days) = carried.get("retentionDays").and_then(Value::as_u64) {
            self.retention_days = u32::try_from(days).unwrap_or(self.retention_days);
        }
        match carried.get("secrets").and_then(Value::as_str) {
            Some("skip") => self.secrets = Secrets::Skip,
            Some("keep") => self.secrets = Secrets::Keep,
            Some(_) => self.secrets = Secrets::Mask,
            None => {}
        }
    }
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
        let there: BTreeSet<&str> = self.items.iter().map(|item| item.id.as_str()).collect();
        self.writes.items.extend(ids.into_iter().filter(|id| there.contains(id.as_str())));
        let counted = self.items.iter().filter(|item| !item.favorite).count();
        if counted >= self.rules.max_items {
            self.room = Some((self.rules.max_items, counted + 1));
            self.writes.room = self.room;
        }
        self.imported = true;
        self.writes.upgraded = true;
    }
}

impl History {
    pub(crate) fn import(&mut self, cx: &mut Cx<Act>) {
        if !lock(&self.book).imported {
            let (legacy, db) = (cx.service::<LegacyV1>(), cx.service::<DbV1>());
            let found = fetch(legacy, db, cx.service::<FsV1>(), cx.service::<TimerV1>());
            cx.run(found, Act::OldRead);
        }
    }

    pub(crate) fn old_read(&mut self, found: Result<Option<Found>, Failure>, cx: &mut Cx<Act>) {
        match found {
            Ok(Some(old)) => {
                let mut book = lock(&self.book);
                if book.db.is_some() && !book.imported {
                    book.rules.follow(&old.carried);
                    self.brought = !old.items.is_empty();
                    book.import(old.items);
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

    pub(crate) fn start_afresh(&mut self, cx: &mut Cx<Act>) {
        let wanted = self.brought && !self.busy && self.queue.is_empty() && lock(&self.book).saved();
        if wanted != self.afresh {
            self.afresh = wanted;
            cx.start_afresh(wanted);
        }
    }
}
