use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex, PoisonError},
};

use fuyu_plugin::{Failure, Movable, api::Caller, each};
use serde_json::{Value, json};

use crate::{
    entries::fnv1a_64,
    index::{Index, TrackedFile, day_tokens_from_val, day_tokens_to_val},
    prices::{encode_tsv, parse_table, parse_tsv},
    services::StoreDb,
};

pub const DB_PATH: &str = "cost.db";
const BATCH_MAX_BYTES: usize = 1 << 20;

const SCHEMA: [&str; 3] = [
    "CREATE TABLE IF NOT EXISTS files (path TEXT PRIMARY KEY, mtime INTEGER NOT NULL, data TEXT NOT NULL)",
    "CREATE TABLE IF NOT EXISTS frozen (day TEXT PRIMARY KEY, data TEXT NOT NULL)",
    "CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY, value TEXT NOT NULL)",
];
const SELECT_FILES: &str = "SELECT path, mtime, data FROM files";
const SELECT_FROZEN: &str = "SELECT day, data FROM frozen";
const SELECT_META: &str = "SELECT key, value FROM meta";
const PUT_FILE: &str = "INSERT INTO files (path, mtime, data) VALUES (?1, ?2, ?3) ON CONFLICT (path) DO UPDATE SET mtime = ?2, data = ?3";
const DROP_FILE: &str = "DELETE FROM files WHERE path = ?1";
const PUT_FROZEN: &str = "INSERT INTO frozen (day, data) VALUES (?1, ?2) ON CONFLICT (day) DO UPDATE SET data = ?2";
const DROP_FROZEN: &str = "DELETE FROM frozen WHERE day = ?1";
const PUT_META: &str = "INSERT INTO meta (key, value) VALUES (?1, ?2) ON CONFLICT (key) DO UPDATE SET value = ?2";

#[derive(Clone, Debug)]
pub struct Stmt {
    pub sql: &'static str,
    pub params: Vec<Value>,
    pub bytes: usize,
}

fn stmt(sql: &'static str, params: Vec<Value>) -> Stmt {
    let param_bytes: usize = params
        .iter()
        .map(|v| v.as_str().map_or(8, str::len))
        .sum();
    Stmt {
        sql,
        bytes: sql.len() + param_bytes,
        params,
    }
}

#[derive(Clone, Debug, Default)]
pub struct Saved {
    files: BTreeMap<String, (i64, u64)>,
    frozen: BTreeMap<String, String>,
    meta: BTreeMap<&'static str, String>,
}

#[derive(Debug)]
pub struct Loaded {
    pub db: u64,
    pub set_aside: Option<String>,
    pub index: Index,
    pub saved: Saved,
}

fn meta_map(index: &Index) -> BTreeMap<&'static str, String> {
    let mut meta = BTreeMap::from([("updated_at", index.updated_at.to_string())]);
    if let Some(at) = index.prices_updated_at {
        meta.insert("prices_updated_at", at.to_string());
    }
    if !index.prices.is_empty() {
        meta.insert("prices", encode_tsv(&index.prices));
    }
    if index.imported {
        meta.insert("imported", "1".to_owned());
    }
    meta
}

pub struct Diff {
    pub statements: Vec<Stmt>,
    next_saved: Saved,
}

impl Saved {
    pub fn diff(&self, index: &Index) -> Diff {
        let mut statements = Vec::new();
        let mut next_files = BTreeMap::new();
        for (path, file) in &index.files {
            let data = file.to_json();
            let mark = (file.mtime_ms, fnv1a_64(data.as_bytes()));
            if self.files.get(path) != Some(&mark) {
                statements.push(stmt(
                    PUT_FILE,
                    vec![
                        Value::from(path.as_str()),
                        Value::from(mark.0),
                        Value::from(data),
                    ],
                ));
            }
            next_files.insert(path.clone(), mark);
        }
        for old_path in self.files.keys() {
            if !next_files.contains_key(old_path) {
                statements.push(stmt(DROP_FILE, vec![Value::from(old_path.as_str())]));
            }
        }

        let mut next_frozen = BTreeMap::new();
        for (day, counts) in &index.frozen {
            let data = day_tokens_to_val(counts).to_string();
            if self.frozen.get(day) != Some(&data) {
                statements.push(stmt(
                    PUT_FROZEN,
                    vec![Value::from(day.as_str()), Value::from(data.as_str())],
                ));
            }
            next_frozen.insert(day.clone(), data);
        }
        for old_day in self.frozen.keys() {
            if !next_frozen.contains_key(old_day) {
                statements.push(stmt(DROP_FROZEN, vec![Value::from(old_day.as_str())]));
            }
        }

        let next_meta = meta_map(index);
        for (key, value) in &next_meta {
            if self.meta.get(key) != Some(value) {
                statements.push(stmt(
                    PUT_META,
                    vec![Value::from(*key), Value::from(value.as_str())],
                ));
            }
        }

        Diff {
            statements,
            next_saved: Saved {
                files: next_files,
                frozen: next_frozen,
                meta: next_meta,
            },
        }
    }

    pub fn commit(&mut self, next: Saved) {
        *self = next;
    }
}

pub async fn write_batches(
    db: Arc<dyn StoreDb>,
    handle: u64,
    statements: Vec<Stmt>,
) -> Result<(), Failure> {
    let mut iter = statements.into_iter().peekable();
    while iter.peek().is_some() {
        let mut bytes = 0_usize;
        let mut batch = Vec::new();
        while let Some(next) =
            iter.next_if(|cand| batch.is_empty() || bytes + cand.bytes <= BATCH_MAX_BYTES)
        {
            bytes += next.bytes;
            batch.push(json!({ "sql": next.sql, "params": next.params }));
        }
        db.transaction(
            Caller::default(),
            json!({ "db": handle, "statements": batch }),
        )
        .await?;
    }
    Ok(())
}

pub async fn persist(db: Arc<dyn StoreDb>, handle: u64, diff: Diff) -> Result<Saved, Failure> {
    if !diff.statements.is_empty() {
        write_batches(db, handle, diff.statements).await?;
    }
    Ok(diff.next_saved)
}

async fn query_rows(
    db: &dyn StoreDb,
    handle: u64,
    sql: &str,
    mut on_row: impl FnMut(&[Value]) + Movable + 'static,
) -> Result<(), Failure> {
    let (out, handled) = each::<Value>(move |page| {
        if let Some(rows) = page["rows"].as_array() {
            for row in rows {
                if let Some(cols) = row.as_array() {
                    on_row(cols);
                }
            }
        }
    });
    let query = json!({
        "db": handle,
        "sql": sql,
        "params": [],
        "pageRows": 0
    });
    db.query(Caller::default(), query, out).await?;
    handled.done()
}

#[derive(Default)]
struct Reader {
    index: Index,
    saved: Saved,
}

impl Reader {
    fn take_file(&mut self, row: &[Value]) {
        if row.len() < 3 {
            return;
        }
        let (Some(path), Some(mtime), Some(data)) =
            (row[0].as_str(), row[1].as_i64(), row[2].as_str())
        else {
            return;
        };
        let Some(tracked) = TrackedFile::from_json(data) else {
            return;
        };
        self.saved
            .files
            .insert(path.to_owned(), (mtime, fnv1a_64(data.as_bytes())));
        self.index.files.insert(path.to_owned(), Arc::new(tracked));
    }

    fn take_frozen(&mut self, row: &[Value]) {
        if row.len() < 2 {
            return;
        }
        let (Some(day), Some(data)) = (row[0].as_str(), row[1].as_str()) else {
            return;
        };
        let Ok(val) = serde_json::from_str::<Value>(data) else {
            return;
        };
        let Some(tokens) = day_tokens_from_val(&val) else {
            return;
        };
        self.saved.frozen.insert(day.to_owned(), data.to_owned());
        self.index.frozen.insert(day.to_owned(), tokens);
    }

    fn take_meta(&mut self, row: &[Value]) {
        if row.len() < 2 {
            return;
        }
        let (Some(key), Some(value)) = (row[0].as_str(), row[1].as_str()) else {
            return;
        };
        match key {
            "updated_at" => {
                self.index.updated_at = value.parse().unwrap_or(0);
                self.saved.meta.insert("updated_at", value.to_owned());
            }
            "prices_updated_at" => {
                self.index.prices_updated_at = value.parse().ok();
                self.saved
                    .meta
                    .insert("prices_updated_at", value.to_owned());
            }
            "prices" => {
                let parsed = if value.trim_start().starts_with('{') {
                    parse_table(value).unwrap_or_default()
                } else {
                    parse_tsv(value)
                };
                self.index.prices = parsed;
                self.saved.meta.insert("prices", value.to_owned());
            }
            "imported" => {
                self.index.imported = value == "1";
                self.saved.meta.insert("imported", value.to_owned());
            }
            _ => {}
        }
    }
}

pub async fn open(db: Arc<dyn StoreDb>) -> Result<Loaded, Failure> {
    let opened = db
        .open(
            Caller::default(),
            json!({
                "path": DB_PATH,
                "readOnly": false,
                "resetIfDamaged": true
            }),
        )
        .await?;
    let handle = opened["db"].as_u64().unwrap_or(1);
    let set_aside = opened["setAside"].as_str().map(str::to_owned);
    let schema: Vec<Stmt> = SCHEMA.iter().map(|sql| stmt(sql, Vec::new())).collect();
    write_batches(Arc::clone(&db), handle, schema).await?;

    let reader: Arc<Mutex<Reader>> = Arc::default();
    let with_reader = |slot: &Mutex<Reader>, apply: &mut dyn FnMut(&mut Reader)| {
        apply(&mut slot.lock().unwrap_or_else(PoisonError::into_inner));
    };

    let target = Arc::clone(&reader);
    query_rows(&*db, handle, SELECT_FILES, move |row| {
        with_reader(&target, &mut |r| r.take_file(row));
    })
    .await?;

    let target = Arc::clone(&reader);
    query_rows(&*db, handle, SELECT_FROZEN, move |row| {
        with_reader(&target, &mut |r| r.take_frozen(row));
    })
    .await?;

    let target = Arc::clone(&reader);
    query_rows(&*db, handle, SELECT_META, move |row| {
        with_reader(&target, &mut |r| r.take_meta(row));
    })
    .await?;

    let Reader { mut index, saved } =
        std::mem::take(&mut *reader.lock().unwrap_or_else(PoisonError::into_inner));
    index.sanitize();

    Ok(Loaded {
        db: handle,
        set_aside,
        index,
        saved,
    })
}
