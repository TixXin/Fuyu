use std::{
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

use app_system_base::replace::{reach_disk, retrying};
use serde::{Serialize, de::DeserializeOwned};
use sha2::{Digest, Sha256};

const PIECE: usize = 256 << 10;

pub struct Seen {
    pub size: u64,
    pub sum: String,
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn sum_of(bytes: &[u8]) -> String {
    hex(Sha256::digest(bytes).as_slice())
}

fn pour(from: &mut File, mut into: Option<&mut File>) -> io::Result<Seen> {
    let (mut sum, mut size) = (Sha256::new(), 0);
    let mut piece = vec![0; PIECE];
    loop {
        let read = match from.read(&mut piece) {
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            read => read?,
        };
        if read == 0 {
            let sum = hex(sum.finalize().as_slice());
            return Ok(Seen { size, sum });
        }
        sum.update(&piece[..read]);
        size += read as u64;
        if let Some(into) = &mut into {
            into.write_all(&piece[..read])?;
        }
    }
}

pub fn look(path: &Path) -> io::Result<Seen> {
    pour(&mut retrying(|| File::open(path))?, None)
}

pub fn copy(from: &Path, to: &Path) -> io::Result<Seen> {
    copy_into(from, || create(to))
}

pub fn copy_into(from: &Path, open: impl FnOnce() -> io::Result<File>) -> io::Result<Seen> {
    let mut source = retrying(|| File::open(from))?;
    let mut target = open()?;
    let seen = pour(&mut source, Some(&mut target))?;
    reach_disk(&target)?;
    Ok(seen)
}

fn create(path: &Path) -> io::Result<File> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path)
}

pub fn folder(path: &Path) -> io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(path)
}

pub fn settle(folder: &Path) -> io::Result<()> {
    #[cfg(unix)]
    reach_disk(&File::open(folder)?)?;
    #[cfg(not(unix))]
    let _ = folder;
    Ok(())
}

pub fn rename(from: &Path, to: &Path) -> io::Result<()> {
    retrying(|| fs::rename(from, to))?;
    to.parent().map_or(Ok(()), settle)
}

pub fn is_there(path: &Path) -> io::Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

pub fn write<T: Serialize>(path: &Path, value: &T) -> io::Result<()> {
    let bytes = serde_json::to_vec_pretty(value)?;
    let mut fresh = path.as_os_str().to_owned();
    fresh.push(".tmp");
    let fresh = PathBuf::from(fresh);
    remove(&fresh)?;
    let mut file = create(&fresh)?;
    file.write_all(&bytes)?;
    reach_disk(&file)?;
    drop(file);
    rename(&fresh, path)
}

pub fn read<T: DeserializeOwned>(path: &Path) -> io::Result<Option<T>> {
    match retrying(|| fs::read(path)) {
        Ok(bytes) => Ok(Some(serde_json::from_slice(&bytes)?)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

pub fn remove(path: &Path) -> io::Result<()> {
    match retrying(|| fs::remove_file(path)) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

pub fn remove_folder(path: &Path) -> io::Result<()> {
    match retrying(|| fs::remove_dir_all(path)) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}
