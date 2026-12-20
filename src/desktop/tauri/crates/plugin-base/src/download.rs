use std::{
    fmt, fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::mpsc,
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use sha2::{Digest, Sha256};

use crate::{
    node::NodeVersion,
    unpack::{extract_one, UnpackFailure},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArchiveKind {
    Zip,
    TarXz,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodeArchive {
    pub file: String,
    pub sha256: String,
    pub kind: ArchiveKind,
    pub exe: String,
}

impl NodeArchive {
    pub fn folder(&self) -> &str {
        self.file.trim_end_matches(".zip").trim_end_matches(".tar.xz")
    }
}

#[derive(Debug, Clone)]
pub struct NodeDownload {
    pub version: NodeVersion,
    pub archive: NodeArchive,
    pub sources: Vec<String>,
    pub proxy: Option<String>,
    pub max_bytes: u64,
    pub connect_timeout: Duration,
    pub read_timeout: Duration,
}

impl NodeDownload {
    pub fn url(&self, source: &str) -> String {
        format!("{}/v{}/{}", source.trim_end_matches('/'), self.version, self.archive.file)
    }

    pub fn install_dir(&self, data_dir: &Path) -> PathBuf {
        runtime_dir(data_dir).join(format!("node-v{}", self.version))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Progress<'a> {
    pub url: &'a str,
    pub downloaded: u64,
    pub total: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attempt {
    pub url: String,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DownloadError {
    Unsupported { os: String, arch: String },
    Disk { action: &'static str, path: PathBuf, error: String },
    Sources(Vec<Attempt>),
    Unpack(String),
}

impl fmt::Display for DownloadError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsupported { os, arch } => write!(formatter, "Node has no build for {os} on {arch}"),
            Self::Disk { action, path, error } => write!(formatter, "could not {action} {}: {error}", path.display()),
            Self::Sources(attempts) if attempts.is_empty() => write!(formatter, "no download address to try"),
            Self::Sources(attempts) => {
                let lines: Vec<String> = attempts.iter().map(|attempt| format!("{}: {}", attempt.url, attempt.reason)).collect();
                write!(formatter, "could not download Node: {}", lines.join("; "))
            }
            Self::Unpack(reason) => write!(formatter, "could not unpack Node: {reason}"),
        }
    }
}

impl std::error::Error for DownloadError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailureCause {
    Network,
    Disk,
    Other,
}

impl DownloadError {
    pub fn cause(&self) -> FailureCause {
        match self {
            Self::Sources(_) => FailureCause::Network,
            Self::Disk { .. } => FailureCause::Disk,
            Self::Unsupported { .. } | Self::Unpack(_) => FailureCause::Other,
        }
    }

    pub fn stage(&self) -> &'static str {
        match self {
            Self::Sources(_) => "node-download",
            Self::Unpack(_) => "node-unpack",
            Self::Disk { .. } => "node-disk",
            Self::Unsupported { .. } => "node-unsupported",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImportError {
    WrongVersion { expected: String, found: String },
    WrongPlatform { expected: String, found: String },
    HashMismatch { expected: String, actual: String },
    Broken(String),
    Disk { action: &'static str, path: PathBuf, error: String },
    Unsupported { os: String, arch: String },
}

impl fmt::Display for ImportError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::WrongVersion { expected, found } => write!(formatter, "Node version {found} does not match expected {expected}"),
            Self::WrongPlatform { expected, found } => write!(formatter, "Node build {found} does not match expected {expected}"),
            Self::HashMismatch { expected, actual } => write!(formatter, "SHA-256 is {actual}, expected {expected}"),
            Self::Broken(reason) => write!(formatter, "could not read Node archive: {reason}"),
            Self::Disk { action, path, error } => write!(formatter, "could not {action} {}: {error}", path.display()),
            Self::Unsupported { os, arch } => write!(formatter, "Node has no build for {os} on {arch}"),
        }
    }
}

impl std::error::Error for ImportError {}

const MARKER: &str = ".fuyu-sha256";
const STAGING: &str = ".download-";

pub fn runtime_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("runtime")
}

pub fn installed_node(data_dir: &Path, download: &NodeDownload) -> Option<PathBuf> {
    let dir = download.install_dir(data_dir);
    let exe = dir.join(&download.archive.exe);
    let marker = fs::read_to_string(dir.join(MARKER)).ok()?;
    (marker.trim().eq_ignore_ascii_case(&download.archive.sha256) && exe.is_file()).then_some(exe)
}

pub fn prepare_node(data_dir: &Path, download: &NodeDownload, progress: &mut dyn FnMut(Progress)) -> Result<PathBuf, DownloadError> {
    if let Some(exe) = installed_node(data_dir, download) {
        return Ok(exe);
    }
    let runtime = runtime_dir(data_dir);
    fs::create_dir_all(&runtime).map_err(|error| disk("create", &runtime, error))?;
    remove_stale_staging(&runtime);
    let staging = Staging::new(&runtime)?;
    let archive = staging.path.join("archive");
    let client = client(download)?;
    let mut attempts = Vec::new();
    let mut fetched = false;
    for source in &download.sources {
        let url = download.url(source);
        match fetch(&client, &url, &archive, download, progress) {
            Ok(()) => {
                fetched = true;
                break;
            }
            Err(Fetch::Disk(reason)) => {
                return Err(DownloadError::Disk { action: "write", path: archive.clone(), error: reason });
            }
            Err(Fetch::Source(reason)) => {
                let _ = fs::remove_file(&archive);
                attempts.push(Attempt { url, reason });
            }
        }
    }
    if !fetched {
        return Err(DownloadError::Sources(attempts));
    }
    install_verified_archive(data_dir, &runtime, staging, &archive, download)
}

fn install_verified_archive(data_dir: &Path, runtime: &Path, staging: Staging, archive: &Path, download: &NodeDownload) -> Result<PathBuf, DownloadError> {
    let unpacked = staging.path.join("unpacked");
    fs::create_dir_all(&unpacked).map_err(|error| disk("create", &unpacked, error))?;
    let entry = format!("{}/{}", download.archive.folder(), download.archive.exe);
    let extracted = extract_one(archive, download.archive.kind, &entry, &unpacked).map_err(|failure| match failure {
        UnpackFailure::Missing => DownloadError::Unpack(format!("{} has no {entry}", download.archive.file)),
        UnpackFailure::Disk(error) => disk("unpack into", &unpacked, error),
        UnpackFailure::Broken(reason) => DownloadError::Unpack(reason),
    })?;
    let target = download.install_dir(data_dir);
    let marker = target.join(MARKER);
    patiently(|| remove_if_present(&marker)).map_err(|error| disk("reset", &marker, error))?;
    let exe = target.join(&download.archive.exe);
    let parent = exe.parent().unwrap_or(&target);
    patiently(|| fs::create_dir_all(parent)).map_err(|error| disk("create", parent, error))?;
    patiently(|| fs::rename(&extracted, &exe)).map_err(|error| disk("move into place", &exe, error))?;
    patiently(|| fs::write(&marker, &download.archive.sha256)).map_err(|error| disk("write", &marker, error))?;
    drop(staging);
    remove_other_versions(runtime, &target);
    installed_node(data_dir, download).ok_or_else(|| DownloadError::Unpack(format!("{} is missing after unpacking", exe.display())))
}

pub fn parse_archive_identity(file_name: &str) -> Option<(String, String)> {
    let lower = file_name.trim().to_ascii_lowercase();
    let stem = [".tar.xz", ".tar.gz", ".zip", ".7z", ".msi", ".pkg"]
        .iter()
        .find_map(|suffix| lower.strip_suffix(suffix))
        .unwrap_or(&lower);
    let rest = stem.strip_prefix("node-v")?;
    let (version, platform) = rest.split_once('-')?;
    if version.is_empty() || platform.is_empty() || !version.contains('.') || !version.bytes().all(|byte| byte.is_ascii_digit() || byte == b'.') {
        return None;
    }
    Some((version.to_owned(), platform.to_owned()))
}

fn archive_magic_ok(header: &[u8], kind: ArchiveKind) -> bool {
    match kind {
        ArchiveKind::Zip => header.len() >= 4 && &header[..4] == b"PK\x03\x04",
        ArchiveKind::TarXz => header.len() >= 6 && header[..6] == [0xFD, b'7', b'z', b'X', b'Z', 0x00],
    }
}

fn hash_and_header(source: &Path, max_bytes: u64) -> Result<(String, [u8; 6], usize), ImportError> {
    let metadata = fs::metadata(source).map_err(|error| ImportError::Broken(format!("could not read {}: {error}", source.display())))?;
    if !metadata.is_file() {
        return Err(ImportError::Broken(format!("{} is not a file", source.display())));
    }
    if metadata.len() == 0 {
        return Err(ImportError::Broken("archive file is empty".into()));
    }
    if metadata.len() > max_bytes {
        return Err(ImportError::Broken(format!("archive is larger than {max_bytes} bytes")));
    }
    let mut file = fs::File::open(source).map_err(|error| ImportError::Broken(format!("could not open {}: {error}", source.display())))?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 64 * 1024];
    let mut header = [0u8; 6];
    let mut header_len = 0usize;
    let mut total = 0u64;
    loop {
        let read = file.read(&mut buffer).map_err(|error| ImportError::Broken(format!("could not read {}: {error}", source.display())))?;
        if read == 0 {
            break;
        }
        total += read as u64;
        if total > max_bytes {
            return Err(ImportError::Broken(format!("archive is larger than {max_bytes} bytes")));
        }
        let chunk = &buffer[..read];
        if header_len < header.len() {
            let take = (header.len() - header_len).min(chunk.len());
            header[header_len..header_len + take].copy_from_slice(&chunk[..take]);
            header_len += take;
        }
        hasher.update(chunk);
    }
    let digest: String = hasher.finalize().iter().map(|byte| format!("{byte:02x}")).collect();
    Ok((digest, header, header_len))
}

fn zip_structure_ok(source: &Path) -> bool {
    let Ok(file) = fs::File::open(source) else {
        return false;
    };
    zip::ZipArchive::new(file).is_ok()
}

fn map_download_error(error: DownloadError) -> ImportError {
    match error {
        DownloadError::Disk { action, path, error } => ImportError::Disk { action, path, error },
        DownloadError::Unpack(reason) => ImportError::Broken(reason),
        DownloadError::Unsupported { os, arch } => ImportError::Unsupported { os, arch },
        DownloadError::Sources(attempts) => ImportError::Broken(format!("unexpected download error ({} attempts)", attempts.len())),
    }
}

pub fn import_node_archive(data_dir: &Path, source: &Path, download: &NodeDownload) -> Result<PathBuf, ImportError> {
    if let Some(name) = source.file_name().and_then(|value| value.to_str()) {
        if let Some((found_version, found_platform)) = parse_archive_identity(name) {
            let expected_version = download.version.to_string();
            if found_version != expected_version {
                return Err(ImportError::WrongVersion { expected: expected_version, found: found_version });
            }
            if let Some((_, expected_platform)) = parse_archive_identity(&download.archive.file) {
                if found_platform != expected_platform {
                    return Err(ImportError::WrongPlatform { expected: expected_platform, found: found_platform });
                }
            }
        }
    }
    let (actual, header, header_len) = hash_and_header(source, download.max_bytes)?;
    let expected = download.archive.sha256.to_ascii_lowercase();
    if !actual.eq_ignore_ascii_case(&expected) {
        if !archive_magic_ok(&header[..header_len], download.archive.kind) {
            return Err(ImportError::Broken(format!("{} is not a valid {} archive", source.display(), download.archive.file)));
        }
        if download.archive.kind == ArchiveKind::Zip && !zip_structure_ok(source) {
            return Err(ImportError::Broken(format!("{} is not a readable zip archive", source.display())));
        }
        return Err(ImportError::HashMismatch { expected, actual });
    }
    let runtime = runtime_dir(data_dir);
    fs::create_dir_all(&runtime).map_err(|error| map_download_error(disk("create", &runtime, error)))?;
    remove_stale_staging(&runtime);
    let staging = Staging::new(&runtime).map_err(map_download_error)?;
    install_verified_archive(data_dir, &runtime, staging, source, download).map_err(map_download_error)
}

fn remove_if_present(path: &Path) -> std::io::Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}

fn patiently<T>(mut step: impl FnMut() -> std::io::Result<T>) -> std::io::Result<T> {
    let deadline = Instant::now() + Duration::from_secs(15);
    let mut wait = Duration::from_millis(100);
    loop {
        match step() {
            Err(error) if held_by_another_program(&error) && Instant::now() + wait < deadline => {
                thread::sleep(wait);
                wait = (wait * 2).min(Duration::from_secs(2));
            }
            other => return other,
        }
    }
}

fn held_by_another_program(error: &std::io::Error) -> bool {
    cfg!(windows) && (error.kind() == std::io::ErrorKind::PermissionDenied || matches!(error.raw_os_error(), Some(32 | 33)))
}

enum Fetch {
    Source(String),
    Disk(String),
}

fn total_timeout_for(read_timeout: Duration) -> Duration {
    read_timeout.saturating_mul(15)
}

fn client(download: &NodeDownload) -> Result<reqwest::blocking::Client, DownloadError> {
    let mut builder = reqwest::blocking::Client::builder()
        .connect_timeout(download.connect_timeout)
        .timeout(total_timeout_for(download.read_timeout))
        .user_agent(concat!(env!("CARGO_PKG_NAME"), "/", env!("CARGO_PKG_VERSION")));
    if let Some(proxy) = &download.proxy {
        let usable = reqwest::Proxy::all(proxy).map_err(|error| DownloadError::Sources(vec![Attempt { url: redact_proxy(proxy), reason: scrub(&format!("not a usable proxy: {}", error.without_url()), Some(proxy)) }]))?;
        builder = builder.proxy(usable);
    }
    builder.build().map_err(|error| DownloadError::Sources(vec![Attempt { url: String::new(), reason: scrub(&format!("could not set up HTTP: {error}"), download.proxy.as_deref()) }]))
}

fn userinfo(proxy: &str) -> Option<(usize, usize)> {
    let start = proxy.find("://").map_or(0, |at| at + 3);
    let rest = &proxy[start..];
    let authority = &rest[..rest.find(['/', '?', '#']).unwrap_or(rest.len())];
    authority.rfind('@').map(|at| (start, start + at))
}

fn redact_proxy(proxy: &str) -> String {
    match userinfo(proxy) {
        Some((start, end)) => format!("{}***{}", &proxy[..start], &proxy[end..]),
        None => proxy.to_owned(),
    }
}

fn scrub(text: &str, proxy: Option<&str>) -> String {
    let Some(proxy) = proxy else { return text.to_owned() };
    let Some((start, end)) = userinfo(proxy) else { return text.to_owned() };
    let secret = &proxy[start..end];
    let mut scrubbed = text.replace(proxy, &redact_proxy(proxy));
    if !secret.is_empty() {
        scrubbed = scrubbed.replace(secret, "***");
        if let Some((_, password)) = secret.split_once(':').filter(|(_, password)| !password.is_empty()) {
            scrubbed = scrubbed.replace(password, "***");
        }
    }
    scrubbed
}

pub fn parse_content_range_start(value: &str) -> Option<u64> {
    let rest = value.trim().strip_prefix("bytes ")?;
    let (start, _) = rest.split_once('-')?;
    start.trim().parse::<u64>().ok()
}

pub const MIN_DOWNLOAD_BYTES_PER_SEC: u64 = 16 * 1024;

pub fn should_retry_range(downloaded: u64, total: Option<u64>, retries_used: u8) -> bool {
    downloaded > 0 && retries_used < 1 && total.is_none_or(|expected| downloaded < expected)
}

pub fn is_too_slow(downloaded: u64, elapsed: Duration, min_bytes_per_sec: u64, grace: Duration) -> bool {
    if min_bytes_per_sec == 0 || elapsed < grace {
        return false;
    }
    let elapsed_ms = elapsed.as_millis();
    if elapsed_ms == 0 {
        return false;
    }
    let expected_min = (u128::from(min_bytes_per_sec) * elapsed_ms) / 1000;
    u128::from(downloaded) < expected_min
}

enum StreamEvent {
    Head { status: reqwest::StatusCode, content_length: Option<u64>, content_range: Option<String> },
    Chunk(Vec<u8>),
    End,
    Error(String),
}

fn spawn_fetch_stream(
    client: reqwest::blocking::Client,
    url: String,
    range_start: Option<u64>,
    proxy: Option<String>,
) -> mpsc::Receiver<StreamEvent> {
    let (tx, rx) = mpsc::sync_channel(8);
    let _ = thread::Builder::new().name("node-download-stream".into()).spawn(move || {
        let mut request = client.get(&url);
        if let Some(start) = range_start {
            request = request.header(reqwest::header::RANGE, format!("bytes={start}-"));
        }
        let mut response = match request.send() {
            Ok(res) => res,
            Err(error) => {
                let _ = tx.send(StreamEvent::Error(scrub(&describe_http(&error), proxy.as_deref())));
                return;
            }
        };
        let status = response.status();
        let content_length = response.content_length();
        let content_range = response
            .headers()
            .get(reqwest::header::CONTENT_RANGE)
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned);
        if tx.send(StreamEvent::Head { status, content_length, content_range }).is_err() {
            return;
        }
        if !status.is_success() {
            return;
        }
        let mut buffer = vec![0u8; 64 * 1024];
        loop {
            match response.read(&mut buffer) {
                Ok(0) => {
                    let _ = tx.send(StreamEvent::End);
                    return;
                }
                Ok(read) => {
                    if tx.send(StreamEvent::Chunk(buffer[..read].to_vec())).is_err() {
                        return;
                    }
                }
                Err(error) => {
                    let _ = tx.send(StreamEvent::Error(error.to_string()));
                    return;
                }
            }
        }
    });
    rx
}

fn fetch(client: &reqwest::blocking::Client, url: &str, archive: &Path, download: &NodeDownload, progress: &mut dyn FnMut(Progress)) -> Result<(), Fetch> {
    let mut file = fs::File::create(archive).map_err(|error| Fetch::Disk(error.to_string()))?;
    let mut hasher = Sha256::new();
    let mut downloaded = 0u64;
    let mut expected_total: Option<u64> = None;
    let mut retries_used = 0u8;
    let idle_timeout = download.read_timeout;
    let started_at = Instant::now();

    loop {
        let resuming = downloaded > 0;
        let rx = spawn_fetch_stream(
            client.clone(),
            url.to_owned(),
            resuming.then_some(downloaded),
            download.proxy.clone(),
        );
        let head = rx.recv_timeout(idle_timeout).map_err(|_| Fetch::Source(format!("timed out waiting for response after {}ms", idle_timeout.as_millis())))?;
        match head {
            StreamEvent::Head { status, content_length, content_range } => {
                if resuming {
                    if status != reqwest::StatusCode::PARTIAL_CONTENT {
                        return Err(Fetch::Source(format!("resume answered HTTP {}", status.as_u16())));
                    }
                    let start = content_range.as_deref().and_then(parse_content_range_start);
                    if start != Some(downloaded) {
                        return Err(Fetch::Source(format!("resume Content-Range did not start at {downloaded}")));
                    }
                } else {
                    if !status.is_success() {
                        return Err(Fetch::Source(format!("answered HTTP {}", status.as_u16())));
                    }
                    expected_total = content_length;
                    if expected_total.is_some_and(|total| total > download.max_bytes) {
                        return Err(Fetch::Source(format!("is larger than {} bytes", download.max_bytes)));
                    }
                    progress(Progress { url, downloaded, total: expected_total });
                }
            }
            StreamEvent::Error(reason) => return Err(Fetch::Source(reason)),
            StreamEvent::Chunk(_) | StreamEvent::End => return Err(Fetch::Source("unexpected stream state".into())),
        }

        let mut broke_error: Option<String> = None;
        loop {
            match rx.recv_timeout(idle_timeout) {
                Ok(StreamEvent::Chunk(chunk)) => {
                    downloaded += chunk.len() as u64;
                    if downloaded > download.max_bytes {
                        return Err(Fetch::Source(format!("is larger than {} bytes", download.max_bytes)));
                    }
                    hasher.update(&chunk);
                    file.write_all(&chunk).map_err(|error| Fetch::Disk(error.to_string()))?;
                    progress(Progress { url, downloaded, total: expected_total });
                    if is_too_slow(downloaded, started_at.elapsed(), MIN_DOWNLOAD_BYTES_PER_SEC, idle_timeout) {
                        return Err(Fetch::Source(format!(
                            "download speed fell below {MIN_DOWNLOAD_BYTES_PER_SEC} B/s after {downloaded} bytes"
                        )));
                    }
                }
                Ok(StreamEvent::End) => break,
                Ok(StreamEvent::Error(reason)) => {
                    broke_error = Some(format!("broke off after {downloaded} bytes: {reason}"));
                    break;
                }
                Ok(StreamEvent::Head { .. }) => {
                    broke_error = Some("unexpected duplicate response head".into());
                    break;
                }
                Err(_) => {
                    broke_error = Some(format!("stalled after {downloaded} bytes ({}ms)", idle_timeout.as_millis()));
                    break;
                }
            }
        }

        if let Some(reason) = broke_error {
            if should_retry_range(downloaded, expected_total, retries_used) {
                retries_used += 1;
                continue;
            }
            return Err(Fetch::Source(reason));
        }

        if let Some(total) = expected_total.filter(|total| *total != downloaded) {
            if should_retry_range(downloaded, Some(total), retries_used) {
                retries_used += 1;
                continue;
            }
            return Err(Fetch::Source(format!("ended after {downloaded} of {total} bytes")));
        }

        break;
    }

    file.sync_all().map_err(|error| Fetch::Disk(error.to_string()))?;
    let actual: String = hasher.finalize().iter().map(|byte| format!("{byte:02x}")).collect();
    if !actual.eq_ignore_ascii_case(&download.archive.sha256) {
        return Err(Fetch::Source(format!("SHA-256 is {actual}, expected {}", download.archive.sha256.to_ascii_lowercase())));
    }
    Ok(())
}

fn describe_http(error: &reqwest::Error) -> String {
    let mut text = error.to_string();
    let mut source = std::error::Error::source(error);
    while let Some(inner) = source {
        text.push_str(": ");
        text.push_str(&inner.to_string());
        source = inner.source();
    }
    text
}

struct Staging {
    path: PathBuf,
}

impl Staging {
    fn new(runtime: &Path) -> Result<Self, DownloadError> {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|elapsed| elapsed.as_nanos()).unwrap_or_default();
        let path = runtime.join(format!("{STAGING}{}-{nanos}", std::process::id()));
        fs::create_dir_all(&path).map_err(|error| disk("create", &path, error))?;
        Ok(Self { path })
    }
}

impl Drop for Staging {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn remove_stale_staging(runtime: &Path) {
    let Ok(entries) = fs::read_dir(runtime) else { return };
    for entry in entries.flatten() {
        if entry.file_name().to_string_lossy().starts_with(STAGING) {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

fn remove_other_versions(runtime: &Path, keep: &Path) {
    let Ok(entries) = fs::read_dir(runtime) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path != keep && path.is_dir() && entry.file_name().to_string_lossy().starts_with("node-v") {
            let _ = fs::remove_dir_all(path);
        }
    }
}

fn disk(action: &'static str, path: &Path, error: std::io::Error) -> DownloadError {
    DownloadError::Disk { action, path: path.to_path_buf(), error: error.to_string() }
}

#[cfg(test)]
mod tests {
    use super::{redact_proxy, scrub};

    #[test]
    fn a_proxy_never_shows_its_user_or_password() {
        assert_eq!(redact_proxy("http://alice:s3cret@127.0.0.1:7890"), "http://***@127.0.0.1:7890");
        assert_eq!(redact_proxy("alice:s3cret@proxy.example:8080/path@x"), "***@proxy.example:8080/path@x");
        assert_eq!(redact_proxy("http://127.0.0.1:7890"), "http://127.0.0.1:7890");
        let text = "error sending request: tunnel to http://alice:s3cret@127.0.0.1:7890 failed for alice:s3cret, password s3cret";
        let scrubbed = scrub(text, Some("http://alice:s3cret@127.0.0.1:7890"));
        assert!(!scrubbed.contains("alice") && !scrubbed.contains("s3cret"), "{scrubbed}");
        assert!(scrubbed.contains("127.0.0.1:7890"), "the host stays, it helps to see which proxy failed");
        assert_eq!(scrub("plain", None), "plain");
        assert_eq!(scrub("http://127.0.0.1:7890 refused", Some("http://127.0.0.1:7890")), "http://127.0.0.1:7890 refused");
    }
}

#[cfg(test)]
#[path = "download_tests.rs"]
mod download_tests;
