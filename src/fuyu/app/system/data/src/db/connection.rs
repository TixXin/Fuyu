use std::{
    collections::BTreeMap,
    ffi::c_int,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use super::opened;
use app_system_base::{Error, Result, clock, files};
use fuyu_system_data::db::{Changes, Page, Statement, TableChange, Value};
use rusqlite::{
    Connection, ErrorCode, OpenFlags,
    config::DbConfig,
    ffi,
    hooks::{AuthAction, Authorization},
    limits::Limit as Cap,
    params_from_iter,
    types::{Value as Sql, ValueRef},
};

const BUSY_WAIT: Duration = Duration::from_secs(5);
const MAX_CHANGED_ROWS: usize = 500;
const MAX_PAGE_BYTES: usize = 1024 * 1024;
const MAX_SQL: usize = 100_000;
const OPS_PER_CHECK: c_int = 1_000;

#[derive(Default)]
struct Pending {
    open: BTreeMap<String, TableChange>,
    committed: bool,
}

#[derive(Default)]
struct Limit {
    until: Option<Instant>,
    cancelled: Option<Box<dyn Fn() -> bool + Send>>,
}

pub struct Store {
    connection: Connection,
    pending: Arc<Mutex<Pending>>,
    limit: Arc<Mutex<Limit>>,
    expired: Arc<AtomicBool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Access {
    Own,
    Outside,
    ReadOnly,
}

pub fn open(path: Option<&Path>, access: Access) -> Result<Store> {
    let Some(path) = path else {
        return prepare(Connection::open_in_memory().map_err(sql_error)?, access);
    };
    let own = access == Access::Own;
    let mut flags = OpenFlags::SQLITE_OPEN_NO_MUTEX;
    if access == Access::ReadOnly {
        flags |= OpenFlags::SQLITE_OPEN_READ_ONLY;
    } else {
        flags |= OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_CREATE;
    }
    if own {
        flags |= OpenFlags::SQLITE_OPEN_NOFOLLOW;
    }
    let connection = Connection::open_with_flags(path, flags).map_err(sql_error)?;
    if own {
        opened::confirm(&connection, path)?;
        opened::confirm_sides(path)?;
    }
    let store = prepare(connection, access)?;
    if own {
        opened::confirm_sides(path)?;
    }
    Ok(store)
}

fn prepare(mut connection: Connection, access: Access) -> Result<Store> {
    connection
        .set_limit(Cap::SQLITE_LIMIT_ATTACHED, 0)
        .map_err(sql_error)?;
    connection
        .set_db_config(DbConfig::SQLITE_DBCONFIG_DEFENSIVE, true)
        .map_err(sql_error)?;
    connection.busy_timeout(BUSY_WAIT).map_err(sql_error)?;
    connection
        .query_row("SELECT count(*) FROM sqlite_schema", [], |row| {
            row.get::<_, i64>(0)
        })
        .map_err(sql_error)?;
    let habits = match access {
        Access::Own => {
            "PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL; PRAGMA foreign_keys=ON;"
        }
        Access::Outside => "PRAGMA foreign_keys=ON;",
        Access::ReadOnly => "",
    };
    connection.execute_batch(habits).map_err(sql_error)?;

    let pending = Arc::new(Mutex::new(Pending::default()));
    let changed = Arc::clone(&pending);
    connection
        .update_hook(Some(move |_, _: &str, table: &str, row: i64| {
            note(&changed, table, row)
        }))
        .map_err(sql_error)?;
    let committed = Arc::clone(&pending);
    connection
        .commit_hook(Some(move || {
            lock(&committed).committed = true;
            false
        }))
        .map_err(sql_error)?;
    let rolled_back = Arc::clone(&pending);
    connection
        .rollback_hook(Some(move || lock(&rolled_back).open.clear()))
        .map_err(sql_error)?;
    let mut dropping: Option<String> = None;
    connection
        .authorizer(Some(move |context: rusqlite::hooks::AuthContext<'_>| {
            guard(&mut dropping, context.action)
        }))
        .map_err(sql_error)?;

    let limit = Arc::new(Mutex::new(Limit::default()));
    let expired = Arc::new(AtomicBool::new(false));
    let (watching, gave_up) = (Arc::clone(&limit), Arc::clone(&expired));
    connection
        .progress_handler(
            OPS_PER_CHECK,
            Some(move || {
                let limit = lock(&watching);
                let stop = limit.until.is_some_and(|until| Instant::now() >= until)
                    || limit
                        .cancelled
                        .as_ref()
                        .is_some_and(|cancelled| cancelled());
                if stop {
                    gave_up.store(true, Ordering::SeqCst);
                }
                stop
            }),
        )
        .map_err(sql_error)?;

    Ok(Store {
        connection,
        pending,
        limit,
        expired,
    })
}

impl Store {
    pub fn limit(&self, budget: Duration, cancelled: impl Fn() -> bool + Send + 'static) {
        self.expired.store(false, Ordering::SeqCst);
        *lock(&self.limit) = Limit {
            until: Some(Instant::now() + budget),
            cancelled: Some(Box::new(cancelled)),
        };
    }

    pub fn finish<T>(&mut self, result: Result<T>) -> (Result<T>, Vec<TableChange>) {
        *lock(&self.limit) = Limit::default();
        let mut result = result;
        if self.expired.swap(false, Ordering::SeqCst) && result.is_err() {
            result = Err(Error::timeout(
                "the statement took too long or was cancelled",
            ));
        }
        if !self.connection.is_autocommit() {
            let _ = self.connection.execute_batch("ROLLBACK");
            if result.is_ok() {
                result = Err(Error::invalid("use transaction instead of BEGIN"));
            }
        }
        let mut pending = lock(&self.pending);
        let changes = if std::mem::take(&mut pending.committed) {
            std::mem::take(&mut pending.open).into_values().collect()
        } else {
            Vec::new()
        };
        (result, changes)
    }

    pub fn execute(&mut self, statement: &Statement) -> Result<Changes> {
        run(&self.connection, statement)
    }

    pub fn transaction(&mut self, statements: &[Statement]) -> Result<Vec<Changes>> {
        let transaction = self.connection.transaction().map_err(sql_error)?;
        let mut all = Vec::with_capacity(statements.len());
        for statement in statements {
            all.push(run(&transaction, statement)?);
        }
        transaction.commit().map_err(sql_error)?;
        Ok(all)
    }

    pub fn query(
        &mut self,
        statement: &Statement,
        page_rows: usize,
        mut send: impl FnMut(Page) -> Result<()>,
    ) -> Result<()> {
        check_length(&statement.sql)?;
        let mut prepared = self.connection.prepare(&statement.sql).map_err(sql_error)?;
        let columns: Vec<String> = prepared.column_names().map(str::to_owned).collect();
        let width = columns.len();
        let mut rows = prepared
            .query(params_from_iter(statement.params.iter().map(to_sql)))
            .map_err(sql_error)?;
        let mut page = Vec::new();
        let mut bytes = 0;
        let mut sent = false;
        while let Some(row) = rows.next().map_err(sql_error)? {
            let mut values = Vec::with_capacity(width);
            for column in 0..width {
                let value = from_sql(row.get_ref(column).map_err(sql_error)?);
                bytes += size(&value);
                values.push(value);
            }
            page.push(values);
            if page.len() >= page_rows || bytes >= MAX_PAGE_BYTES {
                send(Page {
                    columns: columns.clone(),
                    rows: std::mem::take(&mut page),
                })?;
                bytes = 0;
                sent = true;
            }
        }
        if !page.is_empty() || !sent {
            send(Page {
                columns,
                rows: page,
            })?;
        }
        Ok(())
    }
}

fn run(connection: &Connection, statement: &Statement) -> Result<Changes> {
    check_length(&statement.sql)?;
    let vacuum = statement
        .sql
        .trim_start()
        .get(..6)
        .is_some_and(|word| word.eq_ignore_ascii_case("vacuum"));
    if !vacuum {
        return step(connection, statement);
    }
    connection
        .set_limit(Cap::SQLITE_LIMIT_ATTACHED, 1)
        .map_err(sql_error)?;
    let done = step(connection, statement);
    connection
        .set_limit(Cap::SQLITE_LIMIT_ATTACHED, 0)
        .map_err(sql_error)?;
    done
}

fn step(connection: &Connection, statement: &Statement) -> Result<Changes> {
    let mut prepared = connection.prepare(&statement.sql).map_err(sql_error)?;
    let params = params_from_iter(statement.params.iter().map(to_sql));
    let changes = if prepared.column_count() == 0 {
        prepared.execute(params).map_err(sql_error)? as u64
    } else {
        let mut rows = prepared.query(params).map_err(sql_error)?;
        while rows.next().map_err(sql_error)?.is_some() {}
        0
    };
    Ok(Changes {
        changes,
        last_insert_rowid: connection.last_insert_rowid(),
    })
}

fn guard(dropping: &mut Option<String>, action: AuthAction<'_>) -> Authorization {
    match action {
        AuthAction::Attach { filename: "" } => Authorization::Allow,
        AuthAction::Attach { .. } | AuthAction::Detach { .. } => Authorization::Deny,
        AuthAction::Unknown { code, .. } if code == ffi::SQLITE_ATTACH => Authorization::Deny,
        AuthAction::Pragma { pragma_name, .. } if pragma_name.ends_with("_store_directory") => {
            Authorization::Deny
        }
        AuthAction::DropTable { table_name }
        | AuthAction::DropTempTable { table_name }
        | AuthAction::DropVtable { table_name, .. }
        | AuthAction::DropView {
            view_name: table_name,
        }
        | AuthAction::DropTempView {
            view_name: table_name,
        } => {
            *dropping = Some(table_name.to_owned());
            Authorization::Allow
        }
        AuthAction::Delete { table_name } if !table_name.starts_with("sqlite_") => {
            match dropping.take_if(|name| name == table_name) {
                Some(_) => Authorization::Allow,
                None => Authorization::Ignore,
            }
        }
        _ => Authorization::Allow,
    }
}

fn check_length(sql: &str) -> Result<()> {
    if sql.len() > MAX_SQL {
        return Err(Error::invalid("the statement is too long"));
    }
    Ok(())
}

fn note(pending: &Mutex<Pending>, table: &str, row: i64) {
    let mut pending = lock(pending);
    let change = pending
        .open
        .entry(table.to_owned())
        .or_insert_with(|| TableChange {
            table: table.to_owned(),
            rows: Vec::new(),
            truncated: false,
        });
    if change.rows.contains(&row) {
        return;
    }
    if change.rows.len() < MAX_CHANGED_ROWS {
        change.rows.push(row);
    } else {
        change.truncated = true;
    }
}

fn to_sql(value: &Value) -> Sql {
    match value {
        Value::Null => Sql::Null,
        Value::Integer(value) => Sql::Integer(*value),
        Value::Real(value) => Sql::Real(*value),
        Value::Text(value) => Sql::Text(value.clone()),
        Value::Blob(value) => Sql::Blob(value.clone()),
    }
}

fn from_sql(value: ValueRef<'_>) -> Value {
    match value {
        ValueRef::Null => Value::Null,
        ValueRef::Integer(value) => Value::Integer(value),
        ValueRef::Real(value) => Value::Real(value),
        ValueRef::Text(value) => Value::Text(String::from_utf8_lossy(value).into_owned()),
        ValueRef::Blob(value) => Value::Blob(value.to_vec()),
    }
}

fn size(value: &Value) -> usize {
    match value {
        Value::Text(value) => value.len(),
        Value::Blob(value) => value.len() * 4 / 3,
        _ => 8,
    }
}

pub fn sql_error(error: rusqlite::Error) -> Error {
    let message = error.to_string();
    if cfg!(target_os = "macos")
        && matches!(
            error,
            rusqlite::Error::SqliteFailure(failed, _)
                if failed.extended_code == ffi::SQLITE_CANTOPEN_SYMLINK
        )
    {
        return Error::invalid(message);
    }
    match error.sqlite_error_code() {
        Some(ErrorCode::NotADatabase | ErrorCode::DatabaseCorrupt) => Error::damaged(message),
        Some(ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked) => Error::busy(message),
        Some(ErrorCode::ReadOnly) => Error::invalid(message),
        Some(ErrorCode::OperationInterrupted) => Error::timeout(message),
        Some(ErrorCode::AuthorizationForStatementDenied) => Error::invalid(message),
        Some(_) if matches!(error, rusqlite::Error::SqlInputError { .. }) => {
            Error::invalid(message)
        }
        Some(ErrorCode::Unknown | ErrorCode::ConstraintViolation | ErrorCode::TypeMismatch) => {
            Error::invalid(message)
        }
        Some(_) => Error::failed(message),
        None => Error::invalid(message),
    }
}

pub fn set_aside(path: &Path) -> Result<PathBuf> {
    let stamp = clock::wall_ms();
    let aside = |suffix: &str| {
        let mut name = path.as_os_str().to_owned();
        name.push(suffix);
        PathBuf::from(name)
    };
    if !files::real(path).is_ok_and(|real| files::same_path(&real, path)) {
        return Err(Error::failed("the damaged database moved"));
    }
    let kept = aside(&format!(".bad-{stamp}"));
    std::fs::rename(path, &kept)
        .map_err(|error| Error::failed(format!("{}: {error}", path.display())))?;
    for side in ["-wal", "-shm"] {
        let _ = std::fs::rename(aside(side), aside(&format!(".bad-{stamp}{side}")));
    }
    Ok(kept)
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
