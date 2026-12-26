use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::{Component, PathBuf},
    sync::Arc,
};

use app_system_base::{Error, Result, blob::Blobs, files, path::from_slash};
use base64::{Engine, engine::general_purpose::STANDARD};
use bytes::Bytes;
use futures_util::stream;
use fuyu_system_net::net::{MAX_BODY, Part};
use http_body_util::StreamBody;
use hyper::body::Frame;
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

const BLOCK: usize = 48 * 1024;
const IN_FLIGHT: usize = 8 << 20;

pub trait Sources: Send + Sync {
    fn folder(&self, _owner: &str) -> Result<PathBuf> {
        Err(Error::unsupported("no data folder"))
    }

    fn file(
        &self,
        owner: &str,
        path: &str,
        offset: u64,
        length: Option<u64>,
        limit: u64,
    ) -> Result<Vec<u8>>;
    fn blob(&self, owner: &str, id: u64, limit: u64) -> Result<Vec<u8>>;
    fn open_file(&self, _owner: &str, _path: &str) -> Result<Option<File>> {
        Ok(None)
    }

    fn file_size(&self, owner: &str, path: &str, offset: u64, length: Option<u64>) -> Result<u64> {
        if let Some(file) = self.open_file(owner, path)? {
            let size = file.metadata().map_err(|error| Error::failed(error.to_string()))?.len();
            return Ok(size.saturating_sub(offset).min(length.unwrap_or(u64::MAX)));
        }
        let mut size = 0;
        while size <= MAX_BODY as u64 {
            let left = length.unwrap_or(u64::MAX).saturating_sub(size);
            let wanted = left.min(BLOCK as u64);
            if wanted == 0 {
                break;
            }
            let data = self.file(owner, path, offset.saturating_add(size), Some(wanted), wanted)?;
            size += data.len() as u64;
            if data.len() < wanted as usize {
                break;
            }
        }
        Ok(size)
    }

    fn blob_size(&self, owner: &str, id: u64) -> Result<u64> {
        Ok(self.blob(owner, id, BLOCK as u64)?.len() as u64)
    }

    fn blob_range(&self, owner: &str, id: u64, offset: u64, length: u64) -> Result<Vec<u8>> {
        let data = self.blob(owner, id, BLOCK as u64)?;
        let range = offset as usize..(offset + length) as usize;
        data.get(range).map(<[u8]>::to_vec).ok_or_else(changed)
    }

    fn secret(&self, _owner: &str, _name: &str) -> Result<String> {
        Err(Error::unsupported("no secrets are kept here"))
    }
}

pub type SecretSource = Arc<dyn Fn(&str, &str) -> Result<String> + Send + Sync>;

pub struct Kept {
    pub files: DataFolder,
    pub blobs: Option<Blobs>,
    pub secrets: Option<SecretSource>,
}

impl Sources for Kept {
    fn folder(&self, owner: &str) -> Result<PathBuf> {
        self.files.folder(owner)
    }

    fn file(
        &self,
        owner: &str,
        path: &str,
        offset: u64,
        length: Option<u64>,
        limit: u64,
    ) -> Result<Vec<u8>> {
        self.files.file(owner, path, offset, length, limit)
    }

    fn blob(&self, owner: &str, id: u64, limit: u64) -> Result<Vec<u8>> {
        match &self.blobs {
            Some(blobs) => blobs.copy(owner, id, limit),
            None => self.files.blob(owner, id, limit),
        }
    }

    fn open_file(&self, owner: &str, path: &str) -> Result<Option<File>> {
        self.files.open_file(owner, path)
    }

    fn blob_size(&self, owner: &str, id: u64) -> Result<u64> {
        match &self.blobs {
            Some(blobs) => blobs.size(owner, id),
            None => self.files.blob_size(owner, id),
        }
    }

    fn blob_range(&self, owner: &str, id: u64, offset: u64, length: u64) -> Result<Vec<u8>> {
        match &self.blobs {
            Some(blobs) => blobs.read(owner, id, offset, Some(length)),
            None => self.files.blob_range(owner, id, offset, length),
        }
    }

    fn secret(&self, owner: &str, name: &str) -> Result<String> {
        match &self.secrets {
            Some(secrets) => secrets(owner, name),
            None => Err(Error::unsupported("no secrets are kept here")),
        }
    }
}

pub type DataDir = Arc<dyn Fn(&str) -> PathBuf + Send + Sync>;

pub struct DataFolder(pub DataDir);

impl DataFolder {
    fn open(&self, owner: &str, path: &str) -> Result<File> {
        let relative = from_slash(path);
        if path.is_empty()
            || !relative
                .components()
                .all(|part| matches!(part, Component::Normal(_)))
        {
            return Err(Error::invalid(
                "a request body may only read the plugin's own data folder",
            ));
        }
        let root = self.folder(owner)?;
        if !root.is_dir() {
            return Err(Error::not_found(format!("{path} does not exist")));
        }
        let full = files::within(&root, &relative)?;
        let failed = |error: std::io::Error| match error.kind() {
            std::io::ErrorKind::NotFound => Error::not_found(format!("{path} does not exist")),
            _ => Error::failed(format!("{path}: {error}")),
        };
        File::open(full).map_err(failed)
    }
}

impl Sources for DataFolder {
    fn folder(&self, owner: &str) -> Result<PathBuf> {
        Ok((self.0)(owner))
    }

    fn file(
        &self,
        owner: &str,
        path: &str,
        offset: u64,
        length: Option<u64>,
        limit: u64,
    ) -> Result<Vec<u8>> {
        let mut file = self.open(owner, path)?;
        let failed = |error: std::io::Error| Error::failed(format!("{path}: {error}"));
        file.seek(SeekFrom::Start(offset)).map_err(failed)?;
        let wanted = length.unwrap_or(u64::MAX);
        let mut data = Vec::with_capacity(wanted.min(limit).min(BLOCK as u64) as usize);
        file.take(wanted.min(limit.saturating_add(1)))
            .read_to_end(&mut data)
            .map_err(failed)?;
        Ok(data)
    }

    fn open_file(&self, owner: &str, path: &str) -> Result<Option<File>> {
        self.open(owner, path).map(Some)
    }

    fn blob(&self, _owner: &str, id: u64, _limit: u64) -> Result<Vec<u8>> {
        Err(Error::not_found(format!("there is no data number {id}")))
    }
}

fn changed() -> Error {
    Error::failed("the request body changed while sending")
}

fn too_large() -> Error {
    Error::invalid("the request body is too large")
}

pub(crate) struct Budget {
    text: Arc<Semaphore>,
    blocks: Arc<Semaphore>,
}

impl Default for Budget {
    fn default() -> Self {
        Self {
            text: Arc::new(Semaphore::new(MAX_BODY)),
            blocks: Arc::new(Semaphore::new(IN_FLIGHT)),
        }
    }
}

impl Budget {
    pub fn reserve(&self, parts: &[Part]) -> Result<OwnedSemaphorePermit> {
        let mut size = 0usize;
        for part in parts {
            if let Part::Text { text } = part {
                size = size.saturating_add(text.len());
            }
        }
        if size > MAX_BODY {
            return Err(too_large());
        }
        self.text.clone().try_acquire_many_owned(size as u32)
            .map_err(|_| Error::busy("too much request text in flight"))
    }

    pub fn plan(
        &self,
        owner: String,
        parts: Vec<Part>,
        sources: Arc<dyn Sources>,
        text: OwnedSemaphorePermit,
    ) -> Result<Option<Arc<Upload>>> {
        let mut total = 0usize;
        let mut pieces = Vec::new();
        for part in parts {
            let (size, encoded) = match &part {
                Part::Text { text } => (text.len() as u64, false),
                Part::File { path, offset, length, base64 } => {
                    (sources.file_size(&owner, path, *offset, *length)?, *base64)
                }
                Part::Blob { id, base64 } => (sources.blob_size(&owner, *id)?, *base64),
            };
            if size > (MAX_BODY - total) as u64 {
                return Err(too_large());
            }
            let size = size as usize;
            total += if encoded { size.div_ceil(3) * 4 } else { size };
            if total > MAX_BODY {
                return Err(too_large());
            }
            if size != 0 {
                pieces.push(Piece { part, size, encoded });
            }
        }
        Ok((total != 0).then(|| Arc::new(Upload {
            owner,
            sources,
            pieces,
            total,
            blocks: Arc::clone(&self.blocks),
            _text: text,
        })))
    }
}

struct Piece {
    part: Part,
    size: usize,
    encoded: bool,
}

pub(crate) struct Upload {
    owner: String,
    sources: Arc<dyn Sources>,
    pieces: Vec<Piece>,
    pub total: usize,
    blocks: Arc<Semaphore>,
    _text: OwnedSemaphorePermit,
}

struct Block {
    bytes: Vec<u8>,
    _permit: OwnedSemaphorePermit,
}

impl AsRef<[u8]> for Block {
    fn as_ref(&self) -> &[u8] {
        &self.bytes
    }
}

impl Upload {
    pub fn body(self: &Arc<Self>) -> reqwest::Body {
        let start = (self.clone(), 0usize, 0usize, None);
        let frames = stream::try_unfold(start, |(upload, index, at, file)| async move {
            let Some(piece) = upload.pieces.get(index) else {
                return Ok::<_, Error>(None);
            };
            let length = BLOCK.min(piece.size - at);
            let charge = length + if piece.encoded { length.div_ceil(3) * 4 } else { 0 };
            let permit = upload.blocks.clone().acquire_many_owned(charge.max(1024) as u32)
                .await.map_err(|_| Error::gone("upload ended"))?;
            let next = if at + length == piece.size { (index + 1, 0) } else { (index, at + length) };
            let (bytes, file) = match &piece.part {
                Part::Text { text } => {
                    let bytes = text.as_bytes()[at..at + length].to_vec();
                    (Bytes::from_owner(Block { bytes, _permit: permit }), None)
                }
                _ => {
                    let source = Arc::clone(&upload);
                    tokio::task::spawn_blocking(move || source.block(index, at, length, permit, file))
                        .await.map_err(|error| Error::failed(error.to_string()))??
                }
            };
            let file = if next.0 == index { file } else { None };
            Ok(Some((Frame::data(bytes), (upload, next.0, next.1, file))))
        });
        reqwest::Body::wrap(StreamBody::new(frames))
    }

    fn block(
        &self,
        index: usize,
        at: usize,
        length: usize,
        permit: OwnedSemaphorePermit,
        mut file: Option<File>,
    ) -> Result<(Bytes, Option<File>)> {
        let piece = &self.pieces[index];
        let length = length as u64;
        let data = match &piece.part {
            Part::File { path, offset, .. } => {
                if at == 0 {
                    file = self.sources.open_file(&self.owner, path)?;
                }
                let start = offset.checked_add(at as u64).ok_or_else(changed)?;
                if let Some(input) = file.as_mut() {
                    if at == 0 {
                        input.seek(SeekFrom::Start(start)).map_err(|error| Error::failed(error.to_string()))?;
                    }
                    let mut data = vec![0; length as usize];
                    input.read_exact(&mut data).map_err(|_| changed())?;
                    data
                } else {
                    self.sources.file(&self.owner, path, start, Some(length), length)?
                }
            }
            Part::Blob { id, .. } => self.sources.blob_range(&self.owner, *id, at as u64, length)?,
            Part::Text { .. } => return Err(changed()),
        };
        if data.len() as u64 != length {
            return Err(changed());
        }
        let bytes = if piece.encoded { STANDARD.encode(&data).into_bytes() } else { data };
        Ok((Bytes::from_owner(Block { bytes, _permit: permit }), file))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use http_body_util::BodyExt;
    use super::*;

    #[derive(Default)]
    struct Counting(AtomicUsize);

    impl Sources for Counting {
        fn file(&self, _: &str, _: &str, _: u64, _: Option<u64>, _: u64) -> Result<Vec<u8>> {
            panic!("no file")
        }

        fn blob(&self, _: &str, _: u64, _: u64) -> Result<Vec<u8>> {
            panic!("a whole blob was requested")
        }

        fn blob_size(&self, _: &str, id: u64) -> Result<u64> {
            Ok(id)
        }

        fn blob_range(&self, _: &str, _: u64, at: u64, length: u64) -> Result<Vec<u8>> {
            assert!(length <= BLOCK as u64);
            self.0.fetch_add(1, Ordering::SeqCst);
            Ok((at..at + length).map(|i| i as u8).collect())
        }
    }

    #[tokio::test]
    async fn file_offsets_and_base64_padding_survive_a_block_boundary_and_replay() {
        use app_system_base::test_dir::TestDir;
        let dir = TestDir::new("net-file-blocks");
        let bytes: Vec<u8> = (0..BLOCK * 2).map(|i| i as u8).collect();
        std::fs::write(dir.join("large"), &bytes).unwrap();
        let root = dir.path().to_owned();
        let source = Arc::new(DataFolder(Arc::new(move |_| root.clone())));
        let parts = vec![
            Part::Text { text: "[".into() },
            Part::File {
                path: "large".into(),
                offset: 7,
                length: Some(BLOCK as u64 + 2),
                base64: true,
            },
            Part::Text { text: "]".into() },
        ];
        let budget = Budget::default();
        let text = budget.reserve(&parts).unwrap();
        let upload = budget.plan("a".into(), parts, source, text).unwrap().unwrap();
        let expected = format!("[{}]", STANDARD.encode(&bytes[7..BLOCK + 9]));
        for _ in 0..2 {
            let sent = upload.body().collect().await.unwrap().to_bytes();
            assert_eq!(sent.as_ref(), expected.as_bytes());
        }
        drop(upload);
        assert_eq!(budget.text.available_permits(), MAX_BODY);
    }

    #[tokio::test]
    async fn a_slow_upload_reads_only_the_next_block_and_pays_until_it_is_dropped() {
        let source = Arc::new(Counting::default());
        let budget = Budget::default();
        let plan = |size| {
            let parts = vec![Part::Blob { id: size, base64: true }];
            let text = budget.reserve(&parts).unwrap();
            budget.plan("a".into(), parts, source.clone(), text)
        };
        assert!(plan(MAX_BODY as u64).is_err());
        let size = BLOCK * 2 + 1;
        let upload = plan(size as u64).unwrap().unwrap();
        let mut body = upload.body();
        assert_eq!(source.0.load(Ordering::SeqCst), 0);
        let first = body.frame().await.unwrap().unwrap().into_data().unwrap();
        assert_eq!(source.0.load(Ordering::SeqCst), 1);
        assert!(budget.blocks.available_permits() < IN_FLIGHT);
        drop(body);
        drop(first);
        assert_eq!(budget.blocks.available_permits(), IN_FLIGHT);
        let all = upload.body().collect().await.unwrap().to_bytes();
        let expected = STANDARD.encode((0..size).map(|i| i as u8).collect::<Vec<_>>());
        assert_eq!(all.as_ref(), expected.as_bytes());
        assert_eq!(upload.total, expected.len());
    }
}
