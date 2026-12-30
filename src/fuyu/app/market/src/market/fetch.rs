use std::{
    fs,
    io::{Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use app_system_base::{Error, Result as Sent};
use app_system_net::Net;
use base64::{Engine, engine::general_purpose::STANDARD};
use fuyu_system_net::net::{Chunk, Receive, Request};

use super::{Stuck, index::Hosts, picture::LARGEST, place::Place, sign::sha256};

const OWNER: &str = "fuyu";
const CONNECT: Duration = Duration::from_secs(10);
const SILENT: Duration = Duration::from_secs(15);
const WHOLE: Duration = Duration::from_secs(20 * 60);
const SMALL: Duration = Duration::from_secs(2 * 60);
const GITHUB: [&str; 5] = [
    "github.com",
    "raw.githubusercontent.com",
    "objects.githubusercontent.com",
    "release-assets.githubusercontent.com",
    "codeload.github.com",
];
pub const PART: &str = "part";
const NOT_IT: &str = "what came is not the package that was listed";

#[derive(Clone)]
pub struct Fetcher {
    net: Net,
    mirrors: Arc<[String]>,
    hosts: Hosts,
    first: Arc<AtomicUsize>,
}

#[derive(Debug, Clone, Copy)]
pub struct Wanted<'a> {
    pub url: &'a str,
    pub sha256: &'a str,
    pub size: u64,
}

fn millis(time: Duration) -> u32 {
    u32::try_from(time.as_millis()).unwrap_or(u32::MAX)
}

fn is_on_github(url: &str) -> bool {
    let host = url.strip_prefix("https://").and_then(|rest| rest.split('/').next());
    host.is_some_and(|host| GITHUB.iter().any(|known| host.eq_ignore_ascii_case(known)))
}

fn number_after<'h>(headers: &'h [(String, String)], name: &str) -> Option<&'h str> {
    headers.iter().find(|(known, _)| known.eq_ignore_ascii_case(name)).map(|(_, value)| value.as_str())
}

fn begins_at(headers: &[(String, String)]) -> Option<u64> {
    let range = number_after(headers, "content-range")?.trim().strip_prefix("bytes")?.trim();
    range.split('-').next()?.trim().parse().ok()
}

fn failed(error: impl std::fmt::Display) -> Error {
    Error::failed(error.to_string())
}

fn disk(error: std::io::Error) -> Stuck {
    if error.kind() == std::io::ErrorKind::StorageFull {
        Stuck::Disk("磁盘空间不足，请腾出空间后重试。 / Free some disk space and try again.".into())
    } else {
        Stuck::Disk(error.to_string())
    }
}

async fn read(file: PathBuf) -> Result<Vec<u8>, Stuck> {
    let read = tokio::task::spawn_blocking(move || fs::read(file));
    let read = read.await.map_err(|error| Stuck::Disk(error.to_string()))?;
    read.map_err(disk)
}

impl Fetcher {
    pub fn new(net: Net, place: &Place) -> Self {
        Self { net, mirrors: place.mirrors.clone().into(), hosts: place.hosts, first: Arc::default() }
    }

    pub fn mirrored(&self, url: &str) -> Vec<String> {
        if !is_on_github(url) && self.hosts != Hosts::AlsoThisMachine {
            return Vec::new();
        }
        self.mirrors.iter().map(|mirror| format!("{mirror}{url}")).collect()
    }

    fn ways(&self, url: &str) -> Vec<(usize, String)> {
        let mut all: Vec<_> = std::iter::once(url.to_owned()).chain(self.mirrored(url)).enumerate().collect();
        let first = self.first.load(Ordering::Relaxed) % all.len();
        let known = all.remove(first);
        all.insert(0, known);
        all
    }

    async fn ask(&self, url: String, from: u64, whole: Duration, send: impl FnMut(Chunk) -> Sent<()> + Send + 'static) -> Result<(), String> {
        let headers = if from > 0 { vec![("Range".to_owned(), format!("bytes={from}-"))] } else { Vec::new() };
        let request = Request::new(url)
            .with_headers(headers)
            .with_receive(Receive::Base64)
            .with_connect_timeout_ms(millis(CONNECT))
            .with_idle_timeout_ms(millis(SILENT))
            .with_total_timeout_ms(millis(whole));
        self.net.request(OWNER, request, send).await.map_err(|error| error.to_string())
    }

    pub async fn small(&self, url: String, most: usize) -> Result<Vec<u8>, String> {
        let whole = Arc::new(Mutex::new(Vec::new()));
        let kept = Arc::clone(&whole);
        let send = move |chunk| match chunk {
            Chunk::Head { status: 200, .. } | Chunk::End { .. } => Ok(()),
            Chunk::Head { status, .. } => Err(failed(format!("the server answered {status}"))),
            Chunk::Bytes { data, .. } => {
                let bytes = STANDARD.decode(data).map_err(failed)?;
                let mut kept = kept.lock().unwrap_or_else(PoisonError::into_inner);
                if kept.len() + bytes.len() > most {
                    return Err(failed("the answer is too long"));
                }
                kept.extend(bytes);
                Ok(())
            }
            Chunk::Unknown(_) => Ok(()),
            _ => Err(failed("the answer came in another form")),
        };
        self.ask(url, 0, SMALL, send).await?;
        let mut whole = whole.lock().unwrap_or_else(PoisonError::into_inner);
        Ok(std::mem::take(&mut *whole))
    }

    pub async fn picture(&self, url: &str, wanted: &str) -> Result<Vec<u8>, Stuck> {
        let mut why = Stuck::Offline(String::new());
        for (_, url) in self.ways(url) {
            why = match self.small(url, LARGEST).await {
                Ok(bytes) if sha256(&bytes) == wanted => return Ok(bytes),
                Ok(_) => Stuck::NotTrusted(NOT_IT.into()),
                Err(error) => Stuck::Offline(error),
            };
        }
        Err(why)
    }

    async fn rest_of(
        &self,
        url: String,
        part: &Path,
        size: u64,
        told: Arc<dyn Fn(u64) + Send + Sync>,
    ) -> Result<(), Stuck> {
        let mut file = fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(part)
            .map_err(disk)?;
        let mut length = file.seek(SeekFrom::End(0)).map_err(disk)?;
        if length >= size {
            return Ok(());
        }
        let from = length;
        told(length);
        let failure = Arc::new(Mutex::new(None));
        let failed_at = Arc::clone(&failure);
        let reject = move |why: Stuck| {
            let error = failed(&why);
            *failed_at.lock().unwrap_or_else(PoisonError::into_inner) = Some(why);
            error
        };
        let send = move |chunk| {
            let writing = |error| reject(disk(error));
            match chunk {
                Chunk::Head { status: 200, .. } => {
                    file.set_len(0).map_err(writing)?;
                    length = file.seek(SeekFrom::Start(0)).map_err(writing)?;
                    told(length);
                    Ok(())
                }
                Chunk::Head { status: 206, headers, .. } if from > 0 && begins_at(&headers) == Some(from) => Ok(()),
                Chunk::Head { status, .. } => {
                    if matches!(status, 206 | 416) {
                        file.set_len(0).map_err(writing)?;
                    }
                    if status == 416 && from > 0 {
                        return Err(reject(Stuck::NotTrusted(NOT_IT.into())));
                    }
                    Err(reject(Stuck::Refused(format!("插件下载失败 / Plugin download failed (HTTP {status})"))))
                }
                Chunk::Bytes { data, .. } => {
                    let bytes = STANDARD.decode(data).map_err(failed)?;
                    length += bytes.len() as u64;
                    if length > size {
                        file.set_len(0).map_err(writing)?;
                        return Err(reject(Stuck::NotTrusted(NOT_IT.into())));
                    }
                    file.write_all(&bytes).map_err(writing)?;
                    told(length);
                    Ok(())
                }
                Chunk::End { .. } => file.sync_all().map_err(writing),
                Chunk::Unknown(_) => Ok(()),
                _ => Err(failed("the answer came in another form")),
            }
        };
        let result = self.ask(url, from, WHOLE, send).await.map_err(Stuck::Offline);
        let error = failure.lock().unwrap_or_else(PoisonError::into_inner).take();
        error.map_or(result, Err)
    }

    pub async fn package(
        &self,
        wanted: Wanted<'_>,
        folder: &Path,
        told: Arc<dyn Fn(u64) + Send + Sync>,
    ) -> Result<Vec<u8>, Stuck> {
        fs::create_dir_all(folder).map_err(disk)?;
        let part = part_of(folder, wanted.sha256);
        let mut why = Stuck::Offline(String::new());
        for (way, url) in self.ways(wanted.url) {
            for _ in 0..2 {
                let had = fs::metadata(&part).map_or(0, |about| about.len());
                if let Err(error) = self.rest_of(url.clone(), &part, wanted.size, Arc::clone(&told)).await {
                    if matches!(error, Stuck::Disk(_)) {
                        return Err(error);
                    }
                    let has = fs::metadata(&part).map_or(0, |about| about.len());
                    why = error;
                    if has == had {
                        break;
                    }
                    continue;
                }
                let bytes = read(part.clone()).await?;
                if (bytes.len() as u64) < wanted.size {
                    why = Stuck::Offline("the package was cut off".into());
                    if bytes.len() as u64 == had {
                        break;
                    }
                    continue;
                }
                if bytes.len() as u64 == wanted.size && sha256(&bytes) == wanted.sha256 {
                    self.first.store(way, Ordering::Relaxed);
                    return Ok(bytes);
                }
                why = Stuck::NotTrusted(NOT_IT.into());
                fs::remove_file(&part).map_err(disk)?;
                if had == 0 {
                    break;
                }
            }
        }
        Err(why)
    }
}

pub fn part_of(folder: &Path, sha256: &str) -> PathBuf {
    folder.join(format!("{sha256}.{PART}"))
}
