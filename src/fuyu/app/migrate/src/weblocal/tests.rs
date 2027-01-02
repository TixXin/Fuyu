use std::fs;
use std::path::PathBuf;

use crate::weblocal::sqlite::{self, Scratch};
use crate::weblocal::storage::{self, MAC_ORIGIN, WINDOWS_ORIGIN};
use crate::weblocal::{bytes, database, log, manifest, Error};

fn record(kind: u8, payload: &[u8]) -> Vec<u8> {
    let mut checked = vec![kind];
    checked.extend_from_slice(payload);
    let masked = crc32c::crc32c(&checked).rotate_right(15).wrapping_add(0xa282_ead8);
    let mut out = masked.to_le_bytes().to_vec();
    out.extend_from_slice(&(payload.len() as u16).to_le_bytes());
    out.extend_from_slice(&checked);
    out
}

fn prefixed(out: &mut Vec<u8>, bytes: &[u8]) {
    out.push(bytes.len() as u8);
    out.extend_from_slice(bytes);
}

fn batch(sequence: u64, key: &[u8], value: &[u8]) -> Vec<u8> {
    let mut out = sequence.to_le_bytes().to_vec();
    out.extend_from_slice(&1u32.to_le_bytes());
    out.push(1);
    prefixed(&mut out, key);
    prefixed(&mut out, value);
    out
}

fn edit() -> Vec<u8> {
    record(1, &[2, 3])
}

fn stored(origin: &str, key: u8) -> Vec<u8> {
    let mut full = vec![b'_'];
    full.extend_from_slice(origin.as_bytes());
    full.extend_from_slice(&[0, 1, key]);
    full
}

fn database(name: &str, manifest: &[u8], log: &[u8]) -> PathBuf {
    let directory = std::env::temp_dir().join(format!("fuyu-migrate-test-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&directory);
    fs::create_dir_all(&directory).expect("folder");
    fs::write(directory.join("CURRENT"), "MANIFEST-000001\n").expect("current");
    fs::write(directory.join("MANIFEST-000001"), manifest).expect("manifest");
    fs::write(directory.join("000003.log"), log).expect("log");
    directory
}

fn read(name: &str, manifest: &[u8], log: &[u8], origin: &str) -> Result<storage::LocalStorage, Error> {
    let directory = database(name, manifest, log);
    let result = storage::read(&directory, origin);
    let _ = fs::remove_dir_all(&directory);
    result
}

fn version() -> Vec<u8> {
    record(1, &batch(1, b"VERSION", b"1"))
}

fn two() -> (Vec<u8>, Vec<u8>) {
    let first = record(1, &batch(1, &stored(WINDOWS_ORIGIN, b'a'), &[1, b'x']));
    let second = record(1, &batch(2, &stored(WINDOWS_ORIGIN, b'b'), &[1, b'y']));
    ([version(), first].concat(), second)
}

#[test]
fn whole_data_is_read() {
    let (first, second) = two();
    let found = read("whole", &edit(), &[first, second].concat(), WINDOWS_ORIGIN).expect("read");
    assert_eq!((found.items.len(), found.stats.torn_tails), (2, 0));
}

#[test]
fn wrong_origin_is_an_error() {
    let (first, second) = two();
    let result = read("origin", &edit(), &[first, second].concat(), "http://somewhere.else");
    assert!(matches!(result, Err(Error::Empty(_))));
}

#[test]
fn unfinished_last_record_is_counted() {
    let (first, second) = two();
    let cut = [first, second[..second.len() - 3].to_vec()].concat();
    let found = read("cut", &edit(), &cut, WINDOWS_ORIGIN).expect("read");
    assert_eq!((found.items.len(), found.stats.torn_tails), (1, 1));
}

#[test]
fn damage_before_the_end_fails() {
    let (mut first, second) = two();
    first[10] ^= 0xff;
    let result = read("middle", &edit(), &[first, second].concat(), WINDOWS_ORIGIN);
    assert!(matches!(result, Err(Error::Corrupt(_))));
}

#[test]
fn a_piece_without_its_first_part_fails() {
    let (first, _) = two();
    let orphan = record(4, b"tail");
    assert!(log::records(&[orphan, first].concat()).is_err());
}

#[test]
fn a_piece_without_its_last_part_fails() {
    let (first, _) = two();
    let head = record(2, b"head");
    assert!(log::records(&[head, first].concat()).is_err());
}

#[test]
fn an_empty_first_fragment_without_a_last_part_fails() {
    let (first, _) = two();
    let empty_head = record(2, b"");
    assert!(log::records(&[empty_head.clone(), first].concat()).is_err());
    assert!(log::records(&[empty_head, record(2, b"next")].concat()).is_err());
}

#[test]
fn empty_or_damaged_manifest_fails() {
    assert!(manifest::read(&[]).is_err());
    let mut bad = edit();
    bad[0] ^= 0xff;
    assert!(manifest::read(&bad).is_err());
    assert!(manifest::read(&[edit(), edit()[..5].to_vec()].concat()).is_err());
    assert!(manifest::read(&record(1, &[3, 9])).is_err());
    assert!(manifest::read(&edit()).is_ok());
}

#[test]
fn unknown_sqlite_version_is_an_error() {
    for (version, readable) in [("1", true), ("2", false)] {
        let path = std::env::temp_dir().join(format!("fuyu-migrate-test-{}-sqlite-{version}", std::process::id()));
        let _ = fs::remove_file(&path);
        let connection = rusqlite::Connection::open(&path).expect("database");
        connection
            .execute_batch(&format!(
                "create table meta(key text, value text); insert into meta values ('version', '{version}');
                 create table maps(row_id integer primary key, storage_key blob);
                 create table map_entries(map_id integer, key blob, value blob, value_compression_type integer);
                 insert into maps values (1, cast('{WINDOWS_ORIGIN}/' as blob));
                 insert into map_entries values (1, x'0161', x'0162', 0);"
            ))
            .expect("schema");
        drop(connection);
        let read = storage::read(&path, WINDOWS_ORIGIN);
        assert_eq!(read.is_ok(), readable, "version {version}");
        if !readable {
            assert!(matches!(read, Err(Error::Unsupported(_))));
        }
        let _ = fs::remove_file(&path);
    }
}

#[test]
fn a_store_nothing_was_ever_written_to_reads_as_empty() {
    let found = read("fresh", &edit(), &version(), WINDOWS_ORIGIN).expect("read");
    assert!(found.items.is_empty());
}

#[test]
fn an_empty_result_without_the_version_record_is_an_error() {
    assert!(matches!(read("bare", &edit(), &[], WINDOWS_ORIGIN), Err(Error::Corrupt(_))));
}

#[test]
fn a_missing_store_and_a_missing_log_are_told_apart() {
    let nowhere = std::env::temp_dir().join("fuyu-migrate-test-nowhere");
    assert!(matches!(storage::read(&nowhere, WINDOWS_ORIGIN), Err(Error::Missing(_))));
    let directory = database("gone", &edit(), &version());
    fs::remove_file(directory.join("000003.log")).expect("remove");
    assert!(matches!(storage::read(&directory, WINDOWS_ORIGIN), Err(Error::Corrupt(_))));
    let _ = fs::remove_dir_all(&directory);
}

fn link_folder(link: &std::path::Path, to: &std::path::Path) {
    #[cfg(unix)]
    std::os::unix::fs::symlink(to, link).unwrap();
    #[cfg(windows)]
    assert!(std::process::Command::new("cmd").args(["/C", "mklink", "/J"]).arg(link).arg(to).output().unwrap().status.success());
}

#[test]
fn the_scratch_place_has_to_be_a_folder_of_its_own() {
    let base = tempfile::tempdir().unwrap();
    let target = base.path().join("theirs");
    fs::create_dir_all(target.join("123-1-0")).unwrap();
    fs::write(target.join("123-1-0/keep.txt"), "mine").unwrap();
    let database = base.path().join("database");
    fs::write(&database, "pages").unwrap();
    let root = base.path().join("scratch");
    link_folder(&root, &target);
    sqlite::clear_in(&root);
    assert!(Scratch::copy_into(&root, &database).is_err());
    assert_eq!(fs::read_to_string(target.join("123-1-0/keep.txt")).unwrap(), "mine");
    assert_eq!(fs::read_dir(&target).unwrap().count(), 1);
}

#[test]
fn only_scratch_folders_of_other_runs_are_cleared() {
    let root = tempfile::tempdir().unwrap();
    let ours = format!("{}-7-0", std::process::id());
    for name in ["123-1-0", "holiday pictures", ours.as_str()] {
        fs::create_dir_all(root.path().join(name)).unwrap();
        fs::write(root.path().join(name).join("file"), "x").unwrap();
    }
    sqlite::clear_in(root.path());
    let mut left: Vec<String> = fs::read_dir(root.path()).unwrap().flatten().map(|entry| entry.file_name().to_string_lossy().into_owned()).collect();
    left.sort();
    let mut kept = vec!["holiday pictures".to_owned(), ours];
    kept.sort();
    assert_eq!(left, kept);
}

fn webkit(root: &std::path::Path, host: (&str, &str), pairs: &[(&str, &str)]) -> rusqlite::Connection {
    let part = |text: &str| [&u32::try_from(text.len()).unwrap().to_le_bytes()[..], &[1], text.as_bytes()].concat();
    let origin = [part(host.0), part(host.1), vec![0]].concat();
    let own = root.join("WebsiteData").join("Default").join(host.0).join(host.0);
    fs::create_dir_all(own.join("LocalStorage")).unwrap();
    fs::write(own.join("origin"), [origin.clone(), origin].concat()).unwrap();
    let database = rusqlite::Connection::open(own.join("LocalStorage").join("localstorage.sqlite3")).unwrap();
    database
        .execute_batch("pragma journal_mode = wal; pragma wal_autocheckpoint = 0; create table ItemTable (key TEXT, value BLOB);")
        .unwrap();
    for (key, value) in pairs {
        let value: Vec<u8> = value.encode_utf16().flat_map(u16::to_le_bytes).collect();
        database.execute("insert into ItemTable values (?1, ?2)", rusqlite::params![key, value]).unwrap();
    }
    database
}

#[test]
fn a_webkit_folder_that_never_stored_anything_is_missing() {
    let root = tempfile::tempdir().unwrap();
    fs::create_dir_all(root.path().join("WebsiteData")).unwrap();
    let found = storage::read(root.path(), MAC_ORIGIN).map(|found| found.items.len());
    assert!(matches!(found, Err(Error::Missing(_))), "{found:?}");
}

#[test]
fn a_webkit_folder_holding_only_another_origin_is_not_taken_for_a_new_computer() {
    let root = tempfile::tempdir().unwrap();
    let _database = webkit(root.path(), ("https", "other.invalid"), &[("a", "b")]);
    let found = storage::read(root.path(), MAC_ORIGIN).map(|found| found.items.len());
    assert!(matches!(found, Err(Error::Empty(_))), "{found:?}");
}

#[test]
fn an_emptied_webkit_table_is_an_error_and_is_still_counted() {
    let root = tempfile::tempdir().unwrap();
    let _database = webkit(root.path(), ("tauri", "localhost"), &[]);
    let found = storage::read(root.path(), MAC_ORIGIN).map(|found| found.items.len());
    assert!(matches!(found, Err(Error::Empty(_))), "{found:?}");
    let origins = storage::origins(root.path()).unwrap();
    assert_eq!(origins.get(MAC_ORIGIN), Some(&0));
}

#[test]
fn a_webkit_store_with_entries_is_read() {
    let root = tempfile::tempdir().unwrap();
    let _database = webkit(root.path(), ("tauri", "localhost"), &[("fuyu-locale", "zh-CN")]);
    let found = storage::read(root.path(), MAC_ORIGIN).map(|found| found.items.len());
    assert_eq!(found.ok(), Some(1));
}

#[test]
fn damaged_numbers_and_oversized_blocks_are_refused() {
    let mut endless = vec![0x80u8; 9];
    endless.push(0x02);
    assert!(bytes::Reader::new(&endless).varint().is_err());
    let mut highest = vec![0xff; 9];
    highest.push(0x01);
    assert_eq!(bytes::Reader::new(&highest).varint().unwrap(), u64::MAX);
    assert!(bytes::unpack_snappy(&[0x80, 0x80, 0x80, 0x80, 0x04]).is_err());

    let mut batch = u64::MAX.to_le_bytes().to_vec();
    batch.extend(2u32.to_le_bytes());
    batch.extend([0, 1, b'a', 0, 1, b'b']);
    assert!(database::batch(&batch).is_err());
}

#[test]
fn the_migration_does_not_trust_a_torn_tail() {
    use crate::source::{Stores, Trouble, read_old};
    let mut key = stored(WINDOWS_ORIGIN, b'f');
    key.extend_from_slice(b"uyu-locale");
    let mut log = record(1, &batch(2, &key, b"\x01en"));
    log.extend_from_slice(&record(1, &batch(3, &key, b"\x01zh"))[..9]);
    let directory = database("cut-source", &edit(), &log);
    let stores = Stores { leveldb: Some(directory.clone()), sqlite: None };
    let result = read_old(&directory, &stores, WINDOWS_ORIGIN, "0.5.0");
    fs::remove_dir_all(directory).unwrap();
    assert!(matches!(result, Err(Trouble::Unreadable(Error::Incomplete(_)))));
}
