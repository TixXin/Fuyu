//! `db/v1`: a SQLite database per file.

use std::{
    collections::VecDeque,
    sync::{Mutex, PoisonError},
};

use base64::{Engine, engine::general_purpose::STANDARD};
use fuyu_api::{BoxFuture, Caller, Failure, Out, service};
use serde::{Deserialize, Deserializer, Serialize, Serializer, de};

/// The service name.
pub const SERVICE: &str = "db/v1";

/// Rows in one page of a query unless the request says otherwise.
pub const PAGE_ROWS: u32 = 200;
/// The most rows in one page.
pub const MAX_PAGE_ROWS: u32 = 2_000;
/// The most databases one plugin can hold open.
pub const MAX_OPEN: usize = 16;

/// A value of one column or parameter.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    /// SQL NULL.
    Null,
    /// A 64 bit integer.
    Integer(i64),
    /// 浮点数用 `{"f":"1e0"}`，过一次 JavaScript 仍能和整数区分。
    Real(f64),
    /// Text.
    Text(String),
    /// Bytes, sent as `{"base64": "..."}`.
    Blob(Vec<u8>),
}

impl From<fuyu_system_base::Bytes> for Value {
    fn from(bytes: fuyu_system_base::Bytes) -> Self {
        Self::Blob(bytes.0)
    }
}

impl TryFrom<Value> for fuyu_system_base::Bytes {
    type Error = Failure;

    fn try_from(value: Value) -> Result<Self, Failure> {
        match value {
            Value::Blob(data) => Ok(Self(data)),
            _ => Err(Failure::new(Failure::BAD_RESULT, "expected a SQLite blob")),
        }
    }
}

impl Serialize for Value {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Null => serializer.serialize_unit(),
            Self::Integer(value) => serializer.serialize_i64(*value),
            Self::Real(value) => {
                use serde::ser::SerializeMap;
                if !value.is_finite() {
                    return Err(serde::ser::Error::custom("expected a finite SQLite real"));
                }
                let mut map = serializer.serialize_map(Some(1))?;
                map.serialize_entry("f", &format!("{value:e}"))?;
                map.end()
            }
            Self::Text(value) => serializer.serialize_str(value),
            Self::Blob(value) => {
                use serde::ser::SerializeMap;
                let mut map = serializer.serialize_map(Some(1))?;
                map.serialize_entry("base64", &STANDARD.encode(value))?;
                map.end()
            }
        }
    }
}

impl<'de> Deserialize<'de> for Value {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Visit;
        impl<'de> de::Visitor<'de> for Visit {
            type Value = Value;

            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("null, a number, a string, {\"f\": ...} or {\"base64\": ...}")
            }

            fn visit_unit<E>(self) -> Result<Value, E> {
                Ok(Value::Null)
            }

            fn visit_bool<E>(self, value: bool) -> Result<Value, E> {
                Ok(Value::Integer(value.into()))
            }

            fn visit_i64<E>(self, value: i64) -> Result<Value, E> {
                Ok(Value::Integer(value))
            }

            fn visit_u64<E: de::Error>(self, value: u64) -> Result<Value, E> {
                i64::try_from(value)
                    .map(Value::Integer)
                    .map_err(|_| E::custom("the integer is too large"))
            }

            fn visit_f64<E>(self, value: f64) -> Result<Value, E> {
                Ok(Value::Real(value))
            }

            fn visit_str<E>(self, value: &str) -> Result<Value, E> {
                Ok(Value::Text(value.to_owned()))
            }

            fn visit_string<E>(self, value: String) -> Result<Value, E> {
                Ok(Value::Text(value))
            }

            fn visit_map<A: de::MapAccess<'de>>(self, mut map: A) -> Result<Value, A::Error> {
                let entry = map.next_entry::<String, String>()?;
                if map.next_key::<de::IgnoredAny>()?.is_some() {
                    return Err(de::Error::custom("expected a single SQL value"));
                }
                match entry {
                    Some((key, text)) if key == "f" => text.parse::<f64>().ok()
                        .filter(|n| n.is_finite()).map(Value::Real)
                        .ok_or_else(|| de::Error::custom("expected a finite SQLite real")),
                    Some((key, text)) if key == "base64" => STANDARD
                        .decode(text)
                        .map(Value::Blob)
                        .map_err(de::Error::custom),
                    _ => Err(de::Error::custom(
                        "an object value must be {\"base64\": ...} or {\"f\": ...}",
                    )),
                }
            }
        }
        deserializer.deserialize_any(Visit)
    }
}

/// Open a database.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Open {
    /// Relative to the plugin's data folder, or absolute; `:memory:` for a private one in memory.
    pub path: String,
    /// Open an existing file without being able to change it. Use it for another program's
    /// database. No file is made beside it: a database in WAL mode that nobody has open is read as a
    /// file that does not change, and opened again when it has changed. A query that runs just while
    /// its owner starts to write can fail or miss rows; run it again. A database with a `-wal` file
    /// that holds rows and no `-shm` file is refused.
    #[serde(default)]
    pub read_only: bool,
    /// When the file is damaged, move it aside and start an empty one instead of failing.
    #[serde(default)]
    pub reset_if_damaged: bool,
}

impl Open {
    pub fn new(path: String) -> Self {
        Self { path, ..Self::default() }
    }
}

fuyu_api::setters!(Open { with_read_only => read_only: bool, with_reset_if_damaged => reset_if_damaged: bool });

/// An open database.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Opened {
    /// The handle for every later call.
    pub db: u64,
    /// Where the damaged file went, when it was moved aside.
    pub set_aside: Option<String>,
}

impl Opened {
    pub fn new(db: u64) -> Self {
        Self { db, set_aside: None }
    }
}

fuyu_api::setters!(Opened { with_set_aside => set_aside: Option<String> });

/// One SQL statement and its parameters.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct Statement {
    /// Exactly one statement, with `?` placeholders.
    pub sql: String,
    /// One per placeholder.
    pub params: Vec<Value>,
}

impl Statement {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Statement { with_sql => sql: String, with_params => params: Vec<Value> });

/// Run one statement.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Execute {
    /// The database.
    pub db: u64,
    /// The statement.
    #[serde(flatten)]
    pub statement: Statement,
}

impl Execute {
    pub const fn new(db: u64, statement: Statement) -> Self {
        Self { db, statement }
    }
}

/// What a statement changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Changes {
    /// Rows inserted, updated or deleted.
    pub changes: u64,
    /// The rowid of the last inserted row.
    pub last_insert_rowid: i64,
}

impl Changes {
    pub const fn new(changes: u64, last_insert_rowid: i64) -> Self {
        Self { changes, last_insert_rowid }
    }
}

/// Read rows, a page at a time.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Query {
    /// The database.
    pub db: u64,
    /// The statement.
    #[serde(flatten)]
    pub statement: Statement,
    /// Rows per page; 0 means [`PAGE_ROWS`].
    #[serde(default)]
    pub page_rows: u32,
}

impl Query {
    pub fn new(db: u64, statement: Statement) -> Self {
        Self { db, statement, page_rows: Default::default() }
    }
}

fuyu_api::setters!(Query { with_page_rows => page_rows: u32 });

/// Some of the rows of a query. A query always sends at least one page.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Page {
    /// Column names.
    pub columns: Vec<String>,
    /// Rows, each in column order.
    pub rows: Vec<Vec<Value>>,
}

impl Page {
    pub const fn new(columns: Vec<String>, rows: Vec<Vec<Value>>) -> Self {
        Self { columns, rows }
    }
}

/// Run several statements as one: all of them or none.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Transaction {
    /// The database.
    pub db: u64,
    /// In order.
    pub statements: Vec<Statement>,
}

impl Transaction {
    pub const fn new(db: u64, statements: Vec<Statement>) -> Self {
        Self { db, statements }
    }
}

/// Close a database.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Close {
    /// The database.
    pub db: u64,
}

impl Close {
    pub const fn new(db: u64) -> Self {
        Self { db }
    }
}

/// Which database to hear about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Watch {
    /// The database.
    pub db: u64,
}

impl Watch {
    pub const fn new(db: u64) -> Self {
        Self { db }
    }
}

/// The rows of one table that changed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct TableChange {
    /// The table.
    pub table: String,
    /// Rowids, in the order first seen.
    pub rows: Vec<i64>,
    /// There were more than are listed; read the table again.
    #[serde(default)]
    pub truncated: bool,
}

impl TableChange {
    pub fn new(table: String, rows: Vec<i64>) -> Self {
        Self { table, rows, truncated: Default::default() }
    }
}

fuyu_api::setters!(TableChange { with_truncated => truncated: bool });

/// Something was committed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Changed {
    /// Your handle of the database.
    pub db: u64,
    /// Per table.
    pub tables: Vec<TableChange>,
}

impl Changed {
    pub const fn new(db: u64, tables: Vec<TableChange>) -> Self {
        Self { db, tables }
    }
}

service! {
    /// A SQLite database per file.
    pub trait Db as DbV1 = "db/v1" {
        /// Open a database.
        async fn open(Open) -> Opened;
        /// Run one statement.
        async fn execute(Execute) -> Changes;
        /// Run several statements as one.
        async fn transaction(Transaction) -> Vec<Changes>;
        /// Close a database.
        async fn close(Close) -> ();
        /// Read rows.
        stream fn query(Query) -> Page;
        /// Rows changed. `WITHOUT ROWID` tables are not reported.
        event changed(Watch) -> Changed;
    }
}

const PAGE_BYTES: usize = 1 << 20;

/// A database for plugin tests: it records what was run and answers queries with the pages queued
/// by [`FakeDb::answer`].
#[derive(Default)]
pub struct FakeDb {
    ran: Mutex<Vec<Statement>>,
    pages: Mutex<VecDeque<Page>>,
}

impl FakeDb {
    /// Queue the answer of the next query.
    pub fn answer(&self, page: Page) {
        self.pages
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push_back(page);
    }

    /// Every statement run so far.
    pub fn ran(&self) -> Vec<Statement> {
        self.ran
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn record(&self, statement: Statement) -> Changes {
        self.ran
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(statement);
        Changes {
            changes: 1,
            last_insert_rowid: 1,
        }
    }
}

impl Db for FakeDb {
    fn open(&self, _caller: Caller, _request: Open) -> BoxFuture<'_, Result<Opened, Failure>> {
        Box::pin(async move {
            Ok(Opened {
                db: 1,
                set_aside: None,
            })
        })
    }

    fn execute(
        &self,
        _caller: Caller,
        request: Execute,
    ) -> BoxFuture<'_, Result<Changes, Failure>> {
        Box::pin(async move { Ok(self.record(request.statement)) })
    }

    fn transaction(
        &self,
        _caller: Caller,
        request: Transaction,
    ) -> BoxFuture<'_, Result<Vec<Changes>, Failure>> {
        Box::pin(async move {
            Ok(request
                .statements
                .into_iter()
                .map(|one| self.record(one))
                .collect())
        })
    }

    fn close(&self, _caller: Caller, _request: Close) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(async move { Ok(()) })
    }

    fn query(
        &self,
        _caller: Caller,
        request: Query,
        out: Out<Page>,
    ) -> BoxFuture<'_, Result<(), Failure>> {
        Box::pin(async move {
            self.record(request.statement);
            let page = self
                .pages
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .pop_front();
            let Page { columns, rows } = page.unwrap_or(Page {
                columns: Vec::new(),
                rows: Vec::new(),
            });
            let (mut held, mut bytes) = (Vec::new(), 0);
            for row in rows {
                let size = serde_json::to_vec(&row).map_or(0, |row| row.len());
                if !held.is_empty() && bytes + size > PAGE_BYTES {
                    bytes = 0;
                    out.send(&Page {
                        columns: columns.clone(),
                        rows: std::mem::take(&mut held),
                    })?;
                }
                bytes += size;
                held.push(row);
            }
            out.send(&Page {
                columns,
                rows: held,
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fuyu_system_base::Bytes;

    #[test]
    fn sqlite_types_survive_object_bridges_and_old_literals_are_readable() {
        let old = r#"[1,1.0,9007199254740993,-9223372036854775808,9223372036854775807,{"base64":"AP8="}]"#;
        let row: Vec<Value> = serde_json::from_str(old).unwrap();
        assert_eq!(row, [
            Value::Integer(1), Value::Real(1.0), Value::Integer(9007199254740993),
            Value::Integer(i64::MIN), Value::Integer(i64::MAX), Value::Blob(vec![0, 255]),
        ]);
        let wire = serde_json::to_string(&row).unwrap();
        assert_eq!(wire, old.replace("1.0", r#"{"f":"1e0"}"#));
        assert_eq!(serde_json::from_str::<Vec<Value>>(&wire).unwrap(), row);
        let bytes = Bytes::try_from(row.last().unwrap().clone()).unwrap();
        assert_eq!(Value::from(bytes), row[5]);
        for bad in [r#"{"f":"NaN"}"#, r#"{"base64":"","f":"1e0"}"#, "9223372036854775808"] {
            assert!(serde_json::from_str::<Value>(bad).is_err());
        }
    }
}
