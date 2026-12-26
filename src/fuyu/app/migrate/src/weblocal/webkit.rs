use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::thread::sleep;
use std::time::{Duration, SystemTime};

use rusqlite::types::ValueRef;
use rusqlite::Connection;

use crate::weblocal::bytes::Reader;
use crate::weblocal::database::Stats;
use crate::weblocal::sqlite::Scratch;
use crate::weblocal::storage::LocalStorage;
use crate::weblocal::Error;

const ATTEMPTS: u32 = 20;
const WAL_HEADER: u64 = 32;
const INDEX_VERSION: u32 = 3_007_000;
const COLUMNS: [(&str, &str); 2] = [("key", "TEXT"), ("value", "BLOB")];

pub fn is_store(root: &Path) -> bool {
    root.join("WebsiteData").is_dir()
}

fn text(reader: &mut Reader) -> Result<String, Error> {
    let units = u32::from_le_bytes([reader.u8()?, reader.u8()?, reader.u8()?, reader.u8()?]);
    let narrow = reader.u8()? != 0;
    let mut out = Vec::new();
    for _ in 0..units {
        let low = u16::from(reader.u8()?);
        out.push(if narrow { low } else { low | u16::from(reader.u8()?) << 8 });
    }
    String::from_utf16(&out).map_err(|_| Error::corrupt("origin file"))
}

fn origin(reader: &mut Reader) -> Result<String, Error> {
    let scheme = text(reader)?;
    let host = text(reader)?;
    if reader.u8()? == 0 {
        return Ok(format!("{scheme}://{host}"));
    }
    let port = u16::from_le_bytes([reader.u8()?, reader.u8()?]);
    Ok(format!("{scheme}://{host}:{port}"))
}

fn first_party(file: &Path) -> Result<Option<String>, Error> {
    let raw = match fs::read(file) {
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        other => other?,
    };
    let mut reader = Reader::new(&raw);
    let top = origin(&mut reader)?;
    let own = origin(&mut reader)?;
    Ok((top == own).then_some(own))
}

fn folders(parent: &Path) -> Result<Vec<PathBuf>, Error> {
    let mut out = Vec::new();
    for entry in fs::read_dir(parent)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            out.push(entry.path());
        }
    }
    Ok(out)
}

fn beside(database: &Path, tail: &str) -> PathBuf {
    let mut out = database.as_os_str().to_owned();
    out.push(tail);
    out.into()
}

#[derive(Default)]
struct Stores {
    named: BTreeMap<String, Vec<PathBuf>>,
    nameless: bool,
}

impl Stores {
    fn only(&self, origin: &str) -> Result<&Path, Error> {
        match self.named.get(origin).map(Vec::as_slice) {
            Some([database]) => Ok(database),
            Some(_) => Err(Error::unsupported(format!("more than one store for {origin}"))),
            None if self.nameless => Err(Error::corrupt("a store has no origin file")),
            None if !self.named.is_empty() => Err(Error::Empty(origin.into())),
            None => Err(Error::Missing(origin.into())),
        }
    }
}

fn databases(root: &Path) -> Result<Stores, Error> {
    let mut out = Stores::default();
    let default = root.join("WebsiteData").join("Default");
    if !default.try_exists()? {
        return Ok(out);
    }
    for top in folders(&default)? {
        for own in folders(&top)? {
            let database = own.join("LocalStorage").join("localstorage.sqlite3");
            if !database.try_exists()? {
                if beside(&database, "-wal").try_exists()? {
                    return Err(Error::corrupt("a store has lost its main file"));
                }
                continue;
            }
            let origin_file = own.join("origin");
            match first_party(&origin_file)? {
                Some(name) => out.named.entry(name).or_default().push(database),
                None => out.nameless |= !origin_file.try_exists()?,
            }
        }
    }
    Ok(out)
}

fn settled_databases(root: &Path) -> Result<Stores, Error> {
    let mut attempt = 1;
    loop {
        match databases(root) {
            Err(Error::Corrupt(_)) if attempt < ATTEMPTS => {
                attempt += 1;
                sleep(Duration::from_millis(50));
            }
            other => return other,
        }
    }
}

#[derive(PartialEq)]
struct Stamp {
    length: u64,
    modified: SystemTime,
    wal_header: Vec<u8>,
}

fn part(database: &Path, tail: &str) -> Result<File, Error> {
    File::open(beside(database, tail)).map_err(|error| match error.kind() {
        ErrorKind::NotFound => Error::Incomplete(format!("the {tail} file is missing")),
        _ => error.into(),
    })
}

struct Index {
    frames: u32,
    checkpointed: u32,
}

fn index(database: &Path) -> Result<Index, Error> {
    let mut raw = Vec::new();
    part(database, "-shm")?.take(100).read_to_end(&mut raw)?;
    if raw.len() < 100 || raw[12] == 0 {
        return Err(Error::Incomplete("the -shm file is not filled in".into()));
    }
    if raw[..48] != raw[48..96] {
        return Err(Error::Moved);
    }
    let number = |at: usize| u32::from_ne_bytes([raw[at], raw[at + 1], raw[at + 2], raw[at + 3]]);
    if number(0) != INDEX_VERSION {
        return Err(Error::unsupported(format!("-shm version {}", number(0))));
    }
    Ok(Index { frames: number(16), checkpointed: number(96) })
}

fn stamp(database: &Path) -> Result<Stamp, Error> {
    let main = fs::metadata(database)?;
    let mut wal_header = Vec::new();
    part(database, "-wal")?.take(WAL_HEADER).read_to_end(&mut wal_header)?;
    Ok(Stamp { length: main.len(), modified: main.modified()?, wal_header })
}

fn once(database: &Path) -> Result<(Scratch, Connection), Error> {
    let before = stamp(database)?;
    let index = index(database)?;
    let scratch = Scratch::copy_of(database)?;
    if stamp(database)? != before {
        return Err(Error::Moved);
    }
    let connection = Connection::open(scratch.database())?;
    let mode: String = connection.query_row("pragma journal_mode", [], |row| row.get(0))?;
    if mode != "wal" {
        return Err(Error::unsupported(format!("journal mode {mode}")));
    }
    let readable: u32 = connection.query_row("pragma wal_checkpoint(passive)", [], |row| row.get(1))?;
    let main_has_all = readable == 0 && index.checkpointed == index.frames;
    if readable < index.frames && !main_has_all {
        return Err(Error::Incomplete(format!("the -wal file holds {readable} of {} pages", index.frames)));
    }
    Ok((scratch, connection))
}

fn snapshot(database: &Path) -> Result<(Scratch, Connection, u32), Error> {
    let mut attempt = 1;
    loop {
        match once(database) {
            Ok((scratch, connection)) => return Ok((scratch, connection, attempt)),
            Err(Error::Moved | Error::Incomplete(_)) if attempt < ATTEMPTS => {
                attempt += 1;
                sleep(Duration::from_millis(50));
            }
            Err(error) => return Err(error),
        }
    }
}

fn verify(connection: &Connection) -> Result<(), Error> {
    let mut query = connection.prepare("select name, type from pragma_table_info('ItemTable')")?;
    let columns = query.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?.collect::<Result<Vec<(String, String)>, _>>()?;
    if !columns.iter().map(|(name, kind)| (name.as_str(), kind.as_str())).eq(COLUMNS) {
        return Err(Error::unsupported("ItemTable does not have the known columns".into()));
    }
    let health: String = connection.query_row("pragma integrity_check(1)", [], |row| row.get(0))?;
    if health != "ok" {
        return Err(Error::corrupt("the database fails its integrity check"));
    }
    Ok(())
}

fn items(database: &Path) -> Result<LocalStorage, Error> {
    let (_scratch, connection, attempts) = snapshot(database)?;
    verify(&connection)?;
    let mut query = connection.prepare("select key, value from ItemTable")?;
    let mut rows = query.query([])?;
    let mut items = BTreeMap::new();
    while let Some(row) = rows.next()? {
        let ValueRef::Text(key) = row.get_ref(0)? else {
            return Err(Error::unsupported("key is not text".into()));
        };
        let ValueRef::Blob(value) = row.get_ref(1)? else {
            return Err(Error::unsupported("value is not a blob".into()));
        };
        if value.len() % 2 != 0 {
            return Err(Error::corrupt("value has an odd length"));
        }
        let key = std::str::from_utf8(key).map_err(|_| Error::corrupt("key is not UTF-8"))?;
        let units = value.as_chunks::<2>().0.iter().map(|pair| u16::from_le_bytes(*pair)).collect();
        items.insert(key.encode_utf16().collect(), units);
    }
    Ok(LocalStorage { items, stats: Stats { attempts, ..Stats::default() } })
}

pub(crate) fn found(root: &Path) -> Vec<PathBuf> {
    databases(root).map(|stores| stores.named.into_values().flatten().collect()).unwrap_or_default()
}

pub fn read(root: &Path, origin: &str) -> Result<LocalStorage, Error> {
    let found = items(settled_databases(root)?.only(origin)?)?;
    if found.items.is_empty() {
        return Err(Error::Empty(origin.into()));
    }
    Ok(found)
}

pub fn origins(root: &Path) -> Result<BTreeMap<String, usize>, Error> {
    let stores = settled_databases(root)?;
    stores.named.keys().map(|name| Ok((name.clone(), items(stores.only(name)?)?.items.len()))).collect()
}
