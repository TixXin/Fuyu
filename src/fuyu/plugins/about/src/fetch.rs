use std::sync::Arc;

use base64::{Engine, engine::general_purpose::STANDARD};
use fuyu_plugin::api::Caller;
use fuyu_plugin::{Failure, collect};
use fuyu_system_base::{Bytes, Content, blob};
use fuyu_system_data::fs::{At, Put, Read, Remove};
use fuyu_system_image::{Source as ImageSource, image::{Format, Output, Run}};
use fuyu_system_input::clipboard::{Content as ClipContent, Data, Write};
use fuyu_system_legacy::Wanted;
use fuyu_system_net::net::{Chunk, Receive, Request};
use serde_json::Value;

use crate::community::{
    COMMUNITY_COPY_KEY, COMMUNITY_SOURCES, COMMUNITY_SWITCH_MS, COMMUNITY_TIMEOUT_MS,
    CommunityGroup, CommunitySource, ImageKind, LegacyCommunityCopy, MAX_COMMUNITY_JSON_BYTES,
    MAX_QR_IMAGE_BYTES, community_url, detect_image_format, parse_community_list,
    parse_legacy_copy, qr_rel_path,
};
use crate::contributors::{
    ContributorsDataset, MAX_EXTERNAL_DATASET_BYTES, normalize_contributors_dataset,
};
use crate::services::{Blob, Clipboard, Fs, Image, Legacy, Net};

const READ_CHUNK: u64 = 512 * 1024;
const QR_DIR: &str = "qr";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageError {
    Failed,
    TooLarge,
}

#[derive(Debug)]
pub struct FetchedList {
    pub source: CommunitySource,
    pub groups: Vec<CommunityGroup>,
}

#[derive(Debug)]
pub enum ExternalDataset {
    Missing,
    TooLarge,
    Loaded(Box<ContributorsDataset>),
}

fn build_request(source: CommunitySource, file: &str, receive: Receive, timeout_ms: u32) -> Request {
    let mut headers = vec![("Cache-Control".to_owned(), "no-cache".to_owned())];
    if source == CommunitySource::Api {
        headers.push(("Accept".to_owned(), "application/vnd.github.raw+json".to_owned()));
    }
    Request {
        url: community_url(source, file),
        headers,
        receive,
        connect_timeout_ms: timeout_ms,
        idle_timeout_ms: timeout_ms,
        total_timeout_ms: timeout_ms,
        ..Request::default()
    }
}

async fn request_text(net: &dyn Net, source: CommunitySource, file: &str, timeout_ms: u32) -> Option<String> {
    let request = build_request(source, file, Receive::Text, timeout_ms);
    let (out, heard) = collect::<Chunk>();
    net.request(Caller::default(), request, out).await.ok()?;
    let chunks = heard.take().ok()?;
    let mut body = String::new();
    let mut ok_status = false;
    for chunk in chunks {
        match chunk {
            Chunk::Head { status, .. } => {
                if status / 100 != 2 {
                    return None;
                }
                ok_status = true;
            }
            Chunk::Text { text } => {
                if body.len().saturating_add(text.len()) > MAX_COMMUNITY_JSON_BYTES {
                    return None;
                }
                body.push_str(&text);
            }
            _ => {}
        }
    }
    ok_status.then_some(body)
}

async fn request_image_bytes(
    net: &dyn Net,
    source: CommunitySource,
    file: &str,
    timeout_ms: u32,
) -> Result<(ImageKind, Vec<u8>), ImageError> {
    let request = build_request(source, file, Receive::Base64, timeout_ms);
    let (out, heard) = collect::<Chunk>();
    if let Err(failure) = net.request(Caller::default(), request, out).await {
        return if failure.code == Failure::TOO_LARGE {
            Err(ImageError::TooLarge)
        } else {
            Err(ImageError::Failed)
        };
    }
    let chunks = heard.take().map_err(|_| ImageError::Failed)?;
    let mut bytes = Vec::new();
    let mut ok_status = false;
    for chunk in chunks {
        match chunk {
            Chunk::Head { status, .. } => {
                if status / 100 != 2 {
                    return Err(ImageError::Failed);
                }
                ok_status = true;
            }
            Chunk::Bytes { data } => {
                let decoded = STANDARD.decode(data.as_bytes()).map_err(|_| ImageError::Failed)?;
                if bytes.len().saturating_add(decoded.len()) > MAX_QR_IMAGE_BYTES {
                    return Err(ImageError::TooLarge);
                }
                bytes.extend_from_slice(&decoded);
            }
            Chunk::Text { text } => {
                if bytes.len().saturating_add(text.len()) > MAX_QR_IMAGE_BYTES {
                    return Err(ImageError::TooLarge);
                }
                bytes.extend_from_slice(text.as_bytes());
            }
            _ => {}
        }
    }
    if !ok_status {
        return Err(ImageError::Failed);
    }
    let kind = detect_image_format(&bytes).ok_or(ImageError::Failed)?;
    Ok((kind, bytes))
}

pub async fn fetch_community_list(net: Arc<dyn Net>) -> Option<FetchedList> {
    for source in COMMUNITY_SOURCES {
        let timeout_ms = if source == CommunitySource::Site {
            COMMUNITY_TIMEOUT_MS
        } else {
            COMMUNITY_SWITCH_MS
        };
        let Some(text) = request_text(&*net, source, "community.json", timeout_ms).await else {
            continue;
        };
        let Ok(raw) = serde_json::from_str::<Value>(&text) else {
            continue;
        };
        if let Some(groups) = parse_community_list(&raw) {
            return Some(FetchedList { source, groups });
        }
    }
    None
}

pub async fn fetch_qr_image(
    net: Arc<dyn Net>,
    fs: Arc<dyn Fs>,
    file: String,
    source: CommunitySource,
) -> Result<ImageKind, ImageError> {
    let first = request_image_bytes(&*net, source, &file, COMMUNITY_TIMEOUT_MS).await;
    let (kind, bytes) = match first {
        Ok(found) => found,
        Err(ImageError::TooLarge) => return Err(ImageError::TooLarge),
        Err(ImageError::Failed) if source == CommunitySource::Raw => {
            request_image_bytes(&*net, CommunitySource::Api, &file, COMMUNITY_TIMEOUT_MS).await?
        }
        Err(err) => return Err(err),
    };
    let _ = fs.create_dir(Caller::default(), At { path: QR_DIR.to_owned() }).await;
    fs.write(
        Caller::default(),
        Put { path: qr_rel_path(&file), content: Content::Bytes(Bytes(bytes)) },
    )
    .await
    .map_err(|_| ImageError::Failed)?;
    Ok(kind)
}

pub async fn remove_stale_qr_files(fs: Arc<dyn Fs>, files: Vec<String>) -> Result<(), Failure> {
    for file in files {
        let _ = fs
            .remove(
                Caller::default(),
                Remove { path: qr_rel_path(&file), recursive: false, permanent: true },
            )
            .await;
    }
    Ok(())
}

pub async fn read_file_bounded(fs: &dyn Fs, path: &str, max_bytes: usize) -> Result<Option<Vec<u8>>, ImageError> {
    let mut offset = 0u64;
    let mut out = Vec::new();
    loop {
        let request = Read {
            path: path.to_owned(),
            offset,
            length: Some(READ_CHUNK),
            blob: false,
        };
        let contents = match fs.read(Caller::default(), request).await {
            Ok(contents) => contents,
            Err(failure) if failure.code == Failure::NOT_FOUND => return Ok(None),
            Err(failure) if failure.code == Failure::TOO_LARGE => return Err(ImageError::TooLarge),
            Err(_) => return Err(ImageError::Failed),
        };
        if contents.size as usize > max_bytes {
            return Err(ImageError::TooLarge);
        }
        let chunk = match contents.content {
            Content::Bytes(bytes) => bytes.0,
            Content::Text(text) => text.into_bytes(),
            Content::Blob(_) => return Err(ImageError::Failed),
        };
        if chunk.is_empty() {
            break;
        }
        if out.len().saturating_add(chunk.len()) > max_bytes {
            return Err(ImageError::TooLarge);
        }
        offset += chunk.len() as u64;
        out.extend_from_slice(&chunk);
        if offset >= contents.size {
            break;
        }
    }
    Ok(Some(out))
}

pub async fn copy_qr_image(
    fs: Arc<dyn Fs>,
    image: Arc<dyn Image>,
    blob_svc: Arc<dyn Blob>,
    clipboard: Arc<dyn Clipboard>,
    file: String,
    kind: ImageKind,
    data_dir: String,
) -> Result<(), Failure> {
    let rel = qr_rel_path(&file);
    if kind == ImageKind::Png {
        let data = if !data_dir.is_empty() {
            Data::Path(format!("{}/{rel}", data_dir.trim_end_matches('/')))
        } else {
            let bytes = read_file_bounded(&*fs, &rel, MAX_QR_IMAGE_BYTES)
                .await
                .map_err(|_| Failure::new("read-failed", "could not read qr image"))?
                .ok_or_else(|| Failure::new(Failure::NOT_FOUND, "qr image not found"))?;
            Data::Inline(STANDARD.encode(&bytes))
        };
        return clipboard
            .write(
                Caller::default(),
                Write {
                    content: ClipContent { image: Some(data), ..ClipContent::default() },
                    unrecorded: false,
                },
            )
            .await;
    }
    let made = image
        .run(
            Caller::default(),
            Run {
                source: ImageSource::Path(rel),
                steps: Vec::new(),
                format: Some(Format::Png),
                quality: None,
                output: Output::Blob,
            },
        )
        .await?;
    let Some(id) = made.blob else {
        return Err(Failure::new("convert-failed", "image service returned no blob"));
    };
    let result = clipboard
        .write(
            Caller::default(),
            Write {
                content: ClipContent { image: Some(Data::Blob(id)), ..ClipContent::default() },
                unrecorded: false,
            },
        )
        .await;
    let _ = blob_svc.release(Caller::default(), blob::Id { id }).await;
    result
}

pub async fn import_legacy_copy(legacy: Arc<dyn Legacy>, fs: Arc<dyn Fs>) -> Result<Option<LegacyCommunityCopy>, Failure> {
    let settings = legacy
        .settings(Caller::default(), Wanted { keys: vec![COMMUNITY_COPY_KEY.to_owned()] })
        .await?;
    let Some(raw) = settings.values.get(COMMUNITY_COPY_KEY) else {
        return Ok(None);
    };
    let Some(copy) = parse_legacy_copy(raw) else {
        return Ok(None);
    };
    if !copy.files.is_empty() {
        let _ = fs.create_dir(Caller::default(), At { path: QR_DIR.to_owned() }).await;
        for (file, bytes) in &copy.files {
            let _ = fs
                .write(
                    Caller::default(),
                    Put { path: qr_rel_path(file), content: Content::Bytes(Bytes(bytes.clone())) },
                )
                .await;
        }
    }
    Ok(Some(copy))
}

pub async fn load_external_dataset(fs: Arc<dyn Fs>) -> ExternalDataset {
    match read_file_bounded(&*fs, "contributors.json", MAX_EXTERNAL_DATASET_BYTES).await {
        Ok(Some(bytes)) => match serde_json::from_slice::<Value>(&bytes) {
            Ok(raw) => ExternalDataset::Loaded(Box::new(normalize_contributors_dataset(&raw))),
            Err(_) => ExternalDataset::Missing,
        },
        Ok(None) | Err(ImageError::Failed) => ExternalDataset::Missing,
        Err(ImageError::TooLarge) => ExternalDataset::TooLarge,
    }
}
