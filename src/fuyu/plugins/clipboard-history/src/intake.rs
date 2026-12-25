use std::sync::Arc;

use fuyu_plugin::Failure;
use fuyu_plugin::api::Caller;
use fuyu_system_base::blob::{Blob, Id, MAX_READ, Read, Save};
use fuyu_system_data::fs::{At, Fs};
use fuyu_system_input::clipboard::{Change, Clipboard, Content, Data, Kind, Read as Reread};
use sha2::{Digest, Sha256};

use crate::book::Incoming;
use crate::item::{Image, head};
use crate::rules::Rules;

pub const IMAGE_FOLDER: &str = "images";
pub const MAX_IMAGE_BYTES: u64 = 10 * 1024 * 1024;
const SCREENSHOTS: &str = "@fuyu/screenshot";

pub fn hex(digest: Sha256) -> String {
    digest.finalize().iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn text_hash(text: &str) -> String {
    let mut digest = Sha256::new();
    digest.update(b"text:");
    digest.update(text.as_bytes());
    hex(digest)
}

pub fn files_hash(paths: &[String]) -> String {
    let mut digest = Sha256::new();
    digest.update(b"files:");
    digest.update(paths.join("\n").as_bytes());
    hex(digest)
}

fn utf8_head(mut bytes: Vec<u8>) -> String {
    if let Err(broken) = std::str::from_utf8(&bytes) {
        bytes.truncate(broken.valid_up_to());
    }
    String::from_utf8(bytes).unwrap_or_default()
}

async fn size(blob: &dyn Blob, id: u64) -> Result<u64, Failure> {
    blob.size(Caller::default(), Id { id }).await
}

async fn chunks(blob: &dyn Blob, id: u64, mut each: impl FnMut(&[u8])) -> Result<u64, Failure> {
    let total = size(blob, id).await?;
    let mut offset = 0;
    while offset < total {
        let request = Read { id, offset, length: Some(MAX_READ) };
        let bytes = blob.read(Caller::default(), request).await?.0;
        if bytes.is_empty() {
            break;
        }
        offset += bytes.len() as u64;
        each(&bytes);
    }
    Ok(offset)
}

struct Text {
    hash: String,
    kept: String,
    bytes: u64,
}

async fn text(data: &Data, limit: usize, blob: &dyn Blob) -> Result<Option<Text>, Failure> {
    match data {
        Data::Inline(text) => Ok(Some(Text {
            hash: text_hash(text),
            kept: head(text, limit).to_owned(),
            bytes: text.len() as u64,
        })),
        Data::Blob(id) => {
            let mut digest = Sha256::new();
            digest.update(b"text:");
            let mut kept = Vec::new();
            let bytes = chunks(blob, *id, |chunk| {
                digest.update(chunk);
                let room = limit.saturating_sub(kept.len());
                kept.extend_from_slice(&chunk[..chunk.len().min(room)]);
            })
            .await?;
            Ok(Some(Text { hash: hex(digest), kept: utf8_head(kept), bytes }))
        }
        Data::Path(_) => Ok(None),
    }
}

async fn html(data: &Data, limit: usize, blob: &dyn Blob) -> Result<Option<String>, Failure> {
    match data {
        Data::Inline(html) => Ok(Some(html.clone()).filter(|html| html.len() <= limit)),
        Data::Blob(id) if size(blob, *id).await? <= limit as u64 => {
            let mut all = Vec::new();
            chunks(blob, *id, |chunk| all.extend_from_slice(chunk)).await?;
            Ok(String::from_utf8(all).ok())
        }
        Data::Blob(_) | Data::Path(_) => Ok(None),
    }
}

fn png_size(header: &[u8]) -> Option<(u32, u32)> {
    if header.len() < 24 || !header.starts_with(b"\x89PNG\r\n\x1a\n") || &header[12..16] != b"IHDR" {
        return None;
    }
    let number = |at: usize| u32::from_be_bytes([header[at], header[at + 1], header[at + 2], header[at + 3]]);
    Some((number(16), number(20))).filter(|(width, height)| *width > 0 && *height > 0)
}

async fn image(id: u64, blob: &dyn Blob, fs: &dyn Fs) -> Result<Option<Incoming>, Failure> {
    let total = size(blob, id).await?;
    if total > MAX_IMAGE_BYTES {
        return Ok(None);
    }
    let mut digest = Sha256::new();
    let mut header = Vec::new();
    chunks(blob, id, |chunk| {
        digest.update(chunk);
        let room = 24usize.saturating_sub(header.len());
        header.extend_from_slice(&chunk[..chunk.len().min(room)]);
    })
    .await?;
    let Some((width, height)) = png_size(&header) else {
        return Ok(None);
    };
    let hash = hex(digest);
    let path = format!("{IMAGE_FOLDER}/{hash}.png");
    fs.create_dir(Caller::default(), At { path: IMAGE_FOLDER.to_owned() }).await?;
    blob.save(Caller::default(), Save { id, path: path.clone() }).await?;
    let image = Image { width, height, byte_size: total, original_path: path, thumbnail_path: String::new() };
    Ok(Some(Incoming::Image { hash, image }))
}

async fn read(
    content: &Content,
    screenshot: bool,
    rules: &Rules,
    blob: &dyn Blob,
    fs: &dyn Fs,
) -> Result<Option<Incoming>, Failure> {
    let as_picture = screenshot && rules.images && content.files.len() == 1 && content.image.is_some();
    if rules.files && !content.files.is_empty() && !as_picture {
        let paths = content.files.clone();
        return Ok(Some(Incoming::Files { hash: files_hash(&paths), paths }));
    }
    let limit = rules.text_bytes();
    if let Some(data) = &content.text
        && let Some(found) = text(data, limit, blob).await?
        && !found.kept.trim().is_empty()
    {
        let truncated = (found.kept.len() as u64) < found.bytes;
        let kept_html = match &content.html {
            Some(data) if rules.html && !truncated => html(data, rules.html_bytes(), blob).await?,
            _ => None,
        };
        return Ok(Some(Incoming::Text {
            hash: found.hash,
            text: found.kept,
            html: kept_html,
            truncated,
            bytes: found.bytes,
        }));
    }
    match &content.image {
        Some(Data::Blob(id)) if rules.images => image(*id, blob, fs).await,
        _ => Ok(None),
    }
}

pub async fn release(content: &Content, blob: &dyn Blob) {
    for data in [&content.text, &content.html, &content.image].into_iter().flatten() {
        if let Data::Blob(id) = data
            && let Err(failure) = blob.release(Caller::default(), Id { id: *id }).await
        {
            eprintln!("release: {failure}");
        }
    }
}

fn wanted(kind: Kind, rules: &Rules) -> bool {
    match kind {
        Kind::Text => true,
        Kind::Html => rules.html,
        Kind::Image => rules.images,
        Kind::Files => rules.files,
    }
}

fn inline(mut content: Content) -> Content {
    for data in [&mut content.text, &mut content.html, &mut content.image] {
        if matches!(data, Some(Data::Blob(_))) {
            *data = None;
        }
    }
    content
}

pub struct Services {
    pub clipboard: Arc<dyn Clipboard>,
    pub blob: Arc<dyn Blob>,
    pub fs: Arc<dyn Fs>,
}

pub async fn take(change: Change, rules: Rules, services: Services) -> Result<Option<Incoming>, Failure> {
    let Services { clipboard, blob, fs } = services;
    let screenshot = change.written_by.as_deref() == Some(SCREENSHOTS);
    let mut content = change.content;
    let mut lost = None;
    if change.missing.iter().any(|kind| wanted(*kind, &rules)) {
        release(&content, &*blob).await;
        let kinds = change.kinds.into_iter().filter(|kind| wanted(*kind, &rules)).collect();
        let again = Reread { kinds, include_private: false, seq: Some(change.seq) };
        match clipboard.read(Caller::default(), again).await {
            Ok(current) if current.private => {
                release(&current.content, &*blob).await;
                return Ok(None);
            }
            Ok(current) => content = current.content,
            Err(failure) => {
                content = inline(content);
                lost = Some(failure);
            }
        }
    }
    let found = read(&content, screenshot, &rules, &*blob, &*fs).await;
    release(&content, &*blob).await;
    match (found, lost) {
        (Ok(None), Some(failure)) => Err(failure),
        (found, _) => found,
    }
}
