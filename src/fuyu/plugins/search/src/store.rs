use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use fuyu_contracts_search::source::{Item, Source, Who};
use fuyu_plugin::api::Caller;
use fuyu_plugin::{Failure, collect};
use fuyu_system_data::db::{Open, Page, Query, Statement, Transaction, Value};
use fuyu_system_data::text::Spelling;
use serde::{Deserialize, Serialize};

use crate::book::{Entry, Kept, Shared, lock};
use crate::matching::is_han;
use crate::mine::{Fallbacks, Pins, Uses};
use crate::serve::spell;
use crate::services::{Db, Text};

pub const DB_PATH: &str = "search.db";
pub const USES: &str = "uses";
pub const PINS: &str = "pins";
pub const FALLBACKS: &str = "fallbacks";
pub const SCHEMA_KEY: &str = "schema";
pub const VERSION: &str = "2";

const CHUNK: usize = 500;
const SCHEMA: [&str; 4] = [
    "CREATE TABLE IF NOT EXISTS mine (key TEXT PRIMARY KEY, body TEXT NOT NULL)",
    "CREATE TABLE IF NOT EXISTS sources (number INTEGER PRIMARY KEY, plugin TEXT NOT NULL, mark TEXT NOT NULL, body TEXT NOT NULL)",
    "CREATE TABLE IF NOT EXISTS items (source INTEGER NOT NULL, id TEXT NOT NULL, at INTEGER NOT NULL, body TEXT NOT NULL, PRIMARY KEY (source, id)) WITHOUT ROWID",
    "INSERT OR IGNORE INTO mine (key, body) VALUES ('schema', '2')",
];

#[derive(Serialize)]
struct Written<'a> {
    item: &'a Item,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    spelled: Vec<(String, String)>,
}

#[derive(Deserialize)]
struct Read {
    item: Item,
    #[serde(default)]
    spelled: Vec<(String, String)>,
}

#[derive(Debug, Default)]
pub struct Loaded {
    pub db: u64,
    pub sources: Vec<Kept>,
    pub uses: Uses,
    pub pins: Pins,
    pub fallbacks: Fallbacks,
    pub set_aside: Option<String>,
    pub writes: Vec<Vec<Statement>>,
}

fn plain(sql: &str) -> Statement {
    Statement::new().with_sql(sql.to_owned()).with_params(Vec::new())
}

fn with(sql: &str, params: impl Into<Vec<Value>>) -> Statement {
    Statement::new().with_sql(sql.to_owned()).with_params(params.into())
}

fn text(value: &str) -> Value {
    Value::Text(value.to_owned())
}

fn json(value: &impl Serialize) -> Value {
    Value::Text(serde_json::to_string(value).unwrap_or_default())
}

pub fn mine(key: &str, body: String) -> Vec<Statement> {
    vec![with("INSERT OR REPLACE INTO mine (key, body) VALUES (?1, ?2)", [text(key), Value::Text(body)])]
}

fn marked(kept: &Kept, mark: &str) -> Statement {
    with(
        "INSERT OR REPLACE INTO sources (number, plugin, mark, body) VALUES (?1, ?2, ?3, ?4)",
        [Value::Integer(kept.number), text(&kept.who.plugin), text(mark), json(&kept.source)],
    )
}

pub fn source(kept: &Kept) -> Statement {
    marked(kept, &kept.mark)
}

pub fn distrust() -> Vec<Statement> {
    vec![plain("UPDATE sources SET mark = ''")]
}

pub fn remove(number: i64) -> Vec<Statement> {
    let number = Value::Integer(number);
    vec![
        with("DELETE FROM items WHERE source = ?1", [number.clone()]),
        with("DELETE FROM sources WHERE number = ?1", [number]),
    ]
}

fn row(entry: &Entry) -> (i64, &str, String) {
    let spelled = entry.spelled().map(|(_, word)| word.spelling());
    let mut spelled: Vec<(String, String)> = spelled.map(|one| (one.full, one.initials)).collect();
    if spelled.iter().all(|(full, _)| full.is_empty()) {
        spelled.clear();
    }
    let body = serde_json::to_string(&Written { item: &entry.item, spelled }).unwrap_or_default();
    (entry.at, &entry.item.id, body)
}

fn rows<'a>(number: i64, entries: impl Iterator<Item = &'a Entry>) -> Statement {
    let rows: Vec<_> = entries.map(row).collect();
    with(
        "INSERT OR REPLACE INTO items (source, id, at, body) SELECT ?1, json_extract(value, '$[1]'), json_extract(value, '$[0]'), json_extract(value, '$[2]') FROM json_each(?2)",
        [Value::Integer(number), json(&rows)],
    )
}

pub fn whole(kept: &Kept) -> Vec<Vec<Statement>> {
    let clear = with("DELETE FROM items WHERE source = ?1", [Value::Integer(kept.number)]);
    if kept.entries.len() <= CHUNK {
        return vec![vec![clear, rows(kept.number, kept.entries.iter()), source(kept)]];
    }
    let mut all = vec![vec![marked(kept, ""), clear]];
    all.extend(kept.entries.chunks(CHUNK).map(|chunk| vec![rows(kept.number, chunk.iter())]));
    all.push(vec![source(kept)]);
    all
}

pub fn part(kept: &Kept, gone: &[String], touched: &[usize]) -> Vec<Vec<Statement>> {
    let mut all = Vec::new();
    if !gone.is_empty() {
        let sql = "DELETE FROM items WHERE source = ?1 AND id IN (SELECT value FROM json_each(?2))";
        all.push(with(sql, [Value::Integer(kept.number), json(&gone)]));
    }
    if !touched.is_empty() {
        all.push(rows(kept.number, touched.iter().filter_map(|at| kept.entries.get(*at))));
    }
    all.push(source(kept));
    vec![all]
}

async fn read(db: &dyn Db, handle: u64, sql: &str) -> Result<Vec<Vec<Value>>, Failure> {
    let (out, collected) = collect::<Page>();
    let page_rows = u32::try_from(CHUNK).unwrap_or(0);
    db.query(Caller::default(), Query::new(handle, plain(sql)).with_page_rows(page_rows), out).await?;
    Ok(collected.take()?.into_iter().flat_map(|page| page.rows).collect())
}

fn entry(at: i64, body: &str) -> Option<Entry> {
    let read: Read = serde_json::from_str(body).ok()?;
    let spelled: Vec<Spelling> =
        read.spelled.into_iter().map(|(full, initials)| Spelling::new().with_full(full).with_initials(initials)).collect();
    Some(Entry::new(read.item, at, &spelled))
}

async fn respell(loaded: &mut Loaded, service: &dyn Text) {
    let entries = loaded.sources.iter().flat_map(|kept| &kept.entries);
    let texts = entries.flat_map(Entry::spelled).map(|(text, _)| text).filter(|text| is_han(text));
    let texts: Vec<String> = texts.collect::<BTreeSet<&str>>().into_iter().map(str::to_owned).collect();
    let Some(spelled) = spell(service, &texts).await else { return };
    let spelled: HashMap<String, Spelling> = texts.into_iter().zip(spelled).collect();
    for kept in &mut loaded.sources {
        for entry in &mut kept.entries {
            let fresh = entry.spelled().map(|(text, _)| spelled.get(text).cloned().unwrap_or_default());
            let fresh: Vec<Spelling> = fresh.collect();
            *entry = Entry::new(entry.item.clone(), entry.at, &fresh);
        }
        loaded.writes.extend(whole(kept));
    }
    loaded.writes.push(mine(SCHEMA_KEY, VERSION.to_owned()));
}

pub async fn open(db: Arc<dyn Db>, service: Arc<dyn Text>) -> Result<Loaded, Failure> {
    let request = Open::new(DB_PATH.to_owned()).with_reset_if_damaged(true);
    let opened = db.open(Caller::default(), request).await?;
    let schema = Transaction::new(opened.db, SCHEMA.map(plain).into());
    db.transaction(Caller::default(), schema).await?;
    let mut loaded = Loaded { db: opened.db, set_aside: opened.set_aside, ..Loaded::default() };
    let mut old = false;
    for row in read(&*db, opened.db, "SELECT key, body FROM mine").await? {
        if let [Value::Text(key), Value::Text(body)] = row.as_slice() {
            match key.as_str() {
                USES => loaded.uses = Uses::read(body),
                PINS => loaded.pins = Pins::read(body),
                FALLBACKS => loaded.fallbacks = Fallbacks::read(body),
                SCHEMA_KEY => old = body != VERSION,
                _ => {}
            }
        }
    }
    for row in read(&*db, opened.db, "SELECT number, plugin, mark, body FROM sources ORDER BY number").await? {
        if let [Value::Integer(number), Value::Text(plugin), Value::Text(mark), Value::Text(body)] = row.as_slice()
            && let Ok(source) = serde_json::from_str::<Source>(body)
        {
            let who = Who::new(plugin, &source.id);
            loaded.sources.push(Kept::known(*number, who, source, mark.clone()));
        }
    }
    for row in read(&*db, opened.db, "SELECT source, at, body FROM items ORDER BY source, at").await? {
        if let [Value::Integer(number), Value::Integer(at), Value::Text(body)] = row.as_slice()
            && let Some(kept) = loaded.sources.iter_mut().find(|kept| kept.number == *number)
        {
            match entry(*at, body) {
                Some(entry) => kept.entries.push(entry),
                None => kept.mark.clear(),
            }
        }
    }
    if old {
        respell(&mut loaded, &*service).await;
    }
    Ok(loaded)
}

fn next(book: &Shared) -> Option<(u64, Vec<Statement>)> {
    let mut book = lock(book);
    let next = book.db.zip(book.writes.pop_front());
    if next.is_none() {
        book.writing = false;
    }
    next
}

pub async fn flush(book: Shared, db: Arc<dyn Db>) -> Result<(), Failure> {
    {
        let mut book = lock(&book);
        if book.writing || book.db.is_none() {
            return Ok(());
        }
        book.writing = true;
    }
    let mut worst = Ok(());
    while let Some((handle, statements)) = next(&book) {
        let done = db.transaction(Caller::default(), Transaction::new(handle, statements)).await;
        if done.is_err() && worst.is_ok() {
            lock(&book).distrust();
        }
        worst = worst.and(done.map(drop));
    }
    worst
}
