use std::{
    collections::BTreeMap,
    ffi::{CStr, OsStr, c_int, c_void},
    os::unix::process::CommandExt,
    path::Path,
    process::{Child, Command, Stdio},
    sync::{Mutex, PoisonError, atomic::AtomicBool},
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

pub(super) fn prepare(command: &mut Command) {
    command.process_group(0);
}

struct Guarded {
    group: c_int,
    watchdog: Option<Child>,
}

pub(super) struct Tree(Mutex<Option<Guarded>>);

impl Tree {
    pub(super) fn adopt(child: &Child) -> Result<Self> {
        let group = c_int::try_from(child.id()).map_err(|error| Error::failed(error.to_string()))?;
        let watchdog = spawn_watchdog(group)?;
        Ok(Self(Mutex::new(Some(Guarded {
            group,
            watchdog: Some(watchdog),
        }))))
    }

    pub(super) fn kill(&self) {
        let Some(mut guarded) = self.0.lock().unwrap_or_else(PoisonError::into_inner).take() else {
            return;
        };
        if guarded.group > 0 {
            unsafe { libc::killpg(guarded.group, libc::SIGKILL) };
        }
        if let Some(mut watchdog) = guarded.watchdog.take() {
            let keepalive = watchdog.stdin.take();
            let _ = watchdog.kill();
            let _ = watchdog.wait();
            drop(keepalive);
        }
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
        let info = about(pid)?;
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
    let info = about(pid).ok_or_else(|| Error::not_found("the process is not running"))?;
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

fn terminal(device: u32) -> Option<String> {
    if device == 0 || device == u32::MAX {
        return None;
    }
    let name = unsafe { libc::devname(device as libc::dev_t, libc::S_IFCHR) };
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
    let count = usize::try_from(c_int::from_ne_bytes(count))
        .ok()?
        .min(MAX_ARGUMENTS);
    let mut at = 4 + bytes.get(4..)?.iter().position(|byte| *byte == 0)?;
    while bytes.get(at) == Some(&0) {
        at += 1;
    }
    let mut strings = bytes
        .get(at..)?
        .split(|byte| *byte == 0)
        .map(|text| String::from_utf8_lossy(text).into_owned());
    let args = strings.by_ref().take(count).collect();
    let env = strings
        .take_while(|entry| !entry.is_empty())
        .filter_map(|entry| {
            let (name, value) = entry.split_once('=')?;
            Some((name.to_owned(), value.to_owned()))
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
    let Some(raw_pid) = c_int::try_from(pid).ok().filter(|pid| *pid > 0) else {
        return false;
    };
    let mut info: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
    let size = c_int::try_from(size_of::<libc::proc_bsdinfo>()).unwrap_or(0);
    let written = unsafe {
        libc::proc_pidinfo(
            raw_pid,
            libc::PROC_PIDTBSDINFO,
            0,
            (&raw mut info).cast::<c_void>(),
            size,
        )
    };
    if written == size {
        return info.pbi_status != libc::SZOMB
            && wanted_started.is_none_or(|wanted| wanted == started(&info));
    }
    let err = unsafe { *libc::__error() };
    if err == libc::ESRCH {
        return false;
    }
    unsafe { libc::kill(raw_pid, 0) == 0 || *libc::__error() == libc::EPERM }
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

pub(super) fn search(path: Option<&str>, login: Option<&String>) -> Search {
    let own = std::env::var_os("PATH").unwrap_or_default();
    let path = path.map_or_else(
        || {
            let mut folders: Vec<_> = std::env::split_paths(&own).collect();
            let login = login.map(|path| std::env::split_paths(path).collect::<Vec<_>>());
            let usual = USUAL_FOLDERS.map(Into::into).to_vec();
            for folder in login.into_iter().flatten().chain(usual) {
                if !folders.contains(&folder) {
                    folders.push(folder);
                }
            }
            std::env::join_paths(folders).unwrap_or_else(|_| own.clone())
        },
        |path| OsStr::new(path).to_owned(),
    );
    Search::new(&path, Vec::new())
}

pub(super) fn login_env() -> Result<BTreeMap<String, String>> {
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
    let answer = run::execute(&ask, &search, &AtomicBool::new(false), |_| {})?;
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
mod tests {
    use std::{
        io::{BufRead, BufReader},
        thread,
        time::{Duration, Instant},
    };

    use super::*;

    const WATCHDOG_HELPER: &str = "FUYU_MAC_WATCHDOG_HELPER";

    #[test]
    fn what_a_shell_prints_is_read_between_the_marks() {
        let printed = format!("hello\n{MARK}PATH=/a:/b\0X=1=2\0{MARK}bye");
        let env = between_marks(&printed).unwrap();
        assert_eq!(env["PATH"], "/a:/b");
        assert_eq!(env["X"], "1=2");
        assert_eq!(between_marks("nothing"), None);
    }

    #[test]
    fn a_process_block_holds_the_arguments_and_then_the_environment() {
        let mut block = 2i32.to_ne_bytes().to_vec();
        block.extend_from_slice(b"/bin/a b\0\0\0a b\0--x\0PATH=/bin\0\0junk=1\0");
        let (args, env) = split_arguments(&block).unwrap();
        assert_eq!(args, ["a b", "--x"]);
        assert_eq!(env.len(), 1);
        assert_eq!(env["PATH"], "/bin");
    }

    #[test]
    fn programs_of_the_system_are_known_as_well_as_our_own() {
        let launchd = details(1).unwrap();
        assert_eq!((launchd.parent, launchd.name.as_str()), (0, "launchd"));
        assert!(launchd.args.is_empty() && launchd.env.is_empty() && launchd.tty.is_none());
        assert!(entries().unwrap().iter().any(|one| one.pid == 1));
        let own = std::process::id() as c_int;
        let (usual, other) = (about(std::process::id()).unwrap(), about_any(own).unwrap());
        assert_eq!(started(&usual), started(&other));
        assert_eq!((usual.pbi_ppid, usual.pbi_uid, usual.e_tdev), (other.pbi_ppid, other.pbi_uid, other.e_tdev));
        assert_eq!((usual.pbi_status, usual.pbi_comm), (other.pbi_status, other.pbi_comm));
        assert!(about(999_999).is_none());
    }

    #[test]
    fn exit_status_decoding_handles_codes_signals_and_missing_flag() {
        assert_eq!(exit_code(libc::NOTE_EXIT, 7 << 8), None);
        assert_eq!(
            exit_code(libc::NOTE_EXIT | libc::NOTE_EXITSTATUS, 7 << 8),
            Some(7)
        );
        assert_eq!(
            exit_code(libc::NOTE_EXIT | libc::NOTE_EXITSTATUS, 0),
            Some(0)
        );
        assert_eq!(
            exit_code(libc::NOTE_EXIT | libc::NOTE_EXITSTATUS, libc::SIGKILL as _),
            None
        );
    }

    #[test]
    fn search_appends_login_and_usual_folders_without_duplicates() {
        let login = "/opt/homebrew/bin:/custom/bin".to_owned();
        let combined = search(None, Some(&login));
        let dirs: Vec<_> = std::env::split_paths(&combined.path).collect();
        assert!(dirs.iter().any(|d| d == Path::new("/opt/homebrew/bin")));
        assert!(dirs.iter().any(|d| d == Path::new("/usr/local/bin")));
        assert!(dirs.iter().any(|d| d == Path::new("/custom/bin")));
        let explicit = search(Some("/only/here"), Some(&login));
        assert_eq!(explicit.path, OsStr::new("/only/here"));
    }

    #[test]
    fn alive_detects_a_zombie_exit_with_its_code() {
        let mut child = Command::new("/bin/sh")
            .args(["-c", "sleep 0.1; exit 9"])
            .spawn()
            .unwrap();
        let pid = child.id();
        let alive = Alive::open(Watch { pid, started: None })
            .unwrap()
            .expect("alive");
        let start = Instant::now();
        let code = loop {
            if let Some(code) = alive.ended() {
                break code;
            }
            assert!(start.elapsed() < Duration::from_secs(5), "never saw exit");
            thread::sleep(Duration::from_millis(20));
        };
        assert_eq!(code, Some(9));
        assert!(
            Alive::open(Watch { pid, started: None })
                .unwrap()
                .is_none()
        );
        let _ = child.wait();
    }

    #[test]
    #[ignore = "started as a helper by parent_death_ends_child_and_grandchild"]
    fn watchdog_helper() {
        if std::env::var_os(WATCHDOG_HELPER).is_none() {
            return;
        }
        let mut command = Command::new("/bin/sh");
        command
            .args(["-c", "sleep 60 & echo $!; wait"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        prepare(&mut command);
        let mut child = command.spawn().unwrap();
        let _tree = Tree::adopt(&child).unwrap();
        let mut line = String::new();
        BufReader::new(child.stdout.take().unwrap())
            .read_line(&mut line)
            .unwrap();
        println!("{} {}", child.id(), line.trim());
        let _ = child.wait();
    }

    #[test]
    fn parent_death_ends_child_and_grandchild() {
        let mut parent = Command::new(std::env::current_exe().unwrap())
            .args([
                "process::system::tests::watchdog_helper",
                "--exact",
                "--ignored",
                "--nocapture",
            ])
            .env(WATCHDOG_HELPER, "1")
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let mut reader = BufReader::new(parent.stdout.take().unwrap());
        let (child_pid, grandchild_pid) = loop {
            let mut line = String::new();
            assert!(reader.read_line(&mut line).unwrap() > 0);
            let mut parts = line.split_whitespace();
            if let (Some(a), Some(b), None) = (parts.next(), parts.next(), parts.next())
                && let (Ok(a), Ok(b)) = (a.parse::<u32>(), b.parse::<u32>())
            {
                break (a, b);
            }
        };
        unsafe { libc::kill(parent.id() as c_int, libc::SIGKILL) };
        let _ = parent.wait();
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(5) {
            let child_gone = !poll_alive(child_pid, None);
            let grand_gone = !poll_alive(grandchild_pid, None);
            if child_gone && grand_gone {
                return;
            }
            thread::sleep(Duration::from_millis(20));
        }
        panic!("child {child_pid} or grandchild {grandchild_pid} survived parent death");
    }
}
