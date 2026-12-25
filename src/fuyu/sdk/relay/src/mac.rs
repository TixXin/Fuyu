#![allow(unsafe_code)]

use std::ffi::{OsStr, c_char, c_int, c_short, c_uint, c_void};
use std::fs::{self, DirBuilder, File, OpenOptions, Permissions};
use std::io::{self, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{DirBuilderExt, FileTypeExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::thread::sleep;
use std::time::{Duration, Instant};

use crate::endpoint::Endpoint;
use crate::message::Ancestor;

const SUN_PATH_LIMIT: usize = 103;
const SOL_SOCKET: c_int = 0xffff;
const SO_NOSIGPIPE: c_int = 0x1022;
const SOL_LOCAL: c_int = 0;
const LOCAL_PEERPID: c_int = 0x002;
const MSG_PEEK: c_int = 0x2;
const MSG_DONTWAIT: c_int = 0x80;
const POLLIN: c_short = 0x0001;
const LOCK_EX: c_int = 0x02;
const LOCK_NB: c_int = 0x04;
const O_NOFOLLOW: c_int = 0x0100;
const CS_DARWIN_USER_TEMP_DIR: c_int = 65537;
const PROC_PIDTBSDINFO: c_int = 3;
const PROC_PIDPATHINFO_MAXSIZE: usize = 4096;
const EINTR: i32 = 4;
const EAGAIN: i32 = 35;
const LAUNCHD: u32 = 1;
const MAX_ANCESTORS: usize = 12;
const WRITE_LIMIT: Duration = Duration::from_secs(5);
const BUSY_FOR: Duration = Duration::from_secs(2);
const RETRY_PAUSE: Duration = Duration::from_millis(10);

#[repr(C)]
struct PollFd {
    fd: c_int,
    events: c_short,
    revents: c_short,
}

#[repr(C)]
struct ProcBsdInfo {
    pbi_flags: u32,
    pbi_status: u32,
    pbi_xstatus: u32,
    pbi_pid: u32,
    pbi_ppid: u32,
    pbi_uid: u32,
    pbi_gid: u32,
    pbi_ruid: u32,
    pbi_rgid: u32,
    pbi_svuid: u32,
    pbi_svgid: u32,
    rfu_1: u32,
    pbi_comm: [c_char; 16],
    pbi_name: [c_char; 32],
    pbi_nfiles: u32,
    pbi_pgid: u32,
    pbi_pjobc: u32,
    e_tdev: u32,
    e_tpgid: u32,
    pbi_nice: i32,
    pbi_start_tvsec: u64,
    pbi_start_tvusec: u64,
}

const _: () = assert!(size_of::<ProcBsdInfo>() == 136);

unsafe extern "C" {
    fn geteuid() -> u32;
    fn getpeereid(socket: c_int, euid: *mut u32, egid: *mut u32) -> c_int;
    fn getsockopt(socket: c_int, level: c_int, option_name: c_int, option_value: *mut c_void, option_len: *mut c_uint) -> c_int;
    fn setsockopt(socket: c_int, level: c_int, option_name: c_int, option_value: *const c_void, option_len: c_uint) -> c_int;
    fn recv(socket: c_int, buffer: *mut c_void, length: usize, flags: c_int) -> isize;
    fn poll(fds: *mut PollFd, nfds: c_uint, timeout: c_int) -> c_int;
    fn flock(fd: c_int, operation: c_int) -> c_int;
    fn confstr(name: c_int, buf: *mut c_char, len: usize) -> usize;
    fn proc_pidinfo(pid: c_int, flavor: c_int, arg: u64, buffer: *mut c_void, buffersize: c_int) -> c_int;
    fn proc_pidpath(pid: c_int, buffer: *mut c_void, buffersize: u32) -> c_int;
    fn responsibility_get_pid_responsible_for_pid(pid: c_int) -> c_int;
}

pub(crate) enum Connect {
    Open(Stream),
    Nobody,
    Stranger,
}

pub(crate) struct Stream {
    inner: UnixStream,
    deadline: Option<Instant>,
}

impl Stream {
    fn new(inner: UnixStream) -> Self {
        Self { inner, deadline: None }
    }

    pub fn within<T>(&mut self, time: Duration, read: impl FnOnce(&mut Stream) -> io::Result<T>) -> io::Result<T> {
        self.deadline = Some(Instant::now() + time);
        let result = read(self);
        self.deadline = None;
        result
    }

    fn peek(&self) -> io::Result<bool> {
        let mut byte = 0u8;
        loop {
            let found = unsafe { recv(self.inner.as_raw_fd(), (&raw mut byte).cast::<c_void>(), 1, MSG_PEEK | MSG_DONTWAIT) };
            if found > 0 {
                return Ok(true);
            }
            if found == 0 {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
            let err = io::Error::last_os_error();
            match err.raw_os_error() {
                Some(EINTR) => continue,
                Some(EAGAIN) => return Ok(false),
                _ => return Err(err),
            }
        }
    }

    fn pull(&self, buffer: &mut [u8]) -> io::Result<usize> {
        let taken = unsafe { recv(self.inner.as_raw_fd(), buffer.as_mut_ptr().cast::<c_void>(), buffer.len(), MSG_DONTWAIT) };
        usize::try_from(taken).map_err(|_| io::Error::last_os_error())
    }

    pub fn ready(&mut self) -> io::Result<bool> {
        self.peek()
    }

    pub fn closed(&mut self) -> bool {
        self.peek().is_err()
    }

    pub fn acknowledge(&mut self) {
        self.write_all(&[1]).ok();
    }

    pub fn wait_for_ack(&mut self, time: Duration) -> bool {
        let mut byte = [0];
        self.within(time, |stream| stream.read_exact(&mut byte)).is_ok()
    }
}

impl Read for Stream {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let Some(deadline) = self.deadline else {
            return self.inner.read(buffer);
        };
        loop {
            let now = Instant::now();
            if now >= deadline {
                return Err(io::ErrorKind::TimedOut.into());
            }
            let timeout = deadline.duration_since(now).as_millis().clamp(1, c_int::MAX as u128) as c_int;
            let mut pfd = PollFd { fd: self.inner.as_raw_fd(), events: POLLIN, revents: 0 };
            let ready = unsafe { poll(&raw mut pfd, 1, timeout) };
            if ready == 0 {
                return Err(io::ErrorKind::TimedOut.into());
            }
            if ready < 0 {
                let err = io::Error::last_os_error();
                if err.raw_os_error() == Some(EINTR) {
                    continue;
                }
                return Err(err);
            }
            match self.pull(buffer) {
                Err(err) if matches!(err.raw_os_error(), Some(EINTR | EAGAIN)) => {}
                other => return other,
            }
        }
    }
}

impl Write for Stream {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        self.inner.write(buffer)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

pub(crate) struct Listener {
    inner: UnixListener,
    sock: PathBuf,
    dev: u64,
    ino: u64,
    uid: u32,
    _lock: File,
}

impl Listener {
    pub fn bind(endpoint: &Endpoint) -> io::Result<Listener> {
        fs::create_dir_all(&endpoint.home)?;
        let real_home = fs::canonicalize(&endpoint.home)?;
        let uid = current_uid();
        let (dir, sock) = socket_location(&real_home, uid);
        prepare_private_dir(&dir, uid)?;
        let lock = acquire_lock(&lock_path(&sock), uid)?;
        let inner = bind_socket(&sock, uid)?;
        let meta = fs::symlink_metadata(&sock)?;
        Ok(Listener { inner, sock, dev: meta.dev(), ino: meta.ino(), uid, _lock: lock })
    }

    pub fn accept(&mut self) -> io::Result<Stream> {
        let (stream, _) = self.inner.accept()?;
        if !uid_matches(peer_uid(stream.as_raw_fd()), self.uid) {
            return Err(io::Error::new(io::ErrorKind::PermissionDenied, "relay client belongs to another user"));
        }
        Ok(Stream::new(limited(stream)))
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        if let Ok(meta) = fs::symlink_metadata(&self.sock)
            && meta.file_type().is_socket()
            && meta.dev() == self.dev
            && meta.ino() == self.ino
        {
            fs::remove_file(&self.sock).ok();
        }
    }
}

pub(crate) fn connect(endpoint: &Endpoint) -> Connect {
    let real_home = match fs::canonicalize(&endpoint.home) {
        Ok(path) => path,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Connect::Nobody,
        Err(_) => return Connect::Stranger,
    };
    let uid = current_uid();
    let (dir, sock) = socket_location(&real_home, uid);
    if let Err(early) = verify_client_target(&dir, &sock, uid) {
        return early;
    }
    let until = Instant::now() + BUSY_FOR;
    loop {
        match UnixStream::connect(&sock) {
            Ok(stream) => {
                if !trusted(&stream, endpoint, uid) {
                    return Connect::Stranger;
                }
                return Connect::Open(Stream::new(limited(stream)));
            }
            Err(err) if matches!(err.kind(), io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused) => {
                return Connect::Nobody;
            }
            Err(err) if err.kind() == io::ErrorKind::PermissionDenied => {
                return Connect::Stranger;
            }
            Err(err)
                if matches!(err.kind(), io::ErrorKind::Interrupted | io::ErrorKind::WouldBlock)
                    && Instant::now() < until =>
            {
                sleep(RETRY_PAUSE);
            }
            Err(_) => return Connect::Nobody,
        }
    }
}

fn current_uid() -> u32 {
    unsafe { geteuid() }
}

fn darwin_user_temp_dir() -> Option<PathBuf> {
    let mut buffer = vec![0u8; 512];
    let len = unsafe { confstr(CS_DARWIN_USER_TEMP_DIR, buffer.as_mut_ptr().cast::<c_char>(), buffer.len()) };
    if len == 0 || len > buffer.len() {
        return None;
    }
    let end = buffer[..len].iter().position(|&b| b == 0).unwrap_or(len);
    (end > 0).then(|| PathBuf::from(OsStr::from_bytes(&buffer[..end])))
}

fn socket_location_with(real_home: &Path, uid: u32, user_temp: Option<&Path>) -> (PathBuf, PathBuf) {
    let direct_dir = real_home.join("relay");
    let direct_sock = direct_dir.join("s");
    if direct_sock.as_os_str().as_bytes().len() <= SUN_PATH_LIMIT {
        return (direct_dir, direct_sock);
    }
    let key = Endpoint::new(real_home).key(&uid.to_string());
    if let Some(base) = user_temp {
        let dir = base.join("fuyu-r");
        let sock = dir.join(&key);
        if sock.as_os_str().as_bytes().len() <= SUN_PATH_LIMIT {
            return (dir, sock);
        }
    }
    let dir = PathBuf::from(format!("/private/tmp/fuyu-r-{uid}"));
    let sock = dir.join(key);
    (dir, sock)
}

fn socket_location(real_home: &Path, uid: u32) -> (PathBuf, PathBuf) {
    socket_location_with(real_home, uid, darwin_user_temp_dir().as_deref())
}

fn lock_path(sock: &Path) -> PathBuf {
    let mut raw = sock.as_os_str().to_os_string();
    raw.push(".lock");
    PathBuf::from(raw)
}

fn prepare_private_dir(dir: &Path, uid: u32) -> io::Result<()> {
    if let Err(err) = fs::symlink_metadata(dir) {
        if err.kind() != io::ErrorKind::NotFound {
            return Err(err);
        }
        let mut builder = DirBuilder::new();
        builder.recursive(true).mode(0o700);
        builder.create(dir)?;
    }
    let meta = fs::symlink_metadata(dir)?;
    if !meta.file_type().is_dir() {
        return Err(io::Error::new(io::ErrorKind::PermissionDenied, "relay socket folder is not a directory"));
    }
    if meta.uid() != uid {
        return Err(io::Error::new(io::ErrorKind::PermissionDenied, "relay socket folder belongs to another user"));
    }
    if (meta.mode() & 0o777) != 0o700 {
        fs::set_permissions(dir, Permissions::from_mode(0o700))?;
    }
    let verified = fs::symlink_metadata(dir)?;
    if !verified.file_type().is_dir() || verified.uid() != uid || (verified.mode() & 0o777) != 0o700 {
        return Err(io::Error::new(io::ErrorKind::PermissionDenied, "relay socket folder is not private"));
    }
    Ok(())
}

fn acquire_lock(path: &Path, uid: u32) -> io::Result<File> {
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .custom_flags(O_NOFOLLOW)
        .open(path)?;
    let meta = file.metadata()?;
    if !meta.file_type().is_file() || meta.uid() != uid {
        return Err(io::Error::new(io::ErrorKind::PermissionDenied, "relay lock file is invalid"));
    }
    let locked = unsafe { flock(file.as_raw_fd(), LOCK_EX | LOCK_NB) };
    if locked != 0 {
        return Err(io::Error::new(io::ErrorKind::AddrInUse, "relay socket is already in use"));
    }
    Ok(file)
}

fn bind_socket(sock: &Path, uid: u32) -> io::Result<UnixListener> {
    match UnixListener::bind(sock) {
        Ok(listener) => {
            fs::set_permissions(sock, Permissions::from_mode(0o600))?;
            Ok(listener)
        }
        Err(err) if err.kind() == io::ErrorKind::AddrInUse => {
            let meta = fs::symlink_metadata(sock)?;
            if !meta.file_type().is_socket() || meta.uid() != uid {
                return Err(err);
            }
            match UnixStream::connect(sock) {
                Ok(_) => Err(err),
                Err(probe) if probe.kind() == io::ErrorKind::ConnectionRefused => {
                    fs::remove_file(sock)?;
                    let listener = UnixListener::bind(sock)?;
                    fs::set_permissions(sock, Permissions::from_mode(0o600))?;
                    Ok(listener)
                }
                Err(_) => Err(err),
            }
        }
        Err(err) => Err(err),
    }
}

fn verify_client_target(dir: &Path, sock: &Path, uid: u32) -> Result<(), Connect> {
    let dir_meta = match fs::symlink_metadata(dir) {
        Ok(meta) => meta,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Err(Connect::Nobody),
        Err(_) => return Err(Connect::Stranger),
    };
    if !dir_meta.file_type().is_dir() || dir_meta.uid() != uid || (dir_meta.mode() & 0o077) != 0 {
        return Err(Connect::Stranger);
    }
    let sock_meta = match fs::symlink_metadata(sock) {
        Ok(meta) => meta,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Err(Connect::Nobody),
        Err(_) => return Err(Connect::Stranger),
    };
    if !sock_meta.file_type().is_socket() || sock_meta.uid() != uid {
        return Err(Connect::Stranger);
    }
    Ok(())
}

fn limited(stream: UnixStream) -> UnixStream {
    let one: c_int = 1;
    let size = size_of::<c_int>() as c_uint;
    unsafe { setsockopt(stream.as_raw_fd(), SOL_SOCKET, SO_NOSIGPIPE, (&raw const one).cast::<c_void>(), size) };
    stream.set_write_timeout(Some(WRITE_LIMIT)).ok();
    stream
}

fn peer_uid(fd: c_int) -> Option<u32> {
    let (mut uid, mut gid) = (0u32, 0u32);
    (unsafe { getpeereid(fd, &raw mut uid, &raw mut gid) } == 0).then_some(uid)
}

fn peer_pid(fd: c_int) -> Option<u32> {
    let mut pid: c_int = 0;
    let mut len = size_of::<c_int>() as c_uint;
    let ok = unsafe { getsockopt(fd, SOL_LOCAL, LOCAL_PEERPID, (&raw mut pid).cast::<c_void>(), &raw mut len) };
    (ok == 0 && len == size_of::<c_int>() as c_uint).then(|| u32::try_from(pid).ok()).flatten().filter(|pid| *pid > 0)
}

fn uid_matches(peer: Option<u32>, expected_uid: u32) -> bool {
    peer == Some(expected_uid)
}

fn same_file(one: &Path, other: &Path) -> bool {
    let (Ok(first), Ok(second)) = (fs::metadata(one), fs::metadata(other)) else {
        return false;
    };
    first.dev() == second.dev() && first.ino() == second.ino()
}

fn trusted_peer(expected_program: Option<&Path>, peer: Option<u32>, uid: u32, peer_program: Option<&Path>) -> bool {
    if !uid_matches(peer, uid) {
        return false;
    }
    let (Some(expected), Some(actual)) = (expected_program, peer_program) else {
        return false;
    };
    same_file(actual, expected)
}

fn trusted(stream: &UnixStream, endpoint: &Endpoint, uid: u32) -> bool {
    let expected = endpoint.program();
    let fd = stream.as_raw_fd();
    let peer = peer_uid(fd);
    let program = peer_pid(fd).and_then(program_of).map(PathBuf::from);
    trusted_peer(expected.as_deref(), peer, uid, program.as_deref())
}

fn bsd_info(pid: u32) -> Option<ProcBsdInfo> {
    let pid = c_int::try_from(pid).ok().filter(|pid| *pid > 0)?;
    let mut info: ProcBsdInfo = unsafe { std::mem::zeroed() };
    let size = c_int::try_from(size_of::<ProcBsdInfo>()).ok()?;
    let written = unsafe { proc_pidinfo(pid, PROC_PIDTBSDINFO, 0, (&raw mut info).cast::<c_void>(), size) };
    (written == size).then_some(info)
}

fn program_of(pid: u32) -> Option<String> {
    let pid = c_int::try_from(pid).ok().filter(|pid| *pid > 0)?;
    let mut buffer = vec![0u8; PROC_PIDPATHINFO_MAXSIZE];
    let length = unsafe { proc_pidpath(pid, buffer.as_mut_ptr().cast::<c_void>(), buffer.len() as u32) };
    let length = usize::try_from(length).ok().filter(|length| *length > 0)?;
    buffer.truncate(length);
    String::from_utf8(buffer).ok()
}

fn c_text(chars: &[c_char]) -> Option<String> {
    let bytes: Vec<u8> = chars.iter().take_while(|&&ch| ch != 0).map(|&ch| ch as u8).collect();
    (!bytes.is_empty()).then(|| String::from_utf8_lossy(&bytes).into_owned())
}

fn name_of(info: &ProcBsdInfo, path: Option<&str>) -> String {
    path.and_then(|path| Path::new(path).file_name())
        .map(|name| name.to_string_lossy().into_owned())
        .or_else(|| c_text(&info.pbi_name))
        .or_else(|| c_text(&info.pbi_comm))
        .unwrap_or_default()
}

fn started_at(info: &ProcBsdInfo) -> u64 {
    info.pbi_start_tvsec.saturating_mul(1_000_000).saturating_add(info.pbi_start_tvusec)
}

fn responsible_parent(pid: u32) -> Option<u32> {
    let raw = unsafe { responsibility_get_pid_responsible_for_pid(c_int::try_from(pid).ok()?) };
    let responsible = u32::try_from(raw).ok()?;
    (responsible > LAUNCHD && responsible != pid).then_some(responsible)
}

/// The processes above this one, nearest first, at most twelve.
pub fn ancestors() -> Vec<Ancestor> {
    let mut chain: Vec<Ancestor> = Vec::new();
    let mut current = std::process::id();
    while chain.len() < MAX_ANCESTORS {
        let Some(current_info) = bsd_info(current) else { break };
        let parent = if current_info.pbi_ppid == LAUNCHD {
            responsible_parent(current).unwrap_or(LAUNCHD)
        } else {
            current_info.pbi_ppid
        };
        if parent == 0 || parent == current || chain.iter().any(|seen| seen.pid == parent) {
            break;
        }
        let Some(parent_info) = bsd_info(parent) else { break };
        let path = program_of(parent);
        chain.push(Ancestor {
            pid: parent,
            name: name_of(&parent_info, path.as_deref()),
            started: Some(started_at(&parent_info)),
        });
        current = parent;
    }
    chain
}

/// The Windows Git Bash binary; `None` on macOS.
pub fn git_bash() -> Option<PathBuf> {
    None
}

/// The Windows system folder; `None` on macOS.
pub fn system_directory() -> Option<String> {
    None
}

#[cfg(test)]
#[path = "mac/tests.rs"]
mod tests;
