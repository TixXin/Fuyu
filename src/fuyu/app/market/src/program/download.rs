use std::{
    fs::File,
    io::{self, Read, Seek, SeekFrom, Write},
    path::Path,
    sync::{Arc, Mutex, PoisonError},
};

use app_system_base::{Error, replace::reach_disk};
use app_system_net::Net;
use base64::{Engine, engine::general_purpose::STANDARD};
use fuyu_system_net::net::{Chunk, Receive, Request};
use tempfile::NamedTempFile;

use super::{Failure, Kind, Package, Phase, Reporter, store::{inspect, staging}};
use crate::backup::files;

fn copied(kind: &Kind, home: &Path, source: &Path, size: u64) -> Result<NamedTempFile, Failure> {
    let mut temp = NamedTempFile::new_in(staging(kind, home)?)?;
    if size != 0 {
        let mut from = File::open(source)?.take(size);
        if io::copy(&mut from, temp.as_file_mut())? != size {
            return Err(Failure::Size);
        }
    }
    reach_disk(temp.as_file())?;
    Ok(temp)
}

fn verify(package: &Package, archive: &Path, report: &Reporter) -> Result<(), Failure> {
    report.interested()?;
    report.tell(Phase::Verify, package.size);
    let seen = files::look(archive)?;
    if seen.size != package.size {
        Err(Failure::Size)
    } else if seen.sum != package.sha256 {
        Err(Failure::ArchiveHash)
    } else {
        Ok(())
    }
}

pub(super) fn import(
    home: &Path,
    package: &Package,
    source: &Path,
    report: &Reporter,
) -> Result<NamedTempFile, Failure> {
    report.tell(Phase::Import, 0);
    let size = inspect(source, false)?.ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))?;
    if size != package.size {
        return Err(Failure::Size);
    }
    let kept = copied(package.kind, home, source, package.size)?;
    verify(package, kept.path(), report)?;
    Ok(kept)
}

struct Transfer {
    file: File,
    have: u64,
    all: u64,
    report: Reporter,
    source: String,
    failed: Option<Failure>,
}

impl Transfer {
    fn tell(&self) {
        self.report.tell(Phase::Download(self.source.clone()), self.have);
    }

    fn head(&mut self, status: u16, headers: &[(String, String)]) -> Result<(), Failure> {
        let mut ranges = headers.iter().filter(|(key, _)| key.eq_ignore_ascii_case("content-range"));
        match status {
            200 if ranges.next().is_none() => {
                self.file.set_len(0)?;
                self.file.rewind()?;
                self.have = 0;
                self.tell();
            }
            206 if self.have > 0 => {
                let expected = format!("bytes {}-{}/{}", self.have, self.all - 1, self.all);
                if !matches!(ranges.next(), Some((_, v)) if v.trim() == expected) || ranges.next().is_some() {
                    return Err(Failure::Range);
                }
                self.file.seek(SeekFrom::Start(self.have))?;
            }
            200 | 206 | 416 => return Err(Failure::Range),
            other => return Err(Failure::Status(other)),
        }
        for (key, value) in headers {
            if key.eq_ignore_ascii_case("content-length") && value.trim().parse::<u64>() != Ok(self.all - self.have) {
                return Err(Failure::Size);
            }
        }
        Ok(())
    }

    fn take(&mut self, chunk: Chunk) -> Result<(), Failure> {
        self.report.interested()?;
        match chunk {
            Chunk::Head { status, headers, .. } => self.head(status, &headers),
            Chunk::Bytes { data, .. } => {
                let bytes = STANDARD.decode(data).map_err(|_| Failure::Archive)?;
                if bytes.len() as u64 > self.all - self.have {
                    return Err(Failure::Size);
                }
                self.file.write_all(&bytes)?;
                self.have += bytes.len() as u64;
                self.tell();
                Ok(())
            }
            Chunk::End { .. } if self.have == self.all => reach_disk(&self.file).map_err(Failure::from),
            Chunk::End { .. } => Err(Failure::Network("the archive was cut off".into())),
            Chunk::Unknown(_) => Ok(()),
            _ => Err(Failure::Archive),
        }
    }
}

fn request(net: &Net, url: String, redirects: bool, transfer: Transfer) -> Result<(), Failure> {
    let mut headers = vec![("Accept-Encoding".to_owned(), "identity".to_owned())];
    if transfer.have > 0 {
        headers.push(("Range".into(), format!("bytes={}-", transfer.have)));
    }
    let request = Request::new(url)
        .with_headers(headers)
        .with_receive(Receive::Base64)
        .with_no_redirect(!redirects)
        .with_connect_timeout_ms(10_000)
        .with_idle_timeout_ms(20_000)
        .with_total_timeout_ms(1_200_000);
    transfer.tell();
    let done = transfer.report.done.clone();
    let slot = Arc::new(Mutex::new(Some(transfer)));
    let sink = Arc::clone(&slot);
    let send = move |chunk| {
        let mut guard = sink.lock().unwrap_or_else(PoisonError::into_inner);
        let transfer = guard.as_mut().ok_or_else(|| Error::gone("the download was cancelled"))?;
        transfer.take(chunk).map_err(|why| {
            transfer.failed = Some(why);
            Error::failed("the archive did not arrive")
        })
    };
    let result = tokio::runtime::Handle::current().block_on(async {
        tokio::select! {
            biased;
            _ = done.closed() => Err(Failure::Cancelled),
            received = net.request("fuyu", request, send) => received.map_err(|error| Failure::Network(error.to_string())),
        }
    });
    let transfer = slot.lock().unwrap_or_else(PoisonError::into_inner).take().ok_or(Failure::Cancelled)?;
    transfer.failed.map_or(result, Err)
}

pub(super) fn fetch(
    net: &Net,
    sources: &[String],
    package: &Package,
    part: &Path,
    report: &Reporter,
) -> Result<(), Failure> {
    let home = part.parent().ok_or(Failure::BadPath)?;
    let all = package.size;
    let mut failure = Failure::InvalidTable;
    for source in sources {
        let url = format!("{source}/{}{}/{}", package.kind.tag, package.version, package.file);
        for _ in 0..2 {
            report.interested()?;
            let mut have = inspect(part, false)?.unwrap_or(0);
            if have >= all {
                if have == all {
                    match verify(package, part, report) {
                        Ok(()) => return Ok(()),
                        Err(Failure::ArchiveHash | Failure::Size) => {}
                        Err(why) => return Err(why),
                    }
                }
                files::remove(part)?;
                have = 0;
            }
            let file = copied(package.kind, home, part, have)?.persist(part).map_err(|error| error.error)?;
            let transfer = Transfer {
                file, have, all, report: report.clone(), source: source.clone(), failed: None,
            };
            match request(net, url.clone(), package.kind.redirects, transfer).and_then(|()| verify(package, part, report)) {
                Ok(()) => return Ok(()),
                Err(why @ (Failure::Range | Failure::ArchiveHash | Failure::Size)) => {
                    files::remove(part)?;
                    failure = why;
                    if have == 0 {
                        break;
                    }
                }
                Err(why @ (Failure::Status(_) | Failure::Network(_))) => {
                    failure = why;
                    break;
                }
                Err(why) => return Err(why),
            }
        }
    }
    Err(failure)
}
