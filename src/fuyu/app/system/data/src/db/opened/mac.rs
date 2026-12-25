use app_system_base::{Code, files, test_dir::TestDir};

use super::confirm;
use crate::db::connection;

#[test]
fn confirm_accepts_case_and_unicode_variants_on_macos() {
    let dir = TestDir::new("db-mac-confirm");
    let path = dir.join("Caf\u{00e9}.db");
    let conn = rusqlite::Connection::open(&path).unwrap();
    let real = files::real(&path).unwrap();
    let variant = real.with_file_name("CAFE\u{0301}.DB");
    confirm(&conn, &variant).unwrap();
}

#[test]
fn busy_timeout_recovers_after_another_connection_releases_exclusive_lock() {
    let dir = TestDir::new("db-mac-busy");
    let path = dir.join("shared.db");
    let holder = rusqlite::Connection::open(&path).unwrap();
    holder.execute_batch("CREATE TABLE t(x);").unwrap();
    let mut store = connection::open(Some(&path), connection::Access::Outside).unwrap();
    holder
        .execute_batch("BEGIN EXCLUSIVE; INSERT INTO t VALUES (1);")
        .unwrap();
    let release = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(80));
        holder.execute_batch("COMMIT;").unwrap();
    });
    let done = store
        .execute(&fuyu_system_data::db::Statement {
            sql: "INSERT INTO t VALUES (2)".into(),
            params: vec![],
        })
        .unwrap();
    release.join().unwrap();
    assert_eq!(done.changes, 1);
}

#[test]
fn sqlite_symlink_error_maps_to_invalid() {
    let error = rusqlite::Error::SqliteFailure(
        rusqlite::ffi::Error {
            code: rusqlite::ErrorCode::CannotOpen,
            extended_code: rusqlite::ffi::SQLITE_CANTOPEN_SYMLINK,
        },
        None,
    );
    assert_eq!(connection::sql_error(error).code, Code::Invalid);
}
