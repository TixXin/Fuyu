use std::{
    fs::{self, File},
    io::{BufWriter, Read, Write},
    path::{Path, PathBuf},
    str::FromStr,
    sync::{Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use base64::Engine;
use minisign_verify::{PublicKey, Signature};
use reqwest::header::{HeaderMap, HeaderName, HeaderValue, ACCEPT};
use semver::Version;
use sha2::{Digest, Sha256};

use crate::system::download_mirrors::{after_skipping, claim_body, send_from, Failure, FailureKind, Lane, CONNECT_TIMEOUT, READ_TIMEOUT};

const WRITE_BUFFER_BYTES: usize = 64 * 1024;
const PART_PREFIX: &str = "pkg-";
const PART_SUFFIX: &str = ".part";
const USER_AGENT: &str = "fuyu-updater/2";
pub const MAX_PACKAGE_BYTES: u64 = 300 * 1024 * 1024;

#[derive(Debug, PartialEq, Eq)]
pub struct StagedPackage {
    path: PathBuf,
    size: u64,
    sha256: [u8; 32],
}

impl StagedPackage {
    pub fn new(path: PathBuf, size: u64, sha256: [u8; 32]) -> Self {
        Self { path, size, sha256 }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn size(&self) -> u64 {
        self.size
    }

    pub fn sha256(&self) -> &[u8; 32] {
        &self.sha256
    }

    pub fn read_verified(&self) -> Result<Vec<u8>, String> {
        let bytes = fs::read(&self.path)
            .map_err(|error| format!("Could not read the staged update package: {error}"))?;
        if bytes.len() as u64 != self.size {
            return Err("The staged update package size changed before installation.".to_string());
        }
        let digest: [u8; 32] = Sha256::digest(&bytes).into();
        if digest != self.sha256 {
            return Err("The staged update package checksum did not match.".to_string());
        }
        Ok(bytes)
    }
}

impl Drop for StagedPackage {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

struct TempFileGuard {
    path: Option<PathBuf>,
}

impl TempFileGuard {
    fn new(path: PathBuf) -> Self {
        Self { path: Some(path) }
    }

    fn commit(mut self, size: u64, sha256: [u8; 32]) -> Result<StagedPackage, StageError> {
        let path = self
            .path
            .take()
            .ok_or_else(|| StageError::Io("Missing staged package path.".to_string()))?;
        Ok(StagedPackage::new(path, size, sha256))
    }
}

impl Drop for TempFileGuard {
    fn drop(&mut self) {
        if let Some(path) = self.path.take() {
            let _ = fs::remove_file(path);
        }
    }
}

#[derive(Default)]
pub struct KeptPart(Mutex<Option<TempFileGuard>>);

impl KeptPart {
    fn guard(&self) -> MutexGuard<'_, Option<TempFileGuard>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn path(&self) -> Option<PathBuf> {
        self.guard().as_ref().and_then(|guard| guard.path.clone())
    }

    fn len(&self) -> u64 {
        self.path().and_then(|path| fs::metadata(path).ok()).map_or(0, |found| found.len())
    }

    fn clear(&self) {
        self.guard().take();
    }

    fn open(&self, staged_dir: &Path, version: &str) -> Result<(PathBuf, File), StageError> {
        if let Some(path) = self.path() {
            let file = fs::OpenOptions::new()
                .append(true)
                .open(&path)
                .map_err(|error| StageError::Io(format!("Could not open staged update file: {error}")))?;
            return Ok((path, file));
        }
        let (path, file) = create_staged_file(staged_dir, version)?;
        *self.guard() = Some(TempFileGuard::new(path.clone()));
        Ok((path, file))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerificationMode {
    Streaming,
    Legacy,
}

#[derive(Debug)]
pub struct StagedDownload {
    pub package: StagedPackage,
    pub verification: VerificationMode,
}

#[derive(Debug)]
pub enum StageError {
    Reqwest(reqwest::Error),
    Status(String),
    Signature(String),
    TooLarge(u64),
    Io(String),
    Config(String),
    Stale,
}

impl StageError {
    pub fn to_failure(&self) -> Failure {
        match self {
            Self::Reqwest(error) => Failure::from_reqwest(error),
            Self::Status(message) => Failure::new(FailureKind::Status, message.clone()),
            Self::Signature(message) => Failure::new(FailureKind::Invalid, message.clone()),
            Self::TooLarge(_) | Self::Stale => Failure::new(FailureKind::Invalid, self.to_string()),
            Self::Io(message) => Failure::new(FailureKind::Storage, message.clone()),
            Self::Config(message) => Failure::new(FailureKind::Unreachable, message.clone()),
        }
    }
}

impl std::fmt::Display for StageError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Reqwest(error) => write!(f, "{error}"),
            Self::TooLarge(limit) => write!(f, "The update package is larger than the {limit}-byte limit."),
            Self::Stale => f.write_str("The part kept from another source does not fit this package."),
            Self::Status(message) | Self::Signature(message) | Self::Io(message) | Self::Config(message) => {
                f.write_str(message)
            }
        }
    }
}

pub struct DownloadRequest<'a> {
    pub url: &'a str,
    pub signature: &'a str,
    pub pubkey: &'a str,
    pub announced_version: &'a str,
    pub require_signed_version: bool,
    pub max_bytes: u64,
    pub headers: &'a [(String, String)],
    pub timeout: Option<Duration>,
    pub proxy: Option<&'a str>,
    pub no_proxy: bool,
    pub dangerous_accept_invalid_certs: bool,
    pub dangerous_accept_invalid_hostnames: bool,
    pub staged_dir: &'a Path,
}

pub fn cleanup_staged_dir(dir: &Path) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if !file_type.is_file() {
            continue;
        }
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        if name.starts_with(PART_PREFIX) && name.ends_with(PART_SUFFIX) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

fn decode_base64_utf8(encoded: &str) -> Result<String, StageError> {
    let decoded = base64::engine::general_purpose::STANDARD
        .decode(encoded)
        .map_err(|error| StageError::Signature(error.to_string()))?;
    String::from_utf8(decoded).map_err(|error| StageError::Signature(error.to_string()))
}

fn signed_version(trusted_comment: &str) -> Option<&str> {
    trusted_comment
        .split('\t')
        .find_map(|field| field.strip_prefix("version:"))
}

fn verify_signed_version(
    trusted_comment: &str,
    announced_version: &str,
    require_signed_version: bool,
) -> Result<(), StageError> {
    let Some(signed) = signed_version(trusted_comment) else {
        return if require_signed_version {
            Err(StageError::Signature("Update signature does not contain a signed version.".to_string()))
        } else {
            Ok(())
        };
    };
    let matches = match (
        Version::from_str(signed.trim_start_matches('v')),
        Version::from_str(announced_version.trim_start_matches('v')),
    ) {
        (Ok(signed), Ok(announced)) => signed == announced,
        _ => signed == announced_version,
    };
    if matches {
        Ok(())
    } else {
        Err(StageError::Signature(format!(
            "Update signature version {signed} does not match announced version {announced_version}."
        )))
    }
}

fn sanitize_version(version: &str) -> String {
    let cleaned: String = version
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | '_'))
        .take(48)
        .collect();
    if cleaned.is_empty() {
        "update".to_string()
    } else {
        cleaned
    }
}

fn random_hex() -> Result<String, StageError> {
    let mut bytes = [0u8; 12];
    getrandom::fill(&mut bytes).map_err(|error| StageError::Io(error.to_string()))?;
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{byte:02x}");
    }
    Ok(out)
}

fn create_staged_file(staged_dir: &Path, version: &str) -> Result<(PathBuf, File), StageError> {
    fs::create_dir_all(staged_dir)
        .map_err(|error| StageError::Io(format!("Could not create staged update directory: {error}")))?;
    let safe_version = sanitize_version(version);
    for _ in 0..8 {
        let token = random_hex()?;
        let path = staged_dir.join(format!("{PART_PREFIX}{safe_version}-{token}{PART_SUFFIX}"));
        match fs::OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => return Ok((path, file)),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => {
                return Err(StageError::Io(format!("Could not create staged update file: {error}")));
            }
        }
    }
    Err(StageError::Io("Could not allocate a unique staged update file name.".to_string()))
}

fn build_headers(extra: &[(String, String)]) -> Result<HeaderMap, StageError> {
    let mut headers = HeaderMap::new();
    for (name, value) in extra {
        let name = HeaderName::from_bytes(name.as_bytes())
            .map_err(|error| StageError::Config(error.to_string()))?;
        let value = HeaderValue::from_str(value)
            .map_err(|error| StageError::Config(error.to_string()))?;
        headers.insert(name, value);
    }
    if !headers.contains_key(ACCEPT) {
        headers.insert(ACCEPT, HeaderValue::from_static("application/octet-stream"));
    }
    Ok(headers)
}

fn build_client(request: &DownloadRequest<'_>) -> Result<reqwest::Client, StageError> {
    if rustls::crypto::CryptoProvider::get_default().is_none() {
        let _ = rustls::crypto::ring::default_provider().install_default();
    }
    let mut builder = reqwest::ClientBuilder::new()
        .user_agent(USER_AGENT)
        .connect_timeout(CONNECT_TIMEOUT)
        .read_timeout(READ_TIMEOUT);
    if request.dangerous_accept_invalid_certs {
        builder = builder.danger_accept_invalid_certs(true);
    }
    if request.dangerous_accept_invalid_hostnames {
        builder = builder.danger_accept_invalid_hostnames(true);
    }
    if let Some(timeout) = request.timeout {
        builder = builder.timeout(timeout);
    }
    if request.no_proxy {
        builder = builder.no_proxy();
    } else if let Some(proxy) = request.proxy {
        let parsed = reqwest::Proxy::all(proxy)
            .map_err(|error| StageError::Config(error.without_url().to_string()))?;
        builder = builder.proxy(parsed);
    }
    builder.build().map_err(|error| StageError::Config(error.to_string()))
}

pub async fn download_to_disk<C, D>(
    request: DownloadRequest<'_>,
    lane: &Lane,
    kept: &KeptPart,
    mut on_chunk: C,
    on_finish: D,
) -> Result<StagedDownload, StageError>
where
    C: FnMut(usize, Option<u64>),
    D: FnOnce(),
{
    let pubkey_text = decode_base64_utf8(request.pubkey)?;
    let public_key = PublicKey::decode(&pubkey_text)
        .map_err(|error| StageError::Signature(error.to_string()))?;
    let sig_text = decode_base64_utf8(request.signature)?;
    let signature = Signature::decode(&sig_text)
        .map_err(|error| StageError::Signature(error.to_string()))?;

    let mut stream_verifier = match public_key.verify_stream(&signature) {
        Ok(verifier) => Some(verifier),
        Err(minisign_verify::Error::UnsupportedLegacyMode) => None,
        Err(error) => return Err(StageError::Signature(error.to_string())),
    };
    verify_signed_version(
        signature.trusted_comment(),
        request.announced_version,
        request.require_signed_version,
    )?;

    let headers = build_headers(request.headers)?;
    let client = build_client(&request)?;
    let mut have = kept.len();
    let (mut response, start) = send_from(client.get(request.url).headers(headers), have)
        .await
        .map_err(StageError::Reqwest)?;
    lane.moved();

    if !response.status().is_success() {
        return Err(StageError::Status(format!(
            "Download request failed with status: {}",
            response.status()
        )));
    }

    let content_length = response
        .headers()
        .get(reqwest::header::CONTENT_LENGTH)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse::<u64>().ok())
        .map(|length| length.saturating_add(start));
    if content_length.is_some_and(|length| length > request.max_bytes) {
        return Err(StageError::TooLarge(request.max_bytes));
    }

    let head = claim_body(&mut response, lane).await.map_err(StageError::Reqwest)?;
    if head.whole && start == 0 {
        public_key
            .verify(&head.chunks.concat(), &signature, true)
            .map_err(|error| StageError::Signature(error.to_string()))?;
        lane.claim().await;
        have = 0;
    } else if head.whole {
        lane.claim().await;
    }
    if have == 0 {
        kept.clear();
    }
    let (path, file) = kept.open(request.staged_dir, request.announced_version)?;
    let mut writer = BufWriter::with_capacity(WRITE_BUFFER_BYTES, file);
    let mut sha256 = Sha256::new();
    let mut total_written: u64 = have;
    let mut skip = have - start;
    if have > 0 {
        let unreadable = |error| StageError::Io(format!("Could not read the kept update file: {error}"));
        let mut earlier = File::open(&path).map_err(unreadable)?;
        let mut buffer = vec![0; WRITE_BUFFER_BYTES];
        loop {
            let read = earlier.read(&mut buffer).map_err(unreadable)?;
            if read == 0 {
                break;
            }
            if let Some(verifier) = stream_verifier.as_mut() {
                verifier.update(&buffer[..read]);
            }
            sha256.update(&buffer[..read]);
        }
        on_chunk(usize::try_from(have).unwrap_or(usize::MAX), content_length);
    }

    let mut keep = |chunk: &[u8]| -> Result<(), StageError> {
        let chunk = after_skipping(&mut skip, chunk);
        if chunk.is_empty() {
            return Ok(());
        }
        if total_written.saturating_add(chunk.len() as u64) > request.max_bytes {
            kept.clear();
            return Err(StageError::TooLarge(request.max_bytes));
        }
        writer
            .write_all(chunk)
            .map_err(|error| StageError::Io(format!("Could not write staged update chunk: {error}")))?;
        if let Some(verifier) = stream_verifier.as_mut() {
            verifier.update(chunk);
        }
        sha256.update(chunk);
        total_written = total_written.saturating_add(chunk.len() as u64);
        on_chunk(chunk.len(), content_length);
        Ok(())
    };
    for chunk in &head.chunks {
        keep(chunk)?;
    }
    while let Some(chunk) = response.chunk().await.map_err(StageError::Reqwest)? {
        lane.received(chunk.len());
        keep(&chunk)?;
    }
    writer
        .flush()
        .map_err(|error| StageError::Io(format!("Could not flush staged update file: {error}")))?;
    drop(writer);
    on_finish();

    let refused = |error: minisign_verify::Error| {
        kept.clear();
        if have > 0 {
            StageError::Stale
        } else {
            StageError::Signature(error.to_string())
        }
    };
    let verification = if let Some(mut verifier) = stream_verifier {
        verifier.finalize().map_err(refused)?;
        VerificationMode::Streaming
    } else {
        let legacy_bytes = fs::read(&path)
            .map_err(|error| StageError::Io(format!("Could not read staged update for verification: {error}")))?;
        public_key
            .verify(&legacy_bytes, &signature, true)
            .map_err(refused)?;
        VerificationMode::Legacy
    };

    let digest: [u8; 32] = sha256.finalize().into();
    let guard = kept.guard().take().ok_or_else(|| StageError::Io("Missing staged package path.".to_string()))?;
    let package = guard.commit(total_written, digest)?;
    Ok(StagedDownload { package, verification })
}

#[cfg(test)]
#[path = "staged_tests.rs"]
mod tests;
