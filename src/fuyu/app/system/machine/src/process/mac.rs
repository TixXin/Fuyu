use std::{
    collections::BTreeMap,
    ffi::{CStr, OsStr, OsString, c_char, c_int, c_void},
    os::unix::process::CommandExt,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{Mutex, PoisonError, atomic::AtomicBool},
    time::{Duration, Instant},
};

use app_system_base::{Error, Result};
use fuyu_system_machine::process::{Entry, Info, Run, Watch};

use super::{run, which::Search};

const MAX_PIDS: usize = 16_384;
const DEFAULT_ARGUMENTS: usize = 262_144;
const MAX_ARGUMENT_BYTES: usize = 1024 * 1024;
const MAX_ARGUMENTS: usize = 4096;
const SHELL_TIME_MS: u64 = 8_000;
const MARK: &str = "__FUYU_ENV__";
const USUAL_FOLDERS: [&str; 2] = ["/opt/homebrew/bin", "/usr/local/bin"];

pub(super) use std::os::fd::AsRawFd as PipeHandle;

pub(super) fn readable(pipe: &impl PipeHandle) -> std::io::Result<bool> {
    let mut fd = libc::pollfd { fd: pipe.as_raw_fd(), events: libc::POLLIN, revents: 0 };
    match unsafe { libc::poll(&mut fd, 1, 0) } {
        -1 => Err(std::io::Error::last_os_error()),
        count => Ok(count > 0),
    }
}

pub(super) fn prepare(command: &mut Command) {
    command.process_group(0);
}

struct Guarded {
    group: c_int,
    watchdog: Option<Child>,
    family: BTreeMap<u32, u64>,
    next: Instant,
}

pub(super) struct Tree(Mutex<Option<Guarded>>);

impl Tree {
    pub(super) fn adopt(child: &Child) -> Result<Self> {
        let group = c_int::try_from(child.id()).map_err(|error| Error::failed(error.to_string()))?;
        let watchdog = spawn_watchdog(group)?;
        Ok(Self(Mutex::new(Some(Guarded {
            group,
            watchdog: Some(watchdog),
            family: about(child.id())
                .map(|info| (child.id(), started(&info)))
                .into_iter()
                .collect(),
            next: Instant::now(),
        }))))
    }

    pub(super) fn track(&self) {
        let mut guarded = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(guarded) = guarded.as_mut()
            && Instant::now() >= guarded.next
        {
            guarded.track();
        }
    }

    pub(super) fn wait(&self, child: &mut Child) -> std::io::Result<std::process::ExitStatus> {
        loop {
            self.track();
            if let Some(status) = child.try_wait()? {
                return Ok(status);
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    pub(super) fn ask(&self) {
        let mut guarded = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(guarded) = guarded.as_mut() {
            guarded.signal(libc::SIGTERM);
        }
    }

    pub(super) fn kill(&self) {
        let Some(mut guarded) = self.0.lock().unwrap_or_else(PoisonError::into_inner).take() else {
            return;
        };
        guarded.signal(libc::SIGKILL);
        let until = Instant::now() + Duration::from_millis(250);
        while Instant::now() < until && guarded.survivors() {
            std::thread::sleep(Duration::from_millis(10));
            guarded.signal_children(libc::SIGKILL);
        }
        if let Some(mut watchdog) = guarded.watchdog.take() {
            let keepalive = watchdog.stdin.take();
            let _ = watchdog.kill();
            let _ = watchdog.wait();
            drop(keepalive);
        }
    }
}

unsafe extern "C" {
    fn proc_listchildpids(parent: c_int, buffer: *mut c_void, size: c_int) -> c_int;
}

impl Guarded {
    fn track(&mut self) {
        self.family.retain(|pid, birth| poll_alive(*pid, Some(*birth)));
        let mut visit: Vec<_> = self.family.keys().copied().collect();
        let mut children = [0u32; 1024];
        while let Some(parent) = visit.pop() {
            if self.family.len() >= MAX_PIDS {
                break;
            }
            children.fill(0);
            let count = unsafe {
                proc_listchildpids(
                    parent as c_int,
                    children.as_mut_ptr().cast(),
                    std::mem::size_of_val(&children) as c_int,
                )
            };
            if count <= 0 || !poll_alive(parent, Some(self.family[&parent])) {
                continue;
            }
            for &pid in children.iter().take_while(|pid| **pid != 0) {
                if self.family.contains_key(&pid) {
                    continue;
                }
                if let Some(info) = about(pid)
                    && info.pbi_ppid == parent
                    && info.pbi_status != libc::SZOMB
                {
                    self.family.insert(pid, started(&info));
                    visit.push(pid);
                }
            }
        }
        self.next = Instant::now() + Duration::from_millis(50);
    }

    fn signal(&mut self, signal: c_int) {
        self.track();
        if self.group > 0 {
            unsafe { libc::killpg(self.group, signal) };
        }
        self.signal_children(signal);
    }

    fn signal_children(&self, signal: c_int) {
        for (&pid, &birth) in &self.family {
            let group = unsafe { libc::getpgid(pid as c_int) };
            if pid != self.group as u32 && group > 0 && group != self.group
                && poll_alive(pid, Some(birth))
            {
                unsafe { libc::kill(pid as c_int, signal) };
            }
        }
    }

    fn survivors(&self) -> bool {
        self.family.iter().any(|(&pid, &birth)| poll_alive(pid, Some(birth)))
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        self.kill();
    }
}

fn spawn_watchdog(group: c_int) -> Result<Child> {
    Command::new("/bin/sh")
        .args(["-c", &format!("read _ || kill -9 -{group} 2>/dev/null")])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
        .map_err(|error| Error::failed(error.to_string()))
}

fn about(pid: u32) -> Option<libc::proc_bsdinfo> {
    let pid = c_int::try_from(pid).ok().filter(|pid| *pid > 0)?;
    let mut info: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
    let size = c_int::try_from(size_of::<libc::proc_bsdinfo>()).ok()?;
    let written = unsafe {
        libc::proc_pidinfo(
            pid,
            libc::PROC_PIDTBSDINFO,
            0,
            (&raw mut info).cast::<c_void>(),
            size,
        )
    };
    (written == size).then_some(info).or_else(|| about_any(pid))
}

fn about_any(pid: c_int) -> Option<libc::proc_bsdinfo> {
    const SIZE: usize = 648;
    const STARTED: usize = 0;
    const STATUS: usize = 36;
    const NAME: usize = 243;
    const NAME_LENGTH: usize = 15;
    const OWNER: usize = 420;
    const PARENT: usize = 560;
    const TERMINAL: usize = 572;
    let mut name = [libc::CTL_KERN, libc::KERN_PROC, libc::KERN_PROC_PID, pid];
    let mut record = [0u8; SIZE];
    let mut size: libc::size_t = SIZE;
    let status = unsafe {
        libc::sysctl(
            name.as_mut_ptr(),
            4,
            record.as_mut_ptr().cast::<c_void>(),
            &mut size,
            std::ptr::null_mut(),
            0,
        )
    };
    if status != 0 || size != SIZE {
        return None;
    }
    let number = |at: usize| record[at..].first_chunk().map(|bytes| u32::from_ne_bytes(*bytes));
    let mut info: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
    info.pbi_pid = pid.unsigned_abs();
    info.pbi_ppid = number(PARENT)?;
    info.pbi_uid = number(OWNER)?;
    info.pbi_status = u32::from(record[STATUS]);
    info.e_tdev = number(TERMINAL)?;
    info.pbi_start_tvsec = u64::from_ne_bytes(*record[STARTED..].first_chunk()?);
    info.pbi_start_tvusec = u64::from(number(STARTED + 8)?);
    for (into, letter) in info.pbi_comm.iter_mut().zip(&record[NAME..NAME + NAME_LENGTH]) {
        *into = *letter as _;
    }
    Some(info)
}

fn path_of(pid: u32) -> Option<String> {
    let pid = c_int::try_from(pid).ok().filter(|pid| *pid > 0)?;
    let mut buffer = vec![0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
    let length = unsafe {
        libc::proc_pidpath(
            pid,
            buffer.as_mut_ptr().cast::<c_void>(),
            buffer.len() as u32,
        )
    };
    let length = usize::try_from(length).ok().filter(|length| *length > 0)?;
    buffer.truncate(length);
    String::from_utf8(buffer).ok()
}

fn name_of(info: &libc::proc_bsdinfo, path: Option<&str>) -> String {
    let file = path
        .and_then(|path| Path::new(path).file_name())
        .map(|name| name.to_string_lossy().into_owned());
    file.unwrap_or_else(|| {
        let letters = info.pbi_comm.iter().take_while(|letter| **letter != 0);
        let bytes: Vec<u8> = letters.map(|letter| *letter as u8).collect();
        String::from_utf8_lossy(&bytes).into_owned()
    })
}

pub(super) fn entries() -> Result<Vec<Entry>> {
    let mut pids = vec![0 as c_int; MAX_PIDS];
    let bytes = c_int::try_from(pids.len() * size_of::<c_int>()).unwrap_or(c_int::MAX);
    let count = unsafe { libc::proc_listallpids(pids.as_mut_ptr().cast::<c_void>(), bytes) };
    let count = usize::try_from(count).map_err(|_| Error::failed("cannot list processes"))?;
    pids.truncate(count);
    let all = pids.into_iter().filter_map(|pid| {
        let pid = u32::try_from(pid).ok().filter(|pid| *pid > 0)?;
        let info = about(pid).filter(|info| info.pbi_status != libc::SZOMB)?;
        Some(Entry {
            pid,
            parent: info.pbi_ppid,
            name: name_of(&info, path_of(pid).as_deref()),
        })
    });
    Ok(all.collect())
}

fn started(info: &libc::proc_bsdinfo) -> u64 {
    info.pbi_start_tvsec
        .saturating_mul(1_000_000)
        .saturating_add(info.pbi_start_tvusec)
}

pub(super) fn details(pid: u32) -> Result<Info> {
    let info = about(pid)
        .filter(|info| info.pbi_status != libc::SZOMB)
        .ok_or_else(|| Error::not_found("the process is not running"))?;
    let path = path_of(pid);
    let (args, env) = arguments(pid).unwrap_or_default();
    Ok(Info {
        pid,
        parent: info.pbi_ppid,
        name: name_of(&info, path.as_deref()),
        path,
        args,
        env,
        tty: terminal(info.e_tdev),
        started: Some(started(&info)),
    })
}

unsafe extern "C" {
    fn devname_r(
        dev: libc::dev_t,
        kind: libc::mode_t,
        buf: *mut c_char,
        len: c_int,
    ) -> *mut c_char;
}

fn terminal(device: u32) -> Option<String> {
    if device == 0 || device == u32::MAX {
        return None;
    }
    let mut buffer = [0 as c_char; 128];
    let name = unsafe {
        devname_r(
            device as libc::dev_t,
            libc::S_IFCHR,
            buffer.as_mut_ptr(),
            buffer.len() as c_int,
        )
    };
    if name.is_null() {
        return None;
    }
    let name = unsafe { CStr::from_ptr(name) }.to_str().ok()?;
    Some(format!("/dev/{name}"))
}

fn arg_max() -> usize {
    let mut name = [libc::CTL_KERN, libc::KERN_ARGMAX];
    let mut value: c_int = 0;
    let mut size: libc::size_t = size_of::<c_int>();
    let read = unsafe {
        libc::sysctl(
            name.as_mut_ptr(),
            2,
            (&raw mut value).cast::<c_void>(),
            &mut size,
            std::ptr::null_mut(),
            0,
        )
    };
    if read == 0 && value > 0 {
        usize::try_from(value)
            .unwrap_or(DEFAULT_ARGUMENTS)
            .clamp(4096, MAX_ARGUMENT_BYTES)
    } else {
        DEFAULT_ARGUMENTS
    }
}

fn arguments(pid: u32) -> Option<(Vec<String>, BTreeMap<String, String>)> {
    let pid = c_int::try_from(pid).ok().filter(|pid| *pid > 0)?;
    let mut name = [libc::CTL_KERN, libc::KERN_PROCARGS2, pid];
    let mut buffer = vec![0u8; arg_max()];
    let mut size: libc::size_t = buffer.len();
    let read = unsafe {
        libc::sysctl(
            name.as_mut_ptr(),
            3,
            buffer.as_mut_ptr().cast::<c_void>(),
            &mut size,
            std::ptr::null_mut(),
            0,
        )
    };
    if read != 0 || size > buffer.len() {
        return None;
    }
    buffer.truncate(size);
    split_arguments(&buffer)
}

fn split_arguments(bytes: &[u8]) -> Option<(Vec<String>, BTreeMap<String, String>)> {
    let count: [u8; 4] = bytes.get(..4)?.try_into().ok()?;
    let total = usize::try_from(c_int::from_ne_bytes(count)).ok()?;
    let mut at = 4 + bytes.get(4..)?.iter().position(|byte| *byte == 0)?;
    while bytes.get(at) == Some(&0) {
        at += 1;
    }
    if at >= bytes.len() {
        return Some((Vec::new(), BTreeMap::new()));
    }
    let mut strings = bytes
        .get(at..)?
        .split(|byte| *byte == 0)
        .map(|text| String::from_utf8_lossy(text).into_owned());
    let kept = total.min(MAX_ARGUMENTS);
    let args: Vec<String> = strings.by_ref().take(kept).collect();
    let skipped = total.saturating_sub(args.len());
    let env = strings
        .skip(skipped)
        .take_while(|entry| !entry.is_empty())
        .filter_map(|entry| {
            let (name, value) = entry.split_once('=')?;
            (!name.is_empty()).then(|| (name.to_owned(), value.to_owned()))
        })
        .collect();
    Some((args, env))
}

fn exit_code(fflags: u32, data: libc::intptr_t) -> Option<i32> {
    if fflags & libc::NOTE_EXITSTATUS == 0 {
        return None;
    }
    let status = c_int::try_from(data).ok()?;
    libc::WIFEXITED(status).then(|| libc::WEXITSTATUS(status))
}

enum WatchKind {
    Kqueue(c_int),
    Poll { pid: u32, started: Option<u64> },
}

pub(super) struct Alive(WatchKind);

impl Drop for Alive {
    fn drop(&mut self) {
        if let WatchKind::Kqueue(kq) = self.0 {
            unsafe { libc::close(kq) };
        }
    }
}

fn open_kqueue(pid: c_int) -> std::result::Result<c_int, c_int> {
    let kq = unsafe { libc::kqueue() };
    if kq < 0 {
        return Err(unsafe { *libc::__error() });
    }
    unsafe { libc::fcntl(kq, libc::F_SETFD, libc::FD_CLOEXEC) };
    let mut event: libc::kevent = unsafe { std::mem::zeroed() };
    event.ident = pid as libc::uintptr_t;
    event.filter = libc::EVFILT_PROC;
    event.flags = libc::EV_ADD | libc::EV_ONESHOT;
    event.fflags = libc::NOTE_EXIT | libc::NOTE_EXITSTATUS;
    let added = unsafe { libc::kevent(kq, &event, 1, std::ptr::null_mut(), 0, std::ptr::null()) };
    if added < 0 {
        let err = unsafe { *libc::__error() };
        unsafe { libc::close(kq) };
        return Err(err);
    }
    Ok(kq)
}

fn poll_alive(pid: u32, wanted_started: Option<u64>) -> bool {
    let Some(info) = about(pid) else {
        return false;
    };
    info.pbi_status != libc::SZOMB
        && wanted_started.is_none_or(|wanted| wanted == started(&info))
}

impl Alive {
    pub(super) fn open(watch: Watch) -> Result<Option<Self>> {
        let Ok(pid) = c_int::try_from(watch.pid) else {
            return Ok(None);
        };
        if pid <= 0 {
            return Ok(None);
        }
        match open_kqueue(pid) {
            Ok(kq) => {
                let alive = Self(WatchKind::Kqueue(kq));
                if let (Some(wanted), Some(info)) = (watch.started, about(watch.pid))
                    && wanted != started(&info)
                {
                    return Ok(None);
                }
                Ok(Some(alive))
            }
            Err(libc::ESRCH) => Ok(None),
            Err(_) => {
                let initial = watch
                    .started
                    .or_else(|| about(watch.pid).map(|info| started(&info)));
                if !poll_alive(watch.pid, initial) {
                    return Ok(None);
                }
                Ok(Some(Self(WatchKind::Poll {
                    pid: watch.pid,
                    started: initial,
                })))
            }
        }
    }

    pub(super) fn ended(&self) -> Option<Option<i32>> {
        match self.0 {
            WatchKind::Kqueue(kq) => {
                let mut out: libc::kevent = unsafe { std::mem::zeroed() };
                let zero = libc::timespec {
                    tv_sec: 0,
                    tv_nsec: 0,
                };
                let count = unsafe { libc::kevent(kq, std::ptr::null(), 0, &mut out, 1, &zero) };
                if count > 0 {
                    Some(exit_code(out.fflags, out.data))
                } else if count == 0 || unsafe { *libc::__error() } == libc::EINTR {
                    None
                } else {
                    Some(None)
                }
            }
            WatchKind::Poll { pid, started } => (!poll_alive(pid, started)).then_some(None),
        }
    }
}

pub(super) fn decode(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn fallback_folders(home: Option<&Path>) -> Vec<PathBuf> {
    let home = home.filter(|path| path.is_absolute());
    let mut folders = Vec::new();
    if let Some(home) = home {
        folders.push(home.join(".local/bin"));
    }
    folders.extend(USUAL_FOLDERS.iter().map(PathBuf::from));
    if let Some(home) = home {
        folders.push(home.join(".npm-global/bin"));
        folders.push(home.join(".bun/bin"));
    }
    folders
}

fn compose_path(own: &OsStr, login: Option<&str>, home: Option<&Path>) -> OsString {
    let mut folders: Vec<PathBuf> = std::env::split_paths(own).collect();
    let login = login.map(|path| std::env::split_paths(path).collect::<Vec<_>>());
    for folder in login.into_iter().flatten().chain(fallback_folders(home)) {
        if !folders.contains(&folder) {
            folders.push(folder);
        }
    }
    std::env::join_paths(folders).unwrap_or_else(|_| own.to_owned())
}

pub(super) fn search(path: Option<&str>, login: Option<&String>) -> Search {
    let own = std::env::var_os("PATH").unwrap_or_default();
    let path = path.map_or_else(
        || {
            let home = std::env::var_os("HOME").map(PathBuf::from);
            compose_path(&own, login.map(String::as_str), home.as_deref())
        },
        |path| OsStr::new(path).to_owned(),
    );
    Search::new(&path, Vec::new())
}

pub(super) fn login_env() -> Result<BTreeMap<String, String>> {
    let deadline = Instant::now() + Duration::from_millis(SHELL_TIME_MS);
    login_until(&AtomicBool::new(false), deadline)
}

pub(super) fn login_until(stop: &AtomicBool, deadline: Instant) -> Result<BTreeMap<String, String>> {
    run::check(stop, deadline)?;
    let shell = std::env::var("SHELL")
        .ok()
        .filter(|shell| shell.starts_with('/') && Path::new(shell).is_file())
        .unwrap_or_else(|| "/bin/zsh".into());
    let ask = Run {
        program: shell,
        args: vec![
            "-ilc".into(),
            format!("printf '{MARK}'; /usr/bin/env -0; printf '{MARK}'"),
        ],
        timeout_ms: Some(SHELL_TIME_MS),
        ..Run::default()
    };
    let search = search(None, None);
    let answer = run::execute(&ask, &search, stop, deadline.min(run::deadline(&ask)), |_| {})?;
    let env = between_marks(&answer.stdout);
    env.ok_or_else(|| Error::failed("the shell did not tell its environment"))
}

fn between_marks(output: &str) -> Option<BTreeMap<String, String>> {
    let (_, rest) = output.split_once(MARK)?;
    let (body, _) = rest.split_once(MARK)?;
    let env: BTreeMap<String, String> = body
        .split('\0')
        .filter_map(|entry| {
            let (name, value) = entry.split_once('=')?;
            Some((name.to_owned(), value.to_owned()))
        })
        .collect();
    (!env.is_empty()).then_some(env)
}

#[cfg(test)]
#[path = "mac/tests.rs"]
mod tests;
