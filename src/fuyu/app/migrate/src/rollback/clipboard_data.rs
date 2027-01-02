use std::{collections::BTreeMap, io};

use rusqlite::{Connection, params};
use serde_json::{Map, Value, json};

use super::current::{damaged, rows, tombstone};

#[derive(Default)]
pub(super) struct Snippets {
    pub(super) phrases: Vec<Value>,
    pub(super) links: Vec<Value>,
    gone_phrases: Vec<Value>,
    gone_links: Vec<Value>,
}

#[derive(Default)]
pub(super) struct Favorites {
    pub(super) items: Vec<Value>,
    pub(super) images: usize,
}

fn ordered(mut items: BTreeMap<String, Value>, order: &Value) -> io::Result<Vec<Value>> {
    let mut sorted = Vec::new();
    if !order.is_null() {
        for id in order.as_array().ok_or_else(damaged)? {
            if let Some(item) = items.remove(id.as_str().ok_or_else(damaged)?) {
                sorted.push(item);
            }
        }
    }
    sorted.extend(items.into_values());
    Ok(sorted)
}

impl Snippets {
    pub(super) fn read(db: &Connection) -> io::Result<Self> {
        let mut all = rows(db, "SELECT key,value FROM kept")?;
        let order: Value = all.remove("order").map(|text| serde_json::from_str(&text)).transpose()?.unwrap_or_default();
        let mut saved = Self::default();
        let (mut phrases, mut links) = (BTreeMap::new(), BTreeMap::new());
        for (key, text) in all {
            let Some((kind, id)) = key.split_once(':') else { continue };
            if id.is_empty() {
                return Err(damaged());
            }
            match kind {
                "p" | "l" => {
                    let mut item: Value = serde_json::from_str(&text)?;
                    let content = if kind == "p" { "text" } else { "url" };
                    if item[content].as_str().is_none_or(str::is_empty) || !item["title"].is_string() {
                        return Err(damaged());
                    }
                    item["id"] = id.into();
                    if let Some(at) = item.as_object_mut().and_then(|item| item.remove("changedAt")).and_then(|at| at.as_u64()) {
                        item["updatedAt"] = format!("{at:015}-000000-fuyu").into();
                        item["deviceId"] = "fuyu".into();
                    }
                    let target = if kind == "p" { &mut phrases } else { &mut links };
                    target.insert(id.to_owned(), item);
                }
                "xp" | "xl" => {
                    let target = if kind == "xp" { &mut saved.gone_phrases } else { &mut saved.gone_links };
                    target.push(tombstone(id, text.parse().map_err(|_| damaged())?));
                }
                _ => {}
            }
        }
        saved.phrases = ordered(phrases, &order["phrases"])?;
        saved.links = ordered(links, &order["links"])?;
        for (index, link) in saved.links.iter_mut().enumerate() {
            link["sortKey"] = format!("{:06}", index + 1).into();
        }
        Ok(saved)
    }

    pub(super) fn apply_links(&self, doc: &mut Map<String, Value>) -> io::Result<()> {
        if doc.get("version").is_some_and(|v| v.as_u64().is_none_or(|v| v > 2)) {
            return Err(damaged());
        }
        doc.insert("version".into(), 2.into());
        doc.insert("links".into(), Value::Array(self.links.clone()));
        doc.insert("tombstones".into(), Value::Array(self.gone_links.clone()));
        Ok(())
    }
}

impl Favorites {
    pub(super) fn read(db: &Connection) -> io::Result<Self> {
        let mut kept = Self::default();
        let mut query = db.prepare("SELECT id,body FROM items ORDER BY copied_at DESC").map_err(io::Error::other)?;
        let items = query.query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))
            .map_err(io::Error::other)?;
        for row in items {
            let (id, body) = row.map_err(io::Error::other)?;
            let mut item: Value = serde_json::from_str(&body)?;
            if item["id"] != id || !item["favorite"].is_boolean() {
                return Err(damaged());
            }
            if item["favorite"] != true {
                continue;
            }
            if item["kind"] == "image" {
                kept.images += 1;
                continue;
            }
            if !matches!(item["kind"].as_str(), Some("text" | "files")) || !item["hash"].is_string()
                || !item["copiedAt"].is_i64() || !item["createdAt"].is_i64() || !item["preview"].is_string()
            {
                return Err(damaged());
            }
            if item["long"] == true {
                let (text, html): (Option<String>, Option<String>) = db.query_row(
                    "SELECT text,html FROM texts WHERE id=?1", [&id], |row| Ok((row.get(0)?, row.get(1)?)),
                ).map_err(io::Error::other)?;
                let Some(fields) = item.as_object_mut() else {
                    return Err(damaged());
                };
                fields.remove("long");
                match text {
                    Some(text) => {
                        fields.insert("text".into(), text.into());
                    }
                    None => {
                        fields.remove("text");
                    }
                }
                match html {
                    Some(html) => {
                        fields.insert("html".into(), html.into());
                    }
                    None => {
                        fields.remove("html");
                    }
                }
            }
            kept.items.push(item);
        }
        Ok(kept)
    }

    fn apply(&self, db: &Connection) -> io::Result<()> {
        for (id, body) in rows(db, "SELECT id,body FROM items")? {
            let mut item: Value = serde_json::from_str(&body)?;
            if item["favorite"] == true && item["kind"] != "image" {
                item["favorite"] = false.into();
                db.execute("UPDATE items SET body=?1 WHERE id=?2", params![item.to_string(), id])
                    .map_err(io::Error::other)?;
            }
        }
        for item in &self.items {
            let id = item["id"].as_str().ok_or_else(damaged)?;
            let hash = item["hash"].as_str().ok_or_else(damaged)?;
            let at = item["copiedAt"].as_i64().ok_or_else(damaged)?;
            db.execute("INSERT OR REPLACE INTO items(id,hash,copied_at,body) VALUES(?1,?2,?3,?4)",
                params![id, hash, at, item.to_string()]).map_err(io::Error::other)?;
        }
        Ok(())
    }
}

pub(super) fn apply(copy: &Connection, snippets: Option<&Snippets>, favorites: Option<&Favorites>) -> io::Result<()> {
    let db = copy.unchecked_transaction().map_err(io::Error::other)?;
    let empty: bool = db.query_row("SELECT count(*)=0 FROM sqlite_master WHERE type='table'", [], |row| row.get(0))
        .map_err(io::Error::other)?;
    if empty {
        db.execute_batch("CREATE TABLE meta(key TEXT PRIMARY KEY,value TEXT NOT NULL);
            CREATE TABLE items(id TEXT PRIMARY KEY,hash TEXT NOT NULL,copied_at INTEGER NOT NULL,body TEXT NOT NULL);
            CREATE INDEX items_hash ON items(hash);
            INSERT INTO meta VALUES('schema','1')").map_err(io::Error::other)?;
        let settings = json!({"enabled":true,"captureImages":true,"maxItems":30});
        db.execute("INSERT INTO meta VALUES('settings',?1)", [settings.to_string()]).map_err(io::Error::other)?;
    }
    let meta = rows(&db, "SELECT key,value FROM meta WHERE key IN ('schema','settings')")?;
    if meta.get("schema").map(String::as_str) != Some("1")
        || !serde_json::from_str::<Value>(meta.get("settings").ok_or_else(damaged)?)?.is_object()
    {
        return Err(damaged());
    }
    for key in ["backupSha256", "backupHashes", "backupSnippets", "backupSince", "backupOpenCount"] {
        db.execute("DELETE FROM meta WHERE key=?1", [key]).map_err(io::Error::other)?;
    }
    if let Some(data) = snippets {
        for (key, items) in [("snippets", &data.phrases), ("snippetTombstones", &data.gone_phrases)] {
            db.execute("INSERT OR REPLACE INTO meta(key,value) VALUES(?1,?2)", params![key, serde_json::to_string(items)?])
                .map_err(io::Error::other)?;
        }
    }
    if let Some(data) = favorites {
        data.apply(&db)?;
        let order: Vec<String> = {
            let mut query = db.prepare("SELECT id FROM items ORDER BY copied_at DESC, id ASC").map_err(io::Error::other)?;
            let ids = query.query_map([], |row| row.get(0)).map_err(io::Error::other)?;
            ids.collect::<rusqlite::Result<_>>().map_err(io::Error::other)?
        };
        db.execute("INSERT OR REPLACE INTO meta(key,value) VALUES('order',?1)", [serde_json::to_string(&order)?])
            .map_err(io::Error::other)?;
    }
    db.commit().map_err(io::Error::other)
}
