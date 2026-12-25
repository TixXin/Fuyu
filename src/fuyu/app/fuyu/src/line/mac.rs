use std::{
    fs::{self, Permissions},
    io::{Error, ErrorKind, Result},
    os::{
        fd::AsRawFd,
        unix::{
            ffi::{OsStrExt, OsStringExt},
            fs::{MetadataExt, PermissionsExt},
            net::{UnixListener, UnixStream},
        },
    },
    path::{Path, PathBuf},
};

use crate::places::Places;

const MAX_SOCKET_PATH: usize = 100;

pub struct Door {
    listener: UnixListener,
    path: PathBuf,
    id: Option<(u64, u64)>,
}

fn darwin_temp_dir() -> Option<PathBuf> {
    let needed = unsafe { libc::confstr(libc::_CS_DARWIN_USER_TEMP_DIR, std::ptr::null_mut(), 0) };
    if needed == 0 {
        return None;
    }
    let mut buffer = vec![0u8; needed];
    let written = unsafe {
        libc::confstr(
            libc::_CS_DARWIN_USER_TEMP_DIR,
            buffer.as_mut_ptr().cast::<libc::c_char>(),
            buffer.len(),
        )
    };
    if written == 0 || written > buffer.len() {
        return None;
    }
    let end = buffer.iter().position(|byte| *byte == 0).unwrap_or(buffer.len());
    buffer.truncate(end);
    (!buffer.is_empty()).then(|| PathBuf::from(std::ffi::OsString::from_vec(buffer)))
}

fn short_name(places: &Places) -> String {
    let door = places.door();
    let tag = door.rsplit('.').next().unwrap_or(&door);
    let uid = unsafe { libc::geteuid() };
    format!("fuyu-{uid}-{tag}.sock")
}

fn path_for(places: &Places, fallback_dir: &Path) -> PathBuf {
    let direct = places.data.join("open.sock");
    if direct.as_os_str().as_bytes().len() <= MAX_SOCKET_PATH {
        return direct;
    }
    let candidate = fallback_dir.join(short_name(places));
    if candidate.as_os_str().as_bytes().len() <= MAX_SOCKET_PATH {
        candidate
    } else {
        PathBuf::from("/tmp").join(short_name(places))
    }
}

fn path(places: &Places) -> PathBuf {
    let fallback = darwin_temp_dir().unwrap_or_else(std::env::temp_dir);
    path_for(places, &fallback)
}

fn same_user(stream: &UnixStream) -> bool {
    let (mut euid, mut egid): (libc::uid_t, libc::gid_t) = (0, 0);
    let ok = unsafe { libc::getpeereid(stream.as_raw_fd(), &mut euid, &mut egid) };
    ok == 0 && euid == unsafe { libc::geteuid() }
}

fn file_id(path: &Path) -> Option<(u64, u64)> {
    fs::symlink_metadata(path).ok().map(|meta| (meta.dev(), meta.ino()))
}

impl Door {
    pub fn open(places: &Places) -> Result<Self> {
        let path = path(places);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        if let Ok(meta) = fs::symlink_metadata(&path) {
            if meta.uid() != unsafe { libc::geteuid() } {
                return Err(Error::new(ErrorKind::PermissionDenied, "the door belongs to another user"));
            }
            if UnixStream::connect(&path).is_ok() {
                return Err(Error::new(ErrorKind::AddrInUse, "the door is already open"));
            }
            if let Err(error) = fs::remove_file(&path)
                && error.kind() != ErrorKind::NotFound
            {
                return Err(error);
            }
        }
        let listener = UnixListener::bind(&path)?;
        fs::set_permissions(&path, Permissions::from_mode(0o600))?;
        let id = file_id(&path);
        Ok(Self { listener, path, id })
    }

    pub fn next(&mut self) -> Result<UnixStream> {
        loop {
            let (caller, _) = self.listener.accept()?;
            if same_user(&caller) {
                return Ok(caller);
            }
        }
    }
}

impl Drop for Door {
    fn drop(&mut self) {
        if self.id.is_some() && file_id(&self.path) == self.id {
            drop(fs::remove_file(&self.path));
        }
    }
}

pub fn call(places: &Places) -> Result<UnixStream> {
    let stream = UnixStream::connect(path(places))?;
    if !same_user(&stream) {
        return Err(Error::new(ErrorKind::PermissionDenied, "the door belongs to another user"));
    }
    Ok(stream)
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};

    use super::*;

    #[test]
    fn a_bound_door_is_private_exclusive_and_cleaned_up_on_drop() {
        let folder = tempfile::tempdir().unwrap();
        let places = Places { data: folder.path().join("data"), plugins: None };
        let sock = path(&places);
        let door = Door::open(&places).unwrap();
        let mode = fs::symlink_metadata(&sock).unwrap().mode() & 0o777;
        assert_eq!(mode, 0o600);
        let second = Door::open(&places);
        assert_eq!(second.err().map(|error| error.kind()), Some(ErrorKind::AddrInUse));
        drop(door);
        assert!(!sock.exists());
    }

    #[test]
    fn a_stale_socket_file_is_replaced() {
        let folder = tempfile::tempdir().unwrap();
        let places = Places { data: folder.path().join("data"), plugins: None };
        fs::create_dir_all(&places.data).unwrap();
        let sock = path(&places);
        let stale = UnixListener::bind(&sock).unwrap();
        drop(stale);
        assert!(sock.exists());
        let _door = Door::open(&places).unwrap();
        assert!(sock.exists());
    }

    #[test]
    fn a_long_data_path_with_spaces_and_chinese_falls_back_within_sun_path_limit() {
        let folder = tempfile::tempdir().unwrap();
        let deep = folder
            .path()
            .join("a very long folder 名字 with spaces")
            .join("another nested directory segment 很长")
            .join("data");
        let places = Places { data: deep, plugins: None };
        assert!(places.data.join("open.sock").as_os_str().as_bytes().len() > MAX_SOCKET_PATH);
        let mut door = Door::open(&places).unwrap();
        let mut client = call(&places).unwrap();
        client.write_all(b"hello").unwrap();
        drop(client);
        let mut server = door.next().unwrap();
        let mut received = String::new();
        server.read_to_string(&mut received).unwrap();
        assert_eq!(received, "hello");
    }

    #[test]
    fn path_for_picks_short_fallback_when_needed() {
        let short = Places { data: PathBuf::from("/a/b"), plugins: None };
        assert_eq!(path_for(&short, Path::new("/tmp")), PathBuf::from("/a/b/open.sock"));
        let long = Places { data: PathBuf::from(format!("/{}", "a".repeat(120))), plugins: None };
        let picked = path_for(&long, Path::new("/var/folders/xx/yy/T"));
        assert!(picked.starts_with("/var/folders/xx/yy/T"));
        assert!(picked.as_os_str().as_bytes().len() <= MAX_SOCKET_PATH);
    }
}
