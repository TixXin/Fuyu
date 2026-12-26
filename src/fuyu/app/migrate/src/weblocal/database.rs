use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::thread::sleep;
use std::time::Duration;

use crate::weblocal::bytes::{le32, le64, Reader};
use crate::weblocal::table::Entry;
use crate::weblocal::{log, manifest, table, Error};

const ATTEMPTS: u32 = 20;

#[derive(Default, Debug, Clone, Copy)]
pub struct Stats {
    pub tables: usize,
    pub logs: usize,
    pub torn_tails: usize,
    pub attempts: u32,
}

pub struct Snapshot {
    pub values: HashMap<Vec<u8>, Vec<u8>>,
    pub stats: Stats,
}

fn apply(latest: &mut HashMap<Vec<u8>, (u64, Option<Vec<u8>>)>, entry: Entry) {
    match latest.get_mut(&entry.key) {
        Some(held) if held.0 > entry.sequence => {}
        Some(held) => *held = (entry.sequence, entry.value),
        None => {
            latest.insert(entry.key, (entry.sequence, entry.value));
        }
    }
}

pub(super) fn batch(record: &[u8]) -> Result<Vec<Entry>, Error> {
    if record.len() < 12 {
        return Err(Error::corrupt("write batch is too short"));
    }
    let first = le64(record);
    let count = le32(&record[8..]);
    let mut reader = Reader::new(&record[12..]);
    let mut out = Vec::new();
    for index in 0..u64::from(count) {
        let kind = reader.u8()?;
        let key = reader.len_prefixed()?.to_vec();
        let value = match kind {
            0 => None,
            1 => Some(reader.len_prefixed()?.to_vec()),
            other => return Err(Error::unsupported(format!("write batch type {other}"))),
        };
        let sequence = first.checked_add(index).ok_or_else(|| Error::corrupt("write batch numbers run past the end"))?;
        out.push(Entry { key, sequence, value });
    }
    if !reader.is_empty() {
        return Err(Error::corrupt("write batch holds more than it counts"));
    }
    Ok(out)
}

fn file_number(name: &str, extension: &str) -> Option<u64> {
    name.strip_suffix(extension)?.parse().ok()
}

fn once(directory: &Path) -> Result<Snapshot, Error> {
    let current = fs::read_to_string(directory.join("CURRENT"))?;
    let manifest_path = directory.join(current.trim_end());
    let manifest_bytes = fs::read(&manifest_path)?;
    let version = manifest::read(&manifest_bytes)?;
    let mut latest = HashMap::new();
    let mut stats = Stats::default();

    for number in &version.tables {
        let mut path = directory.join(format!("{number:06}.ldb"));
        if !path.exists() {
            path = directory.join(format!("{number:06}.sst"));
        }
        for entry in table::read(&fs::read(path)?)? {
            apply(&mut latest, entry);
        }
        stats.tables += 1;
    }

    let mut logs: Vec<u64> = fs::read_dir(directory)?
        .collect::<std::io::Result<Vec<_>>>()?
        .into_iter()
        .filter_map(|item| file_number(&item.file_name().to_string_lossy(), ".log"))
        .filter(|&number| number >= version.log_number || (version.prev_log_number != 0 && number == version.prev_log_number))
        .collect();
    logs.sort_unstable();
    if version.log_number != 0 && !logs.contains(&version.log_number) {
        return Err(Error::corrupt("the log the manifest names is gone"));
    }
    for number in logs {
        let read = log::records(&fs::read(directory.join(format!("{number:06}.log")))?)?;
        stats.torn_tails += usize::from(read.torn_tail);
        for record in read.records {
            for entry in batch(&record)? {
                apply(&mut latest, entry);
            }
        }
        stats.logs += 1;
    }

    let still = fs::read_to_string(directory.join("CURRENT"))?;
    if still != current || fs::metadata(&manifest_path)?.len() != manifest_bytes.len() as u64 {
        return Err(Error::Moved);
    }

    let values = latest.into_iter().filter_map(|(key, (_, value))| value.map(|value| (key, value))).collect();
    Ok(Snapshot { values, stats })
}

pub fn read(directory: &Path) -> Result<Snapshot, Error> {
    let mut attempt = 1;
    loop {
        match once(directory) {
            Ok(mut snapshot) => {
                snapshot.stats.attempts = attempt;
                return Ok(snapshot);
            }
            Err(error) if attempt < ATTEMPTS && error.may_pass() => {
                attempt += 1;
                sleep(Duration::from_millis(50));
            }
            Err(error) => return Err(error),
        }
    }
}
