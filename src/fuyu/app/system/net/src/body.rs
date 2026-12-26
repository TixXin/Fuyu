use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::{Component, PathBuf},
    sync::Arc,
};

use app_system_base::{Error, Result, blob::Blobs, files, path::from_slash};
use base64::{Engine, engine::general_purpose::STANDARD};
use fuyu_system_net::net::{MAX_BODY, Part};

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

    fn secret(&self, owner: &str, name: &str) -> Result<String> {
        match &self.secrets {
            Some(secrets) => secrets(owner, name),
            None => Err(Error::unsupported("no secrets are kept here")),
        }
    }
}

pub type DataDir = Arc<dyn Fn(&str) -> PathBuf + Send + Sync>;

pub struct DataFolder(pub DataDir);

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
        let root = (self.0)(owner);
        if !root.is_dir() {
            return Err(Error::not_found(format!("{path} does not exist")));
        }
        let full = files::within(&root, &relative)?;
        let failed = |error: std::io::Error| match error.kind() {
            std::io::ErrorKind::NotFound => Error::not_found(format!("{path} does not exist")),
            _ => Error::failed(format!("{path}: {error}")),
        };
        let mut file = File::open(full).map_err(failed)?;
        file.seek(SeekFrom::Start(offset)).map_err(failed)?;
        let wanted = length.unwrap_or(u64::MAX);
        let mut data = Vec::new();
        file.take(wanted.min(limit.saturating_add(1)))
            .read_to_end(&mut data)
            .map_err(failed)?;
        Ok(data)
    }

    fn blob(&self, _owner: &str, id: u64, _limit: u64) -> Result<Vec<u8>> {
        Err(Error::not_found(format!("there is no data number {id}")))
    }
}

pub fn assemble(owner: &str, parts: &[Part], sources: &dyn Sources) -> Result<Vec<u8>> {
    let mut body = Vec::new();
    for part in parts {
        let left = (MAX_BODY - body.len()) as u64;
        match part {
            Part::Text { text } => body.extend_from_slice(text.as_bytes()),
            Part::File {
                path,
                offset,
                length,
                base64,
            } => {
                append(
                    &mut body,
                    sources.file(owner, path, *offset, *length, left)?,
                    *base64,
                );
            }
            Part::Blob { id, base64 } => {
                append(&mut body, sources.blob(owner, *id, left)?, *base64);
            }
        }
        if body.len() > MAX_BODY {
            return Err(Error::invalid("the request body is too large"));
        }
    }
    Ok(body)
}

fn append(body: &mut Vec<u8>, data: Vec<u8>, base64: bool) {
    if base64 {
        body.extend_from_slice(STANDARD.encode(data).as_bytes());
    } else {
        body.extend(data);
    }
}
