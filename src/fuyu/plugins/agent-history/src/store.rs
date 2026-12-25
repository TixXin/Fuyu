use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use fuyu_plugin::Failure;
use fuyu_plugin::api::Caller;
use fuyu_system_base::pieces::Text;
use fuyu_system_base::timer::{Pace, Timer};
use fuyu_system_base::{Bytes, Content};
use fuyu_system_data::fs::{At, Contents, Fs, Kind, Put, Read, Remove, Rename};

use crate::day;
use crate::model::{MAX_RECORDS, Record, merge_record, parse_line};

pub const HISTORY_DIR: &str = "history";
const PIECE: u64 = 1 << 20;

pub fn day_path(day: &str) -> String {
    format!("{HISTORY_DIR}/{day}.jsonl")
}

pub fn temp_path(day: &str) -> String {
    format!("{HISTORY_DIR}/{day}.jsonl.tmp")
}

pub async fn read_text_file(fs: &dyn Fs, path: &str, pace: &mut Pace) -> Result<Option<String>, Failure> {
    let mut text = Text::default();
    loop {
        let request = Read {
            path: path.to_owned(),
            offset: text.read(),
            length: Some(PIECE),
            blob: false,
        };
        match fs.read(Caller::default(), request).await {
            Ok(Contents { content: Content::Bytes(Bytes(more)), size }) => {
                pace.spend(more.len()).await;
                let Some(done) = text.add(&more, size) else {
                    return Err(Failure::new(Failure::BAD_PARAMS, "invalid utf-8"));
                };
                if done {
                    return Ok(Some(text.done()));
                }
            }
            Ok(Contents { content: Content::Text(whole), .. }) => {
                pace.spend(whole.len()).await;
                return Ok(Some(whole));
            }
            Ok(Contents { content: Content::Blob(_), .. }) => {
                return Err(Failure::new(Failure::UNSUPPORTED, "blob not supported"));
            }
            Err(failure) if failure.code == Failure::NOT_FOUND && text.read() == 0 => {
                return Ok(None);
            }
            Err(failure) => return Err(failure),
        }
    }
}

pub async fn parse_jsonl(text: &str, day: &str, pace: &mut Pace) -> BTreeMap<String, Record> {
    let mut map = BTreeMap::new();
    for line in text.split('\n') {
        if line.is_empty() {
            continue;
        }
        pace.spend(line.len()).await;
        if let Some(record) = parse_line(line, day) {
            map.insert(record.key.clone(), record);
        }
    }
    map
}

async fn serialize_jsonl(records: &BTreeMap<String, Record>, pace: &mut Pace) -> String {
    let mut out = String::new();
    for record in records.values() {
        if let Ok(line) = serde_json::to_string(record) {
            pace.spend(line.len()).await;
            out.push_str(&line);
            out.push('\n');
        }
    }
    out
}

async fn atomic_write(fs: &dyn Fs, day: &str, content: String) -> Result<(), Failure> {
    let _ = fs.create_dir(Caller::default(), At { path: HISTORY_DIR.to_owned() }).await;
    let tmp = temp_path(day);
    fs.write(
        Caller::default(),
        Put {
            path: tmp.clone(),
            content: Content::Text(content),
        },
    )
    .await?;
    fs.rename(
        Caller::default(),
        Rename {
            from: tmp,
            to: day_path(day),
            replace: true,
        },
    )
    .await
}

pub struct Loaded {
    pub days: BTreeMap<String, BTreeMap<String, Record>>,
    pub disk_days: BTreeSet<String>,
    pub loaded_days: BTreeSet<String>,
    pub unread: BTreeSet<String>,
}

pub async fn load_all(fs: Arc<dyn Fs>, timer: Arc<dyn Timer>) -> Result<Loaded, Failure> {
    let mut pace = Pace::new(timer);
    let listing = match fs.list(Caller::default(), At { path: HISTORY_DIR.to_owned() }).await {
        Ok(listing) => listing,
        Err(failure) if failure.code == Failure::NOT_FOUND => {
            return Ok(Loaded {
                days: BTreeMap::new(),
                disk_days: BTreeSet::new(),
                loaded_days: BTreeSet::new(),
                unread: BTreeSet::new(),
            });
        }
        Err(failure) => return Err(failure),
    };
    let mut disk_days = BTreeSet::new();
    for entry in listing.entries {
        if entry.kind == Kind::File
            && let Some(day) = day::parse_day_file(&entry.name)
        {
            disk_days.insert(day.to_owned());
        }
    }
    let mut days = BTreeMap::new();
    let mut loaded_days = BTreeSet::new();
    let mut unread = BTreeSet::new();
    let mut count = 0usize;
    for day in disk_days.iter().rev() {
        if count >= MAX_RECORDS {
            break;
        }
        match read_text_file(&*fs, &day_path(day), &mut pace).await {
            Ok(Some(text)) => {
                let map = parse_jsonl(&text, day, &mut pace).await;
                count += map.len();
                days.insert(day.clone(), map);
                loaded_days.insert(day.clone());
            }
            Ok(None) => {
                loaded_days.insert(day.clone());
            }
            Err(_) => {
                unread.insert(day.clone());
            }
        }
    }
    Ok(Loaded {
        days,
        disk_days,
        loaded_days,
        unread,
    })
}

pub struct FlushJob {
    pub day: String,
    pub rev: u64,
    pub needs_read: bool,
    pub records: BTreeMap<String, Record>,
}

pub struct FlushResult {
    pub written: Vec<(String, u64)>,
    pub merged: Vec<(String, BTreeMap<String, Record>)>,
    pub still_unread: BTreeSet<String>,
    pub failed: BTreeSet<String>,
}

pub async fn flush_days(
    fs: Arc<dyn Fs>,
    timer: Arc<dyn Timer>,
    jobs: Vec<FlushJob>,
    scrub_titles: bool,
) -> FlushResult {
    let mut pace = Pace::new(timer);
    let mut written = Vec::new();
    let mut merged = Vec::new();
    let mut still_unread = BTreeSet::new();
    let mut failed = BTreeSet::new();
    for job in jobs {
        let mut map = if job.needs_read {
            match read_text_file(&*fs, &day_path(&job.day), &mut pace).await {
                Ok(Some(text)) => {
                    let mut disk = parse_jsonl(&text, &job.day, &mut pace).await;
                    for (key, record) in job.records {
                        let next = merge_record(disk.get(&key), record);
                        disk.insert(key, next);
                    }
                    disk
                }
                Ok(None) => job.records,
                Err(_) => {
                    still_unread.insert(job.day);
                    continue;
                }
            }
        } else {
            job.records
        };
        if scrub_titles {
            for record in map.values_mut() {
                record.title = None;
            }
        }
        if job.needs_read {
            merged.push((job.day.clone(), map.clone()));
        }
        let body = serialize_jsonl(&map, &mut pace).await;
        match atomic_write(&*fs, &job.day, body).await {
            Ok(()) => written.push((job.day, job.rev)),
            Err(_) => {
                failed.insert(job.day);
            }
        }
    }
    FlushResult {
        written,
        merged,
        still_unread,
        failed,
    }
}

pub struct PurgeResult {
    pub removed: BTreeSet<String>,
    pub failed: BTreeSet<String>,
}

pub async fn purge_days(fs: Arc<dyn Fs>, days: Vec<String>) -> PurgeResult {
    let mut removed = BTreeSet::new();
    let mut failed = BTreeSet::new();
    for day in days {
        let request = Remove {
            path: day_path(&day),
            recursive: false,
            permanent: true,
        };
        match fs.remove(Caller::default(), request).await {
            Ok(()) => {
                removed.insert(day);
            }
            Err(failure) if failure.code == Failure::NOT_FOUND => {
                removed.insert(day);
            }
            Err(_) => {
                failed.insert(day);
            }
        }
    }
    PurgeResult { removed, failed }
}
