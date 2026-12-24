use std::{
    collections::BTreeMap,
    ffi::{CStr, OsStr, c_int, c_void},
    os::unix::process::CommandExt,
    path::Path,
    process::{Child, Command},
    sync::atomic::AtomicBool,
};

use app_system_base::{Error, Result};
use fuyu_system_machine::process::{Entry, Info, Run, Watch};

use super::{run, which::Search};

const MAX_PIDS: usize = 16_384;
const ARGUMENT_BYTES: usize = 1024 * 1024;
const MAX_ARGUMENTS: usize = 4096;
const SHELL_TIME_MS: u64 = 8_000;
const MARK: &str = "__FUYU_ENV__";
const USUAL_FOLDERS: [&str; 2] = ["/opt/homebrew/bin", "/usr/local/bin"];

pub(super) fn prepare(command: &mut Command) {
    command.process_group(0);
}

pub(super) struct Tree(c_int);

impl Tree {
    pub(super) fn adopt(child: &Child) -> Result<Self> {
        c_int::try_from(child.id())
            .map(Self)
            .map_err(|error| Error::failed(error.to_string()))
    }

    pub(super) fn kill(&self) {
        if self.0 > 0 {
            unsafe { libc::killpg(self.0, libc::SIGKILL) };
        }
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        self.kill();
    }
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
    (written == size).then_some(info)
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

fn arguments(pid: u32) -> Option<(Vec<String>, BTreeMap<String, String>)> {
    let pid = c_int::try_from(pid).ok().filter(|pid| *pid > 0)?;
    let mut name = [libc::CTL_KERN, libc::KERN_PROCARGS2, pid];
    let mut buffer = vec![0u8; ARGUMENT_BYTES];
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

pub(super) struct Alive {
    pid: u32,
    started: Option<u64>,
}

impl Alive {
    pub(super) fn open(watch: Watch) -> Result<Option<Self>> {
        let started = watch
            .started
            .or_else(|| about(watch.pid).map(|info| started(&info)));
        let process = Self {
            pid: watch.pid,
            started,
        };
        Ok(process.ended().is_none().then_some(process))
    }

    pub(super) fn ended(&self) -> Option<Option<i32>> {
        let running = match about(self.pid) {
            Some(info) => {
                info.pbi_status != libc::SZOMB
                    && self.started.is_none_or(|wanted| wanted == started(&info))
            }
            None => c_int::try_from(self.pid)
                .ok()
                .filter(|pid| *pid > 0)
                .is_some_and(|pid| unsafe {
                    libc::kill(pid, 0) == 0 || *libc::__error() == libc::EPERM
                }),
        };
        (!running).then_some(None)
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
        .filter(|shell| shell.starts_with('/'))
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
    use super::*;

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
}
