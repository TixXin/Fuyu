use std::sync::Arc;

use fuyu_plugin::api::Caller;
use fuyu_plugin::{Failure, collect};
use fuyu_system_base::timer::{TURN_BYTES, Wait};
use fuyu_system_base::{Bytes, Content, blob};
use fuyu_system_data::fs::{Put, Read, Remove};
use fuyu_system_input::clipboard::{Content as ClipContent, Write};
use fuyu_system_machine::secrets::{Get, List, Remove as SecretRemove, Set};
use fuyu_system_net::net::{Chunk, MAX_BODY, Part, Receive, Request};
use sha2::{Digest, Sha256};

use crate::model::{
    ACCESS_KEY_ID, ErrorInfo, FailureReason, HostConfig, SECRET_ACCESS_KEY, SavedKeys, clean_key,
    clip_text, key_id_valid, missing_of, object_key, object_target, public_url, test_key,
};
use crate::s3::{SignInput, SigningKeys, error_code_of, hex_lower, random_hex6, sha256_hex, sign_request};
use crate::services::{Blob, Clipboard, Fs, Island, Net, Secrets, Timer};

pub const TIMEOUT_MS: u32 = 45_000;
pub const HASH_CHUNK: u64 = 256 * 1024;
pub const MAX_UPLOAD_BYTES: u64 = MAX_BODY as u64;
const MAX_ERROR_BODY: usize = 64 * 1024;
const TEST_FILE: &str = "test.png";
const TEMP_UPLOAD_FILE: &str = "upload-tmp.png";

pub const TEST_PNG: [u8; 70] = [
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4,
    0x89, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78, 0xDA, 0x63, 0x64, 0x60, 0xF8, 0x5F,
    0x0F, 0x00, 0x02, 0x87, 0x01, 0x80, 0xEB, 0x47, 0xBA, 0x92, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45,
    0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
];

const AUTH_CODES: &[&str] = &[
    "AccessDenied",
    "InvalidAccessKeyId",
    "SignatureDoesNotMatch",
    "AuthorizationHeaderMalformed",
    "InvalidToken",
    "ExpiredToken",
];

pub struct Services {
    pub net: Arc<dyn Net>,
    pub secrets: Arc<dyn Secrets>,
    pub fs: Arc<dyn Fs>,
    pub blobs: Arc<dyn Blob>,
    pub clipboard: Arc<dyn Clipboard>,
    pub timer: Arc<dyn Timer>,
    pub island: Arc<dyn Island>,
}

pub enum UploadSource {
    TestPng,
    File(String),
    Blob(u64),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UploadOutcome {
    pub url: String,
    pub copied: bool,
    pub at_ms: u64,
    pub test: bool,
    pub keys: SavedKeys,
}

struct Pacer {
    timer: Arc<dyn Timer>,
    spent: usize,
}

impl Pacer {
    fn new(timer: Arc<dyn Timer>) -> Self {
        Self { timer, spent: 0 }
    }

    async fn spend(&mut self, bytes: usize) {
        self.spent += bytes;
        if self.spent >= TURN_BYTES {
            self.spent = 0;
            let _ = self.timer.wait(Caller::default(), Wait { millis: 0 }).await;
        }
    }
}

enum Cleanup {
    None,
    Blob(u64),
    TempFile(&'static str),
}

struct Prepared {
    part: Part,
    payload_hash: String,
    cleanup: Cleanup,
}

pub async fn load_keys(secrets: &dyn Secrets) -> Result<SavedKeys, ErrorInfo> {
    let names = secrets
        .list(Caller::default(), List::default())
        .await
        .map_err(|_| ErrorInfo::simple(FailureReason::Secrets))?
        .names;
    Ok(SavedKeys {
        access_key_id: names.iter().any(|name| name == ACCESS_KEY_ID),
        secret_access_key: names.iter().any(|name| name == SECRET_ACCESS_KEY),
    })
}

pub async fn save_key(secrets: &dyn Secrets, name: &str, value: &str) -> Result<SavedKeys, ErrorInfo> {
    let cleaned = clean_key(value);
    if !cleaned.is_empty() {
        secrets
            .set(Caller::default(), Set { name: name.to_owned(), value: cleaned })
            .await
            .map_err(|_| ErrorInfo::simple(FailureReason::Secrets))?;
    }
    load_keys(secrets).await
}

pub async fn clear_keys(secrets: &dyn Secrets) -> Result<SavedKeys, ErrorInfo> {
    for name in [ACCESS_KEY_ID, SECRET_ACCESS_KEY] {
        secrets
            .remove(Caller::default(), SecretRemove { name: name.to_owned() })
            .await
            .map_err(|_| ErrorInfo::simple(FailureReason::Secrets))?;
    }
    load_keys(secrets).await
}

async fn read_signing_keys(secrets: &dyn Secrets) -> Result<SigningKeys, ErrorInfo> {
    let id = read_one_secret(secrets, ACCESS_KEY_ID).await?;
    let secret = read_one_secret(secrets, SECRET_ACCESS_KEY).await?;
    let (Some(id), Some(secret)) = (id, secret) else {
        return Err(ErrorInfo::simple(FailureReason::Setup));
    };
    let access_key_id = clean_key(&id);
    let secret_access_key = clean_key(&secret);
    if access_key_id.is_empty() || secret_access_key.is_empty() {
        return Err(ErrorInfo::simple(FailureReason::Setup));
    }
    if !key_id_valid(&access_key_id) {
        return Err(ErrorInfo::simple(FailureReason::Auth));
    }
    Ok(SigningKeys { access_key_id, secret_access_key })
}

async fn read_one_secret(secrets: &dyn Secrets, name: &str) -> Result<Option<String>, ErrorInfo> {
    let request = Get { name: name.to_owned(), plugin: None };
    match secrets.get(Caller::default(), request).await {
        Ok(secret) => Ok(Some(secret.value)),
        Err(failure) if failure.is(Failure::NOT_FOUND) => Ok(None),
        Err(_) => Err(ErrorInfo::simple(FailureReason::Secrets)),
    }
}

async fn hash_blob(blobs: &dyn Blob, timer: Arc<dyn Timer>, id: u64) -> Result<String, ErrorInfo> {
    let size = blobs
        .size(Caller::default(), blob::Id { id })
        .await
        .map_err(|_| ErrorInfo::simple(FailureReason::File))?;
    if size > MAX_UPLOAD_BYTES {
        return Err(ErrorInfo::simple(FailureReason::TooLarge));
    }
    let mut hasher = Sha256::new();
    let mut pacer = Pacer::new(timer);
    let mut offset = 0u64;
    while offset < size {
        let length = (size - offset).min(HASH_CHUNK);
        let read = blob::Read { id, offset, length: Some(length) };
        let chunk = blobs
            .read(Caller::default(), read)
            .await
            .map_err(|_| ErrorInfo::simple(FailureReason::File))?;
        if chunk.0.is_empty() {
            break;
        }
        hasher.update(&chunk.0);
        offset += chunk.0.len() as u64;
        pacer.spend(chunk.0.len()).await;
    }
    Ok(hex_lower(&hasher.finalize()))
}

async fn prepare_test_png(fs: &dyn Fs) -> Result<Prepared, ErrorInfo> {
    let put = Put { path: TEST_FILE.to_owned(), content: Content::Bytes(Bytes(TEST_PNG.to_vec())) };
    fs.write(Caller::default(), put)
        .await
        .map_err(|_| ErrorInfo::simple(FailureReason::File))?;
    Ok(Prepared {
        part: Part::File { path: TEST_FILE.to_owned(), offset: 0, length: None, base64: false },
        payload_hash: sha256_hex(&TEST_PNG),
        cleanup: Cleanup::None,
    })
}

async fn prepare_file(fs: &dyn Fs, blobs: &dyn Blob, timer: Arc<dyn Timer>, path: &str) -> Result<Prepared, ErrorInfo> {
    let blob_read = Read { path: path.to_owned(), offset: 0, length: None, blob: true };
    match fs.read(Caller::default(), blob_read).await {
        Ok(contents) => match contents.content {
            Content::Blob(id) => {
                if contents.size > MAX_UPLOAD_BYTES {
                    let _ = blobs.release(Caller::default(), blob::Id { id }).await;
                    return Err(ErrorInfo::simple(FailureReason::TooLarge));
                }
                match hash_blob(blobs, timer, id).await {
                    Ok(payload_hash) => Ok(Prepared {
                        part: Part::Blob { id, base64: false },
                        payload_hash,
                        cleanup: Cleanup::Blob(id),
                    }),
                    Err(error) => {
                        let _ = blobs.release(Caller::default(), blob::Id { id }).await;
                        Err(error)
                    }
                }
            }
            _ => Err(ErrorInfo::simple(FailureReason::File)),
        },
        Err(failure) if failure.is(Failure::UNSUPPORTED) => prepare_file_chunked(fs, timer, path).await,
        Err(_) => Err(ErrorInfo::simple(FailureReason::File)),
    }
}

async fn prepare_file_chunked(fs: &dyn Fs, timer: Arc<dyn Timer>, path: &str) -> Result<Prepared, ErrorInfo> {
    let mut hasher = Sha256::new();
    let mut pacer = Pacer::new(timer);
    let mut offset = 0u64;
    let mut total: Option<u64> = None;
    let mut created = false;
    loop {
        let req = Read { path: path.to_owned(), offset, length: Some(HASH_CHUNK), blob: false };
        let contents = match fs.read(Caller::default(), req).await {
            Ok(contents) => contents,
            Err(_) => {
                if created {
                    remove_temp(fs, TEMP_UPLOAD_FILE).await;
                }
                return Err(ErrorInfo::simple(FailureReason::File));
            }
        };
        let size = *total.get_or_insert(contents.size);
        if size > MAX_UPLOAD_BYTES {
            if created {
                remove_temp(fs, TEMP_UPLOAD_FILE).await;
            }
            return Err(ErrorInfo::simple(FailureReason::TooLarge));
        }
        let bytes = match contents.content {
            Content::Bytes(bytes) => bytes.0,
            Content::Text(text) => text.into_bytes(),
            Content::Blob(_) => {
                if created {
                    remove_temp(fs, TEMP_UPLOAD_FILE).await;
                }
                return Err(ErrorInfo::simple(FailureReason::File));
            }
        };
        if !created {
            let put = Put { path: TEMP_UPLOAD_FILE.to_owned(), content: Content::Bytes(Bytes(bytes.clone())) };
            if fs.write(Caller::default(), put).await.is_err() {
                return Err(ErrorInfo::simple(FailureReason::File));
            }
            created = true;
        } else if !bytes.is_empty() {
            let put = Put { path: TEMP_UPLOAD_FILE.to_owned(), content: Content::Bytes(Bytes(bytes.clone())) };
            if fs.append(Caller::default(), put).await.is_err() {
                remove_temp(fs, TEMP_UPLOAD_FILE).await;
                return Err(ErrorInfo::simple(FailureReason::File));
            }
        }
        let len = bytes.len();
        hasher.update(&bytes);
        offset += len as u64;
        if len > 0 {
            pacer.spend(len).await;
        }
        if offset >= size || len == 0 {
            break;
        }
    }
    Ok(Prepared {
        part: Part::File { path: TEMP_UPLOAD_FILE.to_owned(), offset: 0, length: None, base64: false },
        payload_hash: hex_lower(&hasher.finalize()),
        cleanup: Cleanup::TempFile(TEMP_UPLOAD_FILE),
    })
}

async fn remove_temp(fs: &dyn Fs, path: &str) {
    let remove = Remove { path: path.to_owned(), recursive: false, permanent: true };
    let _ = fs.remove(Caller::default(), remove).await;
}

async fn finish_cleanup(fs: &dyn Fs, blobs: &dyn Blob, cleanup: Cleanup) {
    match cleanup {
        Cleanup::None => {}
        Cleanup::Blob(id) => {
            let _ = blobs.release(Caller::default(), blob::Id { id }).await;
        }
        Cleanup::TempFile(path) => remove_temp(fs, path).await,
    }
}

pub fn classify_net_failure(failure: &Failure) -> ErrorInfo {
    if failure.is(Failure::TIMEOUT) {
        ErrorInfo::simple(FailureReason::Timeout)
    } else if failure.is("undeclared-network") || failure.is("blocked") {
        ErrorInfo::simple(FailureReason::Blocked)
    } else {
        ErrorInfo::simple(FailureReason::Network)
    }
}

pub fn classify_http_error(status: u16, body: &str) -> ErrorInfo {
    let code = error_code_of(body);
    if code.as_deref() == Some("RequestTimeTooSkewed") {
        return ErrorInfo::http(FailureReason::Clock, status, code);
    }
    if status == 401 || status == 403 || code.as_deref().is_some_and(|c| AUTH_CODES.contains(&c)) {
        return ErrorInfo::http(FailureReason::Auth, status, code);
    }
    if status == 404 || code.as_deref() == Some("NoSuchBucket") {
        return ErrorInfo::http(FailureReason::Bucket, status, code);
    }
    ErrorInfo::http(FailureReason::Server, status, code)
}

pub async fn run_upload(
    services: Services,
    config: HostConfig,
    source: UploadSource,
    now_ms: u64,
    local_ms: u64,
    copy_to_clipboard: bool,
    open_settings_if_missing: bool,
) -> Result<UploadOutcome, ErrorInfo> {
    let keys = load_keys(&*services.secrets).await?;
    if !missing_of(&config, keys).is_empty() {
        if open_settings_if_missing {
            let _ = services
                .island
                .settings(Caller::default(), fuyu_contracts_island::Settings { plugin: String::new() })
                .await;
        }
        return Err(ErrorInfo::simple(FailureReason::Setup));
    }

    let test = matches!(source, UploadSource::TestPng);
    let key = if test {
        test_key(&config.prefix)
    } else {
        object_key(&config.prefix, local_ms, &random_hex6(now_ms ^ local_ms))
    };

    let target = object_target(&config, &key).ok_or_else(|| ErrorInfo::simple(FailureReason::Setup))?;
    let signing = read_signing_keys(&*services.secrets).await?;

    let prepared = match source {
        UploadSource::TestPng => prepare_test_png(&*services.fs).await?,
        UploadSource::File(path) => prepare_file(&*services.fs, &*services.blobs, services.timer.clone(), &path).await?,
        UploadSource::Blob(id) => {
            let payload_hash = hash_blob(&*services.blobs, services.timer.clone(), id).await?;
            Prepared {
                part: Part::Blob { id, base64: false },
                payload_hash,
                cleanup: Cleanup::None,
            }
        }
    };

    let region = if config.region.is_empty() { "auto" } else { config.region.as_str() };
    let signed = sign_request(&SignInput {
        method: "PUT",
        host: &target.host,
        path: &target.path,
        query: &[],
        headers: vec![("content-type".to_owned(), "image/png".to_owned())],
        payload_hash: &prepared.payload_hash,
        keys: &signing,
        region,
        now_ms,
        service: "s3",
    });

    let request = Request {
        method: "PUT".to_owned(),
        url: target.url,
        headers: signed.into_iter().collect(),
        body: vec![prepared.part],
        receive: Receive::Text,
        total_timeout_ms: TIMEOUT_MS,
        ..Request::default()
    };

    let (out, heard) = collect::<Chunk>();
    let response = services.net.request(Caller::default(), request, out).await;
    finish_cleanup(&*services.fs, &*services.blobs, prepared.cleanup).await;

    if let Err(failure) = response {
        return Err(classify_net_failure(&failure));
    }

    let chunks = heard.take().map_err(|failure| classify_net_failure(&failure))?;
    let mut status = 0u16;
    let mut body = String::new();
    for chunk in chunks {
        match chunk {
            Chunk::Head { status: code, .. } => status = code,
            Chunk::Text { text } if body.len() < MAX_ERROR_BODY => {
                let left = MAX_ERROR_BODY - body.len();
                let take: String = text.chars().take(left).collect();
                body.push_str(&take);
            }
            _ => {}
        }
    }

    if !(200..=299).contains(&status) {
        return Err(classify_http_error(status, &body));
    }

    let url = public_url(&config, &key).ok_or_else(|| ErrorInfo::simple(FailureReason::Setup))?;
    let copied = if copy_to_clipboard {
        let write = Write { content: ClipContent::text(clip_text(config.copy_as, &url)), unrecorded: false };
        services.clipboard.write(Caller::default(), write).await.is_ok()
    } else {
        false
    };

    Ok(UploadOutcome { url, copied, at_ms: now_ms, test, keys })
}
