use std::{
    fs::{self, Permissions},
    io::{Error, ErrorKind, Read, Result},
    os::{
        fd::AsRawFd,
        unix::{
            ffi::{OsStrExt, OsStringExt},
            fs::{FileTypeExt, MetadataExt, PermissionsExt},
            net::{UnixDatagram, UnixListener, UnixStream},
        },
    },
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use super::{Handed, asks_of_the_old};
use crate::{places::Places, start::Asks};

const MAX_SOCKET_PATH: usize = 100;
const OLD_SPEAKS_WITHIN: Duration = Duration::from_secs(5);

pub type OldName = PathBuf;

pub fn old_name(identity: &str) -> OldName {
    PathBuf::from(format!("/tmp/{}_si.sock", identity.replace(['.', '-'], "_")))
}

fn listened_to(path: &Path) -> Result<bool> {
    match UnixDatagram::unbound()?.connect(path) {
        Ok(()) => Ok(true),
        Err(error) if error.raw_os_error() == Some(libc::EPROTOTYPE) => Ok(true),
        Err(error) if matches!(error.kind(), ErrorKind::NotFound | ErrorKind::ConnectionRefused) => Ok(false),
        Err(error) => Err(error),
    }
}

fn claim(name: &Path) -> Result<Option<Door>> {
    claim_for(name, unsafe { libc::geteuid() })
}

pub fn is_free(name: &Path) -> Result<bool> {
    Ok(claim(name)?.is_some())
}

fn is_own_socket(path: &Path, owner: u32) -> Result<Option<()>> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.uid() != owner || !meta.file_type().is_socket() => {
            Err(Error::new(ErrorKind::PermissionDenied, "the door is not a socket of this user"))
        }
        Ok(_) => Ok(Some(())),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

fn claim_for(path: &Path, owner: u32) -> Result<Option<Door>> {
    if is_own_socket(path, owner)?.is_some() {
        if listened_to(path)? {
            return Ok(None);
        }
        remove_left_behind(path)?;
    }
    match Door::bind(path.to_path_buf()) {
        Err(error) if error.kind() == ErrorKind::AddrInUse => Ok(None),
        made => made.map(Some),
    }
}

fn remove_left_behind(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

fn hear_one(caller: UnixStream) -> Option<Asks> {
    drop(caller.set_read_timeout(Some(OLD_SPEAKS_WITHIN)));
    let mut bytes = Vec::new();
    caller.take(super::LONGEST + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() as u64 > super::LONGEST {
        return None;
    }
    let said = String::from_utf8(bytes).ok()?;
    let (from, words) = said.split_once("\0\0")?;
    asks_of_the_old(from, words.split('\0'))
}

pub fn listen(name: &Path, handed: &Handed) -> Result<bool> {
    let Some(mut door) = claim(name)? else { return Ok(false) };
    let handed = Arc::clone(handed);
    std::thread::Builder::new().name("old-door".into()).spawn(move || {
        loop {
            match door.next() {
                Ok(caller) => {
                    let handed = Arc::clone(&handed);
                    drop(std::thread::Builder::new().name("old-caller".into()).spawn(move || {
                        if let Some(asks) = hear_one(caller) {
                            handed(asks);
                        }
                    }));
                }
                Err(error) => {
                    log::warn!("the old version cannot be answered: {error}");
                    std::thread::sleep(Duration::from_secs(1));
                }
            }
        }
    })?;
    Ok(true)
}

#[cfg(test)]
#[path = "mac/old_tests.rs"]
mod old_tests;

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

fn paths_for(places: &Places, fallback_dir: &Path) -> Vec<PathBuf> {
    let short = short_name(places);
    let temp = fallback_dir.join(&short);
    let backup = if temp.as_os_str().as_bytes().len() <= MAX_SOCKET_PATH {
        temp
    } else {
        PathBuf::from("/tmp").join(short)
    };
    let mut paths = Vec::with_capacity(2);
    let usual = places.data.join("open.sock");
    if usual.as_os_str().as_bytes().len() <= MAX_SOCKET_PATH {
        paths.push(usual);
    }
    if backup.as_os_str().as_bytes().len() <= MAX_SOCKET_PATH && paths.last() != Some(&backup) {
        paths.push(backup);
    }
    paths
}

fn paths(places: &Places) -> Vec<PathBuf> {
    paths_for(places, &darwin_temp_dir().unwrap_or_else(std::env::temp_dir))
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
        let mut refused = None;
        for path in paths(places) {
            match Self::open_at(path) {
                Err(error) if error.kind() != ErrorKind::AddrInUse => {
                    refused.get_or_insert(error);
                }
                settled => return settled,
            }
        }
        Err(refused.unwrap_or_else(|| ErrorKind::NotFound.into()))
    }

    fn open_at(path: PathBuf) -> Result<Self> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        if is_own_socket(&path, unsafe { libc::geteuid() })?.is_some() {
            if listened_to(&path)? {
                return Err(Error::new(ErrorKind::AddrInUse, "the door is already open"));
            }
            remove_left_behind(&path)?;
        }
        Self::bind(path)
    }

    fn bind(path: PathBuf) -> Result<Self> {
        let listener = UnixListener::bind(&path)?;
        let id = file_id(&path);
        let door = Self { listener, path, id };
        fs::set_permissions(&door.path, Permissions::from_mode(0o600))?;
        Ok(door)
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
    let owner = unsafe { libc::geteuid() };
    let mut refused = None;
    for path in paths(places) {
        match is_own_socket(&path, owner) {
            Ok(Some(())) => {}
            Ok(None) => {
                refused = refused.or_else(|| Some(ErrorKind::NotFound.into()));
                continue;
            }
            Err(error) => {
                refused = refused.or(Some(error));
                continue;
            }
        }
        match UnixStream::connect(&path) {
            Ok(stream) if same_user(&stream) => return Ok(stream),
            Ok(_) => refused = Some(Error::new(ErrorKind::PermissionDenied, "the door belongs to another user")),
            Err(error) => refused = refused.or(Some(error)),
        }
    }
    Err(refused.unwrap_or_else(|| ErrorKind::NotFound.into()))
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;

    #[test]
    fn a_bound_door_is_private_exclusive_and_cleaned_up_on_drop() {
        let folder = tempfile::tempdir().unwrap();
        let places = Places { data: folder.path().join("data"), plugins: None };
        let sock = paths(&places).remove(0);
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
        let sock = paths(&places).remove(0);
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
    fn a_short_path_in_the_temporary_folder_is_there_when_the_data_folder_does_not_do() {
        let short = Places { data: PathBuf::from("/a/b"), plugins: None };
        let paths = paths_for(&short, Path::new("/var/folders/xx/yy/T"));
        assert_eq!(paths[0], Path::new("/a/b/open.sock"));
        assert!(paths.len() == 2 && paths[1].starts_with("/var/folders/xx/yy/T"));
        let long = Places { data: PathBuf::from(format!("/{}", "a".repeat(120))), plugins: None };
        assert_eq!(paths_for(&long, Path::new("/var/folders/xx/yy/T")).len(), 1);
        let last = paths_for(&long, Path::new(&format!("/{}", "t".repeat(90))));
        assert!(last.len() == 1 && last[0].starts_with("/tmp"));
        assert!(paths.iter().chain(&last).all(|path| path.as_os_str().as_bytes().len() <= MAX_SOCKET_PATH));
    }

    #[test]
    fn a_data_folder_that_cannot_hold_a_socket_still_has_a_door() {
        let folder = tempfile::tempdir().unwrap();
        let places = Places { data: folder.path().join("data"), plugins: None };
        fs::create_dir_all(places.data.join("open.sock").join("full")).unwrap();
        let mut door = Door::open(&places).unwrap();
        assert!(!door.path.starts_with(folder.path()));
        call(&places).unwrap().write_all(b"hello").unwrap();
        let mut received = String::new();
        door.next().unwrap().read_to_string(&mut received).unwrap();
        assert_eq!(received, "hello");
        assert_eq!(Door::open(&places).err().map(|error| error.kind()), Some(ErrorKind::AddrInUse));
    }

    #[test]
    fn a_regular_file_or_symlink_at_open_sock_is_not_deleted_or_called() {
        let folder = tempfile::tempdir().unwrap();
        let places = Places { data: folder.path().join("data"), plugins: None };
        fs::create_dir_all(&places.data).unwrap();
        let file = places.data.join("open.sock");
        fs::write(&file, "kept").unwrap();
        let door = Door::open(&places).unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "kept");
        assert!(!door.path.starts_with(folder.path()));
        drop(door);
        fs::remove_file(&file).unwrap();

        let other_sock = folder.path().join("other.sock");
        let other = UnixListener::bind(&other_sock).unwrap();
        other.set_nonblocking(true).unwrap();
        std::os::unix::fs::symlink(&other_sock, &file).unwrap();
        assert!(call(&places).is_err());
        assert_eq!(other.accept().err().map(|error| error.kind()), Some(ErrorKind::WouldBlock));
        let door = Door::open(&places).unwrap();
        assert!(fs::symlink_metadata(&file).unwrap().file_type().is_symlink());
        assert!(!door.path.starts_with(folder.path()));
        drop(door);
    }

    #[test]
    fn probing_a_live_door_never_wakes_its_accept_loop() {
        let folder = tempfile::tempdir().unwrap();
        let places = Places { data: folder.path().join("data"), plugins: None };
        let door = Door::open(&places).unwrap();
        door.listener.set_nonblocking(true).unwrap();
        assert_eq!(Door::open(&places).err().map(|error| error.kind()), Some(ErrorKind::AddrInUse));
        assert_eq!(door.listener.accept().err().map(|error| error.kind()), Some(ErrorKind::WouldBlock));
    }

    #[test]
    fn tmp_remains_a_fallback_when_temp_dir_is_too_long() {
        let short = Places { data: PathBuf::from("/a/b"), plugins: None };
        let long_tmp = PathBuf::from(format!("/{}", "t".repeat(90)));
        let list = paths_for(&short, &long_tmp);
        assert_eq!(list.len(), 2);
        assert_eq!(list[0], Path::new("/a/b/open.sock"));
        assert!(list[1].starts_with("/tmp"));
    }
}
