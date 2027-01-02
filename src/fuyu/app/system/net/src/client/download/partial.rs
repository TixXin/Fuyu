use std::{
    fs::{self, File, TryLockError},
    io::{Read, Seek, Write},
    path::{Component, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use app_system_base::{
    Error, Result, files, held,
    path::from_slash,
    place::failed,
    replace::{reach_disk, refuse_link},
};
use fuyu_system_net::net::Download;
use sha2::{Digest, Sha256};

#[derive(Default)]
pub(super) struct Stop(Arc<AtomicBool>);

impl Stop {
    pub(super) fn flag(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.0)
    }
}

impl Drop for Stop {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Release);
    }
}

pub(super) async fn disk<T: Send + 'static>(
    work: impl FnOnce() -> Result<T> + Send + 'static,
) -> Result<T> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|e| Error::failed(e.to_string()))?
}

pub(super) struct Partial {
    destination: PathBuf,
    part: PathBuf,
    file: File,
    hash: Sha256,
    expected: String,
    pub(super) len: u64,
    stopped: Arc<AtomicBool>,
}

impl Partial {
    pub(super) fn open(
        root: PathBuf,
        ask: Download,
        limit: u64,
        stopped: Arc<AtomicBool>,
    ) -> Result<Self> {
        let relative = from_slash(&ask.path);
        if ask.path.is_empty()
            || ask.path.contains('\0')
            || ask.path.ends_with('/')
            || !relative
                .components()
                .all(|part| matches!(part, Component::Normal(_)))
        {
            return Err(Error::invalid("download needs a relative file name"));
        }
        fs::create_dir_all(&root).map_err(|e| failed(&root, &e))?;
        refuse_link(&root.join(&relative))?;
        let destination = files::within(&root, &relative)?;
        let name = destination
            .file_name()
            .ok_or_else(|| Error::invalid("missing file name"))?;
        if name
            .to_string_lossy()
            .to_ascii_lowercase()
            .starts_with(".fuyu-part-")
        {
            return Err(Error::invalid("reserved download name"));
        }
        let mut tag = Sha256::new();
        tag.update(name.as_encoded_bytes());
        tag.update(ask.sha256.to_ascii_lowercase().as_bytes());
        let tag = hex(&tag.finalize());
        let side = relative.with_file_name(format!(".fuyu-part-{tag}"));
        refuse_link(&root.join(&side))?;
        let part = files::within(&root, &side)?;
        let mut options = File::options();
        options.read(true).write(true).create(true).truncate(false);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let file = options.open(&part).map_err(|e| failed(&part, &e))?;
        held::hold(&file).map_err(|e| match e {
            TryLockError::WouldBlock => Error::busy("already downloading to that file"),
            TryLockError::Error(e) => failed(&part, &e),
        })?;
        let mut this = Self {
            destination,
            part,
            file,
            hash: Sha256::new(),
            expected: ask.sha256,
            len: 0,
            stopped,
        };
        let mut chunk = vec![0; 128 * 1024];
        loop {
            this.check()?;
            let n = this
                .file
                .read(&mut chunk)
                .map_err(|e| failed(&this.part, &e))?;
            if n == 0 {
                return Ok(this);
            }
            this.len += n as u64;
            if this.len > limit {
                return this.reset();
            }
            this.hash.update(&chunk[..n]);
        }
    }

    fn check(&self) -> Result<()> {
        if self.stopped.load(Ordering::Acquire) {
            return Err(Error::gone("download cancelled"));
        }
        Ok(())
    }

    pub(super) fn verified(&self) -> bool {
        hex(&self.hash.clone().finalize()).eq_ignore_ascii_case(&self.expected)
    }

    pub(super) fn reset(mut self) -> Result<Self> {
        self.check()?;
        self.file
            .set_len(0)
            .and_then(|()| self.file.rewind())
            .map_err(|e| failed(&self.part, &e))?;
        self.len = 0;
        self.hash = Sha256::new();
        Ok(self)
    }

    pub(super) fn append(mut self, bytes: &[u8]) -> Result<Self> {
        self.check()?;
        self.file
            .write_all(bytes)
            .map_err(|e| failed(&self.part, &e))?;
        self.hash.update(bytes);
        self.len += bytes.len() as u64;
        Ok(self)
    }

    pub(super) fn save(self) -> Result<()> {
        reach_disk(&self.file).map_err(|e| failed(&self.part, &e))?;
        refuse_link(&self.destination)?;
        refuse_link(&self.part)?;
        if self.stopped.swap(true, Ordering::AcqRel) {
            return Err(Error::gone("download cancelled"));
        }
        fs::rename(&self.part, &self.destination).map_err(|e| failed(&self.destination, &e))
    }
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    let mut text = String::with_capacity(2 * bytes.len());
    for byte in bytes {
        let _ = write!(text, "{byte:02x}");
    }
    text
}
