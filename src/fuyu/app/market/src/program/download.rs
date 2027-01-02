use std::{
    fs::File,
    io::{self, Read, Seek, SeekFrom, Write},
    net::{IpAddr, Ipv4Addr, Ipv6Addr},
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

const MAX_REDIRECTS: usize = 10;

fn is_plain_url(url: &str) -> bool {
    !url.is_empty() && url.bytes().all(|byte| byte.is_ascii_graphic() && !b"\"\\<>^`{|}".contains(&byte))
}

fn is_local_host(host: &str) -> bool {
    let host = host.strip_prefix('[').and_then(|rest| rest.strip_suffix(']')).unwrap_or(host);
    let host = host.trim_end_matches('.');
    if host.eq_ignore_ascii_case("localhost") || host.to_ascii_lowercase().ends_with(".localhost") {
        return true;
    }
    let Ok(address) = host.parse::<IpAddr>() else {
        return false;
    };
    let address = address.to_canonical();
    let link_local = match address {
        IpAddr::V4(v4) => v4.is_link_local(),
        IpAddr::V6(v6) => v6.is_unicast_link_local(),
    };
    address.is_loopback() || address.is_unspecified() || link_local
}

fn is_nonstandard_ipv4(host: &str) -> bool {
    let host = host.trim_end_matches('.');
    let Some(last) = host.rsplit('.').next().filter(|part| !part.is_empty()) else {
        return false;
    };
    let numeric_tail = last.bytes().all(|b| b.is_ascii_digit())
        || last
            .strip_prefix("0x")
            .or_else(|| last.strip_prefix("0X"))
            .is_some_and(|hex| !hex.is_empty() && hex.bytes().all(|b| b.is_ascii_hexdigit()));
    numeric_tail && host.parse::<Ipv4Addr>().is_err()
}

fn host_of(url: &str) -> Option<&str> {
    let (_, rest) = url.split_once("://")?;
    let authority = rest.split(['/', '?', '#']).next()?;
    if authority.is_empty() || authority.contains('@') {
        return None;
    }
    if let Some(after_open) = authority.strip_prefix('[') {
        let (inside, tail) = after_open.split_once(']')?;
        if inside.parse::<Ipv6Addr>().is_err()
            || (!tail.is_empty() && tail.strip_prefix(':').and_then(|port| port.parse::<u16>().ok()).is_none())
        {
            return None;
        }
        return Some(&authority[..inside.len() + 2]);
    }
    let (host, port) = match authority.split_once(':') {
        Some((host, port)) => (host, Some(port)),
        None => (authority, None),
    };
    if host.is_empty()
        || host.contains(['[', ']'])
        || is_nonstandard_ipv4(host)
        || port.is_some_and(|port| port.parse::<u16>().is_err())
    {
        return None;
    }
    Some(host)
}

fn normalize_path(path: &str) -> String {
    let trailing = path.ends_with('/') || path.ends_with("/.") || path.ends_with("/..");
    let mut parts = Vec::new();
    for segment in path.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            part => parts.push(part),
        }
    }
    let mut out = format!("/{}", parts.join("/"));
    if trailing && !out.ends_with('/') {
        out.push('/');
    }
    out
}

pub(super) fn redirect_target(from: &str, location: &str) -> Option<String> {
    let location = location.trim();
    if !is_plain_url(location) {
        return None;
    }
    let (from_scheme, rest) = from.split_once("://")?;
    let scheme = from_scheme.to_ascii_lowercase();
    let (authority, path_and_query) = match rest.find(['/', '?', '#']) {
        Some(index) => (&rest[..index], &rest[index..]),
        None => (rest, "/"),
    };
    let path = path_and_query.split(['?', '#']).next().unwrap_or("/");
    let head = location.split(['/', '?', '#']).next().unwrap_or("");
    let resolved = if head.ends_with(':') && location[head.len()..].starts_with("//") {
        let loc_scheme = head.trim_end_matches(':').to_ascii_lowercase();
        format!("{loc_scheme}://{}", &location[head.len() + 2..])
    } else if location.starts_with("//") {
        format!("{scheme}:{location}")
    } else if location.starts_with('/') {
        format!("{scheme}://{authority}{location}")
    } else if location.starts_with('?') {
        format!("{scheme}://{authority}{path}{location}")
    } else if head.contains(':') {
        return None;
    } else {
        let dir = path.rsplit_once('/').map_or("", |(prefix, _)| prefix);
        let (rel_path, suffix) = match location.find(['?', '#']) {
            Some(index) => (&location[..index], &location[index..]),
            None => (location, ""),
        };
        let joined = normalize_path(&format!("{dir}/{rel_path}"));
        format!("{scheme}://{authority}{joined}{suffix}")
    };
    let resolved = resolved.split('#').next().unwrap_or(&resolved);
    if !is_plain_url(resolved) || !resolved.starts_with("https://") {
        return None;
    }
    let target_host = host_of(resolved)?;
    if is_local_host(target_host) && !host_of(from).is_some_and(is_local_host) {
        return None;
    }
    Some(resolved.to_owned())
}

struct Transfer {
    file: File,
    have: u64,
    all: u64,
    report: Reporter,
    source: String,
    current: String,
    redirects: bool,
    redirect: Option<String>,
    failed: Option<Failure>,
}

impl Transfer {
    fn tell(&self) {
        self.report.tell(Phase::Download(self.source.clone()), self.have);
    }

    fn head(&mut self, status: u16, headers: &[(String, String)]) -> Result<(), Failure> {
        if self.redirects && matches!(status, 301 | 302 | 303 | 307 | 308) {
            let location = headers
                .iter()
                .find(|(key, _)| key.eq_ignore_ascii_case("location"))
                .map(|(_, value)| value.as_str());
            if let Some(next) = location.and_then(|value| redirect_target(&self.current, value)) {
                self.redirect = Some(next);
            }
            return Err(Failure::Status(status));
        }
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

fn request(net: &Net, mut url: String, mut transfer: Transfer) -> Result<(), Failure> {
    for hop in 0..=MAX_REDIRECTS {
        transfer.report.interested()?;
        let mut headers = vec![("Accept-Encoding".to_owned(), "identity".to_owned())];
        if transfer.have > 0 {
            headers.push(("Range".into(), format!("bytes={}-", transfer.have)));
        }
        let request = Request::new(url.clone())
            .with_headers(headers)
            .with_receive(Receive::Base64)
            .with_no_redirect(true)
            .with_connect_timeout_ms(10_000)
            .with_idle_timeout_ms(20_000)
            .with_total_timeout_ms(1_200_000);
        transfer.tell();
        transfer.current = url;
        transfer.redirect = None;
        transfer.failed = None;
        let done = transfer.report.done.clone();
        let slot = Arc::new(Mutex::new(Some(transfer)));
        let sink = Arc::clone(&slot);
        let send = move |chunk| {
            let mut guard = sink.lock().unwrap_or_else(PoisonError::into_inner);
            let transfer = guard.as_mut().ok_or_else(|| Error::gone("the download was cancelled"))?;
            transfer.take(chunk).map_err(|why| {
                if transfer.redirect.is_none() {
                    transfer.failed = Some(why);
                }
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
        transfer = slot.lock().unwrap_or_else(PoisonError::into_inner).take().ok_or(Failure::Cancelled)?;
        if matches!(result, Err(Failure::Cancelled)) {
            return Err(Failure::Cancelled);
        }
        if let Some(next) = transfer.redirect.take() {
            if hop == MAX_REDIRECTS {
                return Err(Failure::Network("the server redirected too many times".into()));
            }
            url = next;
            continue;
        }
        return transfer.failed.map_or(result, Err);
    }
    Err(Failure::Network("the server redirected too many times".into()))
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
                file, have, all, report: report.clone(), source: source.clone(),
                current: String::new(), redirects: package.kind.redirects, redirect: None, failed: None,
            };
            match request(net, url.clone(), transfer).and_then(|()| verify(package, part, report)) {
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
