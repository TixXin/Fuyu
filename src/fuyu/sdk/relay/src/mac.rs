#![allow(unsafe_code)]

#[path = "mac/watch.rs"]
mod watch;

use std::ffi::{OsStr, c_char, c_int, c_short, c_uint, c_void};
use std::fs::{self, DirBuilder, File, Metadata, OpenOptions, Permissions};
use std::io::{self, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{DirBuilderExt, FileTypeExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::ptr::null_mut;
use std::sync::{Arc, atomic::{AtomicBool, Ordering}};
use std::thread::sleep;
use std::time::{Duration, Instant};

use crate::endpoint::Endpoint;
use crate::message::Ancestor;
use watch::Watch;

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
const F_GETLK: c_int = 7;
const F_RDLCK: c_short = 1;
const F_UNLCK: c_short = 2;
const O_NOFOLLOW: c_int = 0x0100;
const CS_DARWIN_USER_TEMP_DIR: c_int = 65537;
const CTL_KERN: c_int = 1;
const KERN_PROC: c_int = 14;
const KERN_PROC_PID: c_int = 1;
const PROC_PIDPATHINFO_MAXSIZE: usize = 4096;
const EINTR: i32 = 4;
const EAGAIN: i32 = 35;
const LAUNCHD: u32 = 1;
const MAX_ANCESTORS: usize = 12;
const WRITE_LIMIT: Duration = Duration::from_secs(5);
const BUSY_FOR: Duration = Duration::from_secs(2);
const RETRY_PAUSE: Duration = Duration::from_millis(10);
const LOCK_LINGERS: Duration = Duration::from_millis(500);
const LOCK_RETRY: Duration = Duration::from_millis(5);
const SETTLE: Duration = Duration::from_millis(100);
const LOOK_AGAIN: Duration = Duration::from_secs(2);

#[repr(C)]
struct PollFd {
    fd: c_int,
    events: c_short,
    revents: c_short,
}

#[repr(C)]
struct Flock {
    start: i64,
    length: i64,
    pid: c_int,
    kind: c_short,
    whence: c_short,
}

struct About {
    parent: u32,
    started: u64,
    name: String,
}

unsafe extern "C" {
    fn geteuid() -> u32;
    fn getpeereid(socket: c_int, euid: *mut u32, egid: *mut u32) -> c_int;
    fn getsockopt(socket: c_int, level: c_int, option_name: c_int, option_value: *mut c_void, option_len: *mut c_uint) -> c_int;
    fn setsockopt(socket: c_int, level: c_int, option_name: c_int, option_value: *const c_void, option_len: c_uint) -> c_int;
    fn recv(socket: c_int, buffer: *mut c_void, length: usize, flags: c_int) -> isize;
    fn poll(fds: *mut PollFd, nfds: c_uint, timeout: c_int) -> c_int;
    fn flock(fd: c_int, operation: c_int) -> c_int;
    fn fcntl(fd: c_int, command: c_int, ...) -> c_int;
    fn confstr(name: c_int, buf: *mut c_char, len: usize) -> usize;
    fn sysctl(name: *mut c_int, count: c_uint, old: *mut c_void, old_size: *mut usize, new: *mut c_void, new_size: usize) -> c_int;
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
    stopped: Option<Arc<AtomicBool>>,
}

impl Stream {
    fn new(inner: UnixStream) -> Self {
        Self { inner, deadline: None, stopped: None }
    }

    pub fn stop_with(&mut self, stop: Arc<AtomicBool>) {
        self.stopped = Some(stop);
        self.inner.set_write_timeout(Some(SETTLE)).ok();
    }

    fn check(&self) -> io::Result<()> {
        if self.stopped.as_ref().is_some_and(|stop| stop.load(Ordering::Acquire)) {
            return Err(io::ErrorKind::ConnectionAborted.into());
        }
        Ok(())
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
            self.check()?;
            let now = Instant::now();
            if now >= deadline {
                return Err(io::ErrorKind::TimedOut.into());
            }
            let timeout = deadline.duration_since(now).as_millis().clamp(1, c_int::MAX as u128) as c_int;
            let timeout = if self.stopped.is_some() { timeout.min(100) } else { timeout };
            let mut pfd = PollFd { fd: self.inner.as_raw_fd(), events: POLLIN, revents: 0 };
            let ready = unsafe { poll(&raw mut pfd, 1, timeout) };
            if ready == 0 {
                continue;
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
        let until = Instant::now() + WRITE_LIMIT;
        loop {
            self.check()?;
            match self.inner.write(buffer) {
                Err(error) if self.stopped.is_some()
                    && matches!(error.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut)
                    && Instant::now() < until => {}
                result => return result,
            }
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

type FileId = (u64, u64);

pub(crate) struct Listener {
    inner: UnixListener,
    stopped: Option<Arc<AtomicBool>>,
    home: (PathBuf, FileId),
    dir: PathBuf,
    sock: PathBuf,
    id: FileId,
    uid: u32,
    lock: File,
    watch: Option<Watch>,
}

impl Listener {
    pub fn bind(endpoint: &Endpoint) -> io::Result<Listener> {
        fs::create_dir_all(&endpoint.home)?;
        let real_home = fs::canonicalize(&endpoint.home)?;
        let uid = current_uid();
        let mut refused = None;
        for (dir, sock) in socket_places(&real_home, uid) {
            match Self::bind_at(&real_home, &dir, &sock, uid) {
                Err(err) if err.kind() != io::ErrorKind::AddrInUse => {
                    fs::remove_dir(&dir).ok();
                    refused.get_or_insert(err);
                }
                settled => return settled,
            }
        }
        Err(refused.unwrap_or_else(|| io::ErrorKind::NotFound.into()))
    }

    fn bind_at(home: &Path, dir: &Path, sock: &Path, uid: u32) -> io::Result<Listener> {
        let home = (home.to_owned(), file_id(&fs::metadata(home)?));
        prepare_private_dir(dir, uid)?;
        let lock_file = lock_path(sock);
        let lock = acquire_lock(&lock_file, uid)?;
        let (inner, id, watch) = listen_at(dir, sock, uid).inspect_err(|err| {
            if err.kind() != io::ErrorKind::AddrInUse && holds(&lock, &lock_file) {
                fs::remove_file(&lock_file).ok();
            }
        })?;
        Ok(Listener { inner, stopped: None, home, dir: dir.to_owned(), sock: sock.to_owned(), id, uid, lock, watch })
    }

    pub fn stop_with(&mut self, stop: Arc<AtomicBool>) -> io::Result<()> {
        self.stopped = Some(stop);
        self.inner.set_nonblocking(true)
    }

    pub fn accept(&mut self) -> io::Result<Stream> {
        let stream = loop {
            if self.stopped.as_ref().is_some_and(|stop| stop.load(Ordering::Acquire)) {
                return Err(io::ErrorKind::ConnectionAborted.into());
            }
            match self.inner.accept() {
                Ok((stream, _)) => break stream,
                Err(err) if err.kind() == io::ErrorKind::WouldBlock => self.wait()?,
                Err(err) => return Err(err),
            }
        };
        if !uid_matches(peer_uid(stream.as_raw_fd()), self.uid) {
            return Err(io::Error::new(io::ErrorKind::PermissionDenied, "relay client belongs to another user"));
        }
        Ok(Stream::new(limited(stream)))
    }

    fn wait(&mut self) -> io::Result<()> {
        if !self.is_whole() {
            sleep(SETTLE);
            if !self.is_whole() && self.may_put_back() {
                self.put_back().ok();
            }
        }
        let limit = if self.stopped.is_some() {
            Some(SETTLE)
        } else {
            (!self.is_whole()).then_some(LOOK_AGAIN)
        };
        if self.watch.as_ref().is_some_and(|watch| watch.wait(limit).is_ok()) {
            return Ok(());
        }
        self.watch = None;
        if self.stopped.is_some() {
            self.inner.set_nonblocking(true)?;
            std::thread::park_timeout(SETTLE);
            return Ok(());
        }
        self.inner.set_nonblocking(false)
    }

    fn is_whole(&self) -> bool {
        is_at(&self.sock, self.id) && holds(&self.lock, &lock_path(&self.sock))
    }

    fn may_put_back(&self) -> bool {
        let (home, id) = &self.home;
        is_at(home, *id) && (self.dir.exists() || !self.dir.starts_with(home))
    }

    fn put_back(&mut self) -> io::Result<()> {
        prepare_private_dir(&self.dir, self.uid)?;
        let lock_file = lock_path(&self.sock);
        if !holds(&self.lock, &lock_file) {
            self.lock = acquire_lock(&lock_file, self.uid)?;
        }
        if !is_at(&self.sock, self.id) {
            (self.inner, self.id, self.watch) = listen_at(&self.dir, &self.sock, self.uid)?;
        }
        Ok(())
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        if let Ok(meta) = fs::symlink_metadata(&self.sock)
            && meta.file_type().is_socket()
            && file_id(&meta) == self.id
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
    let mut met = Connect::Nobody;
    for (dir, sock) in socket_places(&real_home, uid) {
        if never_holds_the_app(&dir, uid) {
            continue;
        }
        match connect_at(&dir, &sock, endpoint, uid) {
            Connect::Nobody => {}
            Connect::Stranger => met = Connect::Stranger,
            open @ Connect::Open(_) => return open,
        }
    }
    met
}

fn connect_at(dir: &Path, sock: &Path, endpoint: &Endpoint, uid: u32) -> Connect {
    let until = Instant::now() + BUSY_FOR;
    let may_wait = || Instant::now() < until && listener_holds_lock(sock);
    loop {
        match verify_client_target(dir, sock, uid) {
            Ok(()) => {}
            Err(Connect::Nobody) if may_wait() => {
                sleep(RETRY_PAUSE);
                continue;
            }
            Err(early) => return early,
        }
        match UnixStream::connect(sock) {
            Ok(stream) => {
                if !trusted(&stream, endpoint, uid) {
                    return Connect::Stranger;
                }
                return Connect::Open(Stream::new(limited(stream)));
            }
            Err(err) if matches!(err.kind(), io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused) => {
                if !may_wait() {
                    return Connect::Nobody;
                }
                sleep(RETRY_PAUSE);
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

pub(crate) fn current_uid() -> u32 {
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

fn socket_places_with(real_home: &Path, uid: u32, user_temp: Option<&Path>) -> Vec<(PathBuf, PathBuf)> {
    let key = Endpoint::new(real_home).key(&uid.to_string());
    let beside = |dir: PathBuf, name: &str| {
        let sock = dir.join(name);
        (dir, sock)
    };
    let fits = |place: &(PathBuf, PathBuf)| place.1.as_os_str().as_bytes().len() <= SUN_PATH_LIMIT;
    let at_home = beside(real_home.join("relay"), "s");
    let in_temp = user_temp.map(|temp| beside(temp.join("fuyu-r"), &key));
    let places: Vec<_> = [Some(at_home), in_temp].into_iter().flatten().filter(fits).collect();
    if places.is_empty() { vec![beside(PathBuf::from(format!("/private/tmp/fuyu-r-{uid}")), &key)] } else { places }
}

fn socket_places(real_home: &Path, uid: u32) -> Vec<(PathBuf, PathBuf)> {
    socket_places_with(real_home, uid, darwin_user_temp_dir().as_deref())
}

fn lock_path(sock: &Path) -> PathBuf {
    let mut raw = sock.as_os_str().to_os_string();
    raw.push(".lock");
    PathBuf::from(raw)
}

fn file_id(meta: &Metadata) -> FileId {
    (meta.dev(), meta.ino())
}

fn is_at(path: &Path, id: FileId) -> bool {
    fs::symlink_metadata(path).is_ok_and(|meta| file_id(&meta) == id)
}

fn holds(lock: &File, path: &Path) -> bool {
    lock.metadata().is_ok_and(|held| is_at(path, file_id(&held)))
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
    let since = Instant::now();
    loop {
        if unsafe { flock(file.as_raw_fd(), LOCK_EX | LOCK_NB) } == 0 {
            return Ok(file);
        }
        let err = io::Error::last_os_error();
        match err.raw_os_error() {
            Some(EINTR) => continue,
            Some(EAGAIN) if since.elapsed() < LOCK_LINGERS => sleep(LOCK_RETRY),
            Some(EAGAIN) => {
                return Err(io::Error::new(io::ErrorKind::AddrInUse, "relay socket is already in use"));
            }
            _ => return Err(err),
        }
    }
}

fn listener_holds_lock(sock: &Path) -> bool {
    let Ok(file) = OpenOptions::new().read(true).custom_flags(O_NOFOLLOW).open(lock_path(sock)) else {
        return false;
    };
    let mut held = Flock { start: 0, length: 0, pid: 0, kind: F_RDLCK, whence: 0 };
    let asked = unsafe { fcntl(file.as_raw_fd(), F_GETLK, &raw mut held) };
    asked == 0 && held.kind != F_UNLCK
}

fn listen_at(dir: &Path, sock: &Path, uid: u32) -> io::Result<(UnixListener, FileId, Option<Watch>)> {
    let inner = bind_socket(sock, uid)?;
    let id = file_id(&fs::symlink_metadata(sock)?);
    let watch = Watch::open(inner.as_raw_fd(), dir);
    inner.set_nonblocking(watch.is_some())?;
    Ok((inner, id, watch))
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

fn never_holds_the_app(dir: &Path, uid: u32) -> bool {
    fs::symlink_metadata(dir).is_ok_and(|meta| !meta.file_type().is_dir() || meta.uid() != uid)
}

fn verify_client_target(dir: &Path, sock: &Path, uid: u32) -> Result<(), Connect> {
    let dir_meta = match fs::symlink_metadata(dir) {
        Ok(meta) => meta,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Err(Connect::Nobody),
        Err(_) => return Err(Connect::Stranger),
    };
    if !dir_meta.file_type().is_dir() || dir_meta.uid() != uid {
        return Err(Connect::Stranger);
    }
    let sock_meta = match fs::symlink_metadata(sock) {
        Ok(meta) => meta,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Err(Connect::Nobody),
        Err(_) => return Err(Connect::Stranger),
    };
    if (dir_meta.mode() & 0o077) != 0 || !sock_meta.file_type().is_socket() || sock_meta.uid() != uid {
        return Err(Connect::Stranger);
    }
    Ok(())
}

fn limited(stream: UnixStream) -> UnixStream {
    let one: c_int = 1;
    let size = size_of::<c_int>() as c_uint;
    unsafe { setsockopt(stream.as_raw_fd(), SOL_SOCKET, SO_NOSIGPIPE, (&raw const one).cast::<c_void>(), size) };
    stream.set_nonblocking(false).ok();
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
    file_id(&first) == file_id(&second)
}

#[derive(Default)]
struct App {
    process: Option<(u32, u64)>,
    program: Option<PathBuf>,
}

fn trusted_peer(recorded: &App, peer: Option<u32>, uid: u32, met: &App) -> bool {
    if !uid_matches(peer, uid) {
        return false;
    }
    if recorded.process.is_some() && recorded.process == met.process {
        return true;
    }
    let (Some(expected), Some(actual)) = (&recorded.program, &met.program) else {
        return false;
    };
    same_file(actual, expected)
}

fn trusted(stream: &UnixStream, endpoint: &Endpoint, uid: u32) -> bool {
    let fd = stream.as_raw_fd();
    let pid = peer_pid(fd);
    let recorded = App { process: endpoint.process(), program: endpoint.program() };
    let met = App { process: pid.and_then(running), program: pid.and_then(program_of).map(PathBuf::from) };
    trusted_peer(&recorded, peer_uid(fd), uid, &met)
}

pub(crate) fn running(pid: u32) -> Option<(u32, u64)> {
    Some((pid, about(pid)?.started))
}

fn about(pid: u32) -> Option<About> {
    const SIZE: usize = 648;
    const STARTED: usize = 0;
    const NAME: usize = 243;
    const NAME_LENGTH: usize = 17;
    const PARENT: usize = 560;
    let pid = c_int::try_from(pid).ok().filter(|pid| *pid > 0)?;
    let mut name = [CTL_KERN, KERN_PROC, KERN_PROC_PID, pid];
    let mut record = [0u8; SIZE];
    let mut size = SIZE;
    let status = unsafe { sysctl(name.as_mut_ptr(), 4, record.as_mut_ptr().cast::<c_void>(), &raw mut size, null_mut(), 0) };
    if status != 0 || size != SIZE {
        return None;
    }
    let seconds = u64::from_ne_bytes(*record[STARTED..].first_chunk()?);
    let micros = u32::from_ne_bytes(*record[STARTED + 8..].first_chunk()?);
    let name = record[NAME..NAME + NAME_LENGTH].split(|letter| *letter == 0).next()?;
    Some(About {
        parent: u32::from_ne_bytes(*record[PARENT..].first_chunk()?),
        started: seconds.saturating_mul(1_000_000).saturating_add(u64::from(micros)),
        name: String::from_utf8_lossy(name).into_owned(),
    })
}

fn program_of(pid: u32) -> Option<String> {
    let pid = c_int::try_from(pid).ok().filter(|pid| *pid > 0)?;
    let mut buffer = vec![0u8; PROC_PIDPATHINFO_MAXSIZE];
    let length = unsafe { proc_pidpath(pid, buffer.as_mut_ptr().cast::<c_void>(), buffer.len() as u32) };
    let length = usize::try_from(length).ok().filter(|length| *length > 0)?;
    buffer.truncate(length);
    String::from_utf8(buffer).ok()
}

fn file_name(path: &str) -> Option<String> {
    Some(Path::new(path).file_name()?.to_string_lossy().into_owned())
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
        let Some(above) = about(current).map(|current| current.parent) else { break };
        let parent = if above == LAUNCHD { responsible_parent(current).unwrap_or(LAUNCHD) } else { above };
        if parent <= LAUNCHD || parent == current || chain.iter().any(|seen| seen.pid == parent) {
            break;
        }
        let Some(about) = about(parent) else { break };
        let name = program_of(parent).as_deref().and_then(file_name).unwrap_or(about.name);
        chain.push(Ancestor { pid: parent, name, started: Some(about.started) });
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

/// The path in short names; `None` on macOS.
pub fn short_path(_path: &Path) -> Option<String> {
    None
}

#[cfg(test)]
#[path = "mac/tests.rs"]
mod tests;
