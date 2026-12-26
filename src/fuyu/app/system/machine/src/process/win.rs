use std::{
    collections::BTreeMap,
    ffi::{OsStr, c_void},
    os::windows::process::CommandExt,
    path::PathBuf,
    process::{Child, Command},
};

use app_system_base::{Error, OsResultExt, Result, path::to_slash};
use fuyu_system_machine::process::{Entry, Info, Watch};
use windows::{
    Wdk::System::Threading::{NtQueryInformationProcess, ProcessBasicInformation},
    Win32::{
        Foundation::{E_ACCESSDENIED, E_INVALIDARG, FILETIME, HANDLE, STILL_ACTIVE, WAIT_TIMEOUT},
        Globalization::{CP_OEMCP, MULTI_BYTE_TO_WIDE_CHAR_FLAGS, MultiByteToWideChar},
        System::{
            Diagnostics::{
                Debug::ReadProcessMemory,
                ToolHelp::{
                    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
                    TH32CS_SNAPPROCESS, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First,
                    Thread32Next,
                },
            },
            JobObjects::{
                AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
                JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
                SetInformationJobObject, TerminateJobObject,
            },
            Threading::{
                CREATE_NO_WINDOW, CREATE_SUSPENDED, GetExitCodeProcess, GetProcessTimes,
                OpenProcess, OpenThread, PROCESS_ACCESS_RIGHTS, PROCESS_NAME_WIN32,
                PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, PROCESS_VM_READ,
                QueryFullProcessImageNameW, ResumeThread, THREAD_SUSPEND_RESUME,
                WaitForSingleObject,
            },
        },
    },
    core::{Owned, PWSTR},
};

use super::which::Search;

const PATH_UNITS: usize = 32_768;
const PEB_PARAMETERS: usize = 0x20;
const COMMAND_LINE_LENGTH: usize = 0x70;
const COMMAND_LINE_BUFFER: usize = 0x78;
const ENVIRONMENT: usize = 0x80;
const ENVIRONMENT_SIZE: usize = 0x3F0;
const MAX_ENVIRONMENT_BYTES: usize = 1024 * 1024;
const RUNNABLE: [&str; 4] = [".com", ".exe", ".bat", ".cmd"];

pub(super) use std::os::windows::io::AsRawHandle as PipeHandle;

pub(super) fn readable(pipe: &impl PipeHandle) -> std::io::Result<bool> {
    use windows::Win32::System::Pipes::PeekNamedPipe;

    let mut bytes = 0;
    let handle = HANDLE(pipe.as_raw_handle());
    unsafe { PeekNamedPipe(handle, None, 0, None, Some(&mut bytes), None) }
        .map_err(|error| std::io::Error::from_raw_os_error(error.code().0 & 0xffff))?;
    Ok(bytes > 0)
}

pub(super) fn prepare(command: &mut Command) {
    command.creation_flags(CREATE_NO_WINDOW.0 | CREATE_SUSPENDED.0);
}

pub(super) struct Tree(Owned<HANDLE>);

unsafe impl Send for Tree {}
unsafe impl Sync for Tree {}

impl Tree {
    pub(super) fn adopt(child: &Child, allowed: &impl Fn() -> Result<()>) -> Result<Self> {
        let job = unsafe { Owned::new(CreateJobObjectW(None, None).os()?) };
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        unsafe {
            SetInformationJobObject(
                *job,
                JobObjectExtendedLimitInformation,
                (&raw const limits).cast(),
                size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            )
        }
        .os()?;
        unsafe { AssignProcessToJobObject(*job, HANDLE(child.as_raw_handle())) }.os()?;
        resume(child.id(), allowed)?;
        Ok(Self(job))
    }

    pub(super) fn kill(&self) {
        let _ = unsafe { TerminateJobObject(*self.0, 1) };
    }
}

fn resume(process: u32, allowed: &impl Fn() -> Result<()>) -> Result<()> {
    let snapshot = unsafe { Owned::new(CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0).os()?) };
    let mut entry = THREADENTRY32 {
        dwSize: size_of::<THREADENTRY32>() as u32,
        ..Default::default()
    };
    let mut resumed = 0;
    let mut more = unsafe { Thread32First(*snapshot, &mut entry) }.is_ok();
    while more {
        if entry.th32OwnerProcessID == process
            && let Ok(thread) =
                unsafe { OpenThread(THREAD_SUSPEND_RESUME, false, entry.th32ThreadID) }
        {
            let thread = unsafe { Owned::new(thread) };
            allowed()?;
            if unsafe { ResumeThread(*thread) } != u32::MAX {
                resumed += 1;
            }
        }
        more = unsafe { Thread32Next(*snapshot, &mut entry) }.is_ok();
    }
    if resumed == 0 {
        return Err(Error::failed("the program could not be started"));
    }
    Ok(())
}

pub(super) fn entries() -> Result<Vec<Entry>> {
    let snapshot = unsafe { Owned::new(CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).os()?) };
    let mut entry = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let mut all = Vec::new();
    let mut more = unsafe { Process32FirstW(*snapshot, &mut entry) }.is_ok();
    while more {
        if entry.th32ProcessID != 0 {
            let name = &entry.szExeFile;
            let end = name
                .iter()
                .position(|unit| *unit == 0)
                .unwrap_or(name.len());
            all.push(Entry {
                pid: entry.th32ProcessID,
                parent: entry.th32ParentProcessID,
                name: String::from_utf16_lossy(&name[..end]),
            });
        }
        more = unsafe { Process32NextW(*snapshot, &mut entry) }.is_ok();
    }
    Ok(all)
}

fn open(access: PROCESS_ACCESS_RIGHTS, pid: u32) -> windows::core::Result<Owned<HANDLE>> {
    unsafe { OpenProcess(access, false, pid).map(|handle| Owned::new(handle)) }
}

pub(super) fn details(pid: u32) -> Result<Info> {
    let entry = entries()?
        .into_iter()
        .find(|entry| entry.pid == pid)
        .ok_or_else(|| Error::not_found("the process is not running"))?;
    let limited = open(PROCESS_QUERY_LIMITED_INFORMATION, pid).ok();
    let path = limited.as_ref().and_then(|process| image_path(**process));
    let started = limited.as_ref().and_then(|process| started(**process));
    let (args, env) = parameters(pid).unwrap_or_default();
    Ok(Info {
        pid,
        parent: entry.parent,
        name: entry.name,
        path: path.map(|path| to_slash(&PathBuf::from(path))),
        args,
        env,
        tty: None,
        started,
    })
}

pub(crate) fn path_of_process(pid: u32) -> Option<String> {
    let process = open(PROCESS_QUERY_LIMITED_INFORMATION, pid).ok()?;
    image_path(*process).map(|path| to_slash(&PathBuf::from(path)))
}

fn image_path(process: HANDLE) -> Option<String> {
    let mut path = vec![0u16; PATH_UNITS];
    let mut length = path.len() as u32;
    unsafe {
        QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(path.as_mut_ptr()),
            &mut length,
        )
    }
    .ok()?;
    Some(String::from_utf16_lossy(&path[..length as usize]))
}

fn started(process: HANDLE) -> Option<u64> {
    let mut created = FILETIME::default();
    let (mut exited, mut kernel, mut user) = (created, created, created);
    unsafe { GetProcessTimes(process, &mut created, &mut exited, &mut kernel, &mut user) }.ok()?;
    Some((u64::from(created.dwHighDateTime) << 32) | u64::from(created.dwLowDateTime))
}

#[repr(C)]
#[derive(Default)]
struct BasicInformation {
    exit_status: i32,
    peb: usize,
    affinity_mask: usize,
    base_priority: i32,
    process: usize,
    parent: usize,
}

fn parameters(pid: u32) -> Option<(Vec<String>, BTreeMap<String, String>)> {
    if cfg!(not(target_pointer_width = "64")) {
        return None;
    }
    let process = open(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ, pid).ok()?;
    let mut info = BasicInformation::default();
    let status = unsafe {
        NtQueryInformationProcess(
            *process,
            ProcessBasicInformation,
            (&raw mut info).cast::<c_void>(),
            size_of::<BasicInformation>() as u32,
            std::ptr::null_mut(),
        )
    };
    if status.is_err() || info.peb == 0 {
        return None;
    }
    let block = word(*process, info.peb + PEB_PARAMETERS).filter(|block| *block != 0)?;
    Some((
        arguments(*process, block).unwrap_or_default(),
        environment(*process, block).unwrap_or_default(),
    ))
}

fn arguments(process: HANDLE, block: usize) -> Option<Vec<String>> {
    let bytes = (word(process, block + COMMAND_LINE_LENGTH)? & 0xFFFF).min(0xFFFE);
    let buffer = word(process, block + COMMAND_LINE_BUFFER)?;
    let units = units(process, buffer, bytes)?;
    Some(split_command_line(&String::from_utf16_lossy(&units)))
}

fn environment(process: HANDLE, block: usize) -> Option<BTreeMap<String, String>> {
    let buffer = word(process, block + ENVIRONMENT)?;
    let bytes = word(process, block + ENVIRONMENT_SIZE)?;
    if bytes > MAX_ENVIRONMENT_BYTES {
        return None;
    }
    Some(variables(&units(process, buffer, bytes)?))
}

fn variables(block: &[u16]) -> BTreeMap<String, String> {
    block
        .split(|unit| *unit == 0)
        .take_while(|entry| !entry.is_empty())
        .map(String::from_utf16_lossy)
        .filter_map(|entry| {
            let split = entry.get(1..)?.find('=')? + 1;
            let (name, value) = entry.split_at(split);
            (!name.starts_with('=')).then(|| (name.to_owned(), value[1..].to_owned()))
        })
        .collect()
}

pub(super) fn split_command_line(line: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    let mut started = false;
    let mut backslashes = 0usize;
    for letter in line.chars() {
        match letter {
            '\\' => {
                started = true;
                backslashes += 1;
            }
            '"' => {
                started = true;
                current.extend(std::iter::repeat_n('\\', backslashes / 2));
                if backslashes.is_multiple_of(2) {
                    quoted = !quoted;
                } else {
                    current.push('"');
                }
                backslashes = 0;
            }
            letter => {
                current.extend(std::iter::repeat_n('\\', backslashes));
                backslashes = 0;
                if letter.is_whitespace() && !quoted {
                    if started {
                        args.push(std::mem::take(&mut current));
                        started = false;
                    }
                } else {
                    started = true;
                    current.push(letter);
                }
            }
        }
    }
    current.extend(std::iter::repeat_n('\\', backslashes));
    if started {
        args.push(current);
    }
    args
}

fn word(process: HANDLE, address: usize) -> Option<usize> {
    let mut value = 0usize;
    read(
        process,
        address,
        (&raw mut value).cast(),
        size_of::<usize>(),
    )?;
    Some(value)
}

fn units(process: HANDLE, address: usize, bytes: usize) -> Option<Vec<u16>> {
    if address == 0 || bytes < 2 {
        return None;
    }
    let mut units = vec![0u16; bytes / 2];
    read(process, address, units.as_mut_ptr().cast(), units.len() * 2)?;
    Some(units)
}

fn read(process: HANDLE, address: usize, into: *mut c_void, length: usize) -> Option<()> {
    let mut done = 0usize;
    unsafe {
        ReadProcessMemory(
            process,
            address as *const c_void,
            into,
            length,
            Some(&mut done),
        )
    }
    .ok()?;
    (done == length).then_some(())
}

pub(super) struct Alive {
    process: Owned<HANDLE>,
    waits: bool,
}

unsafe impl Send for Alive {}

impl Alive {
    pub(super) fn open(watch: Watch) -> Result<Option<Self>> {
        let both = PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE;
        let (process, waits) = match open(both, watch.pid) {
            Ok(process) => (process, true),
            Err(error) if error.code() == E_INVALIDARG => return Ok(None),
            Err(error) if error.code() == E_ACCESSDENIED => {
                match open(PROCESS_QUERY_LIMITED_INFORMATION, watch.pid) {
                    Ok(process) => (process, false),
                    Err(_) => return Err(Error::failed("Windows does not allow watching it")),
                }
            }
            Err(error) => return Err(app_system_base::os_error(error)),
        };
        let other = watch.started.is_some() && watch.started != started(*process);
        Ok((!other).then_some(Self { process, waits }))
    }

    pub(super) fn ended(&self) -> Option<Option<i32>> {
        if self.waits && unsafe { WaitForSingleObject(*self.process, 0) } == WAIT_TIMEOUT {
            return None;
        }
        let mut code = 0u32;
        let read = unsafe { GetExitCodeProcess(*self.process, &mut code) }.is_ok();
        if !self.waits && read && code == STILL_ACTIVE.0 as u32 {
            return None;
        }
        Some(read.then_some(code as i32))
    }
}

pub(super) fn decode(bytes: &[u8]) -> String {
    let none = MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0);
    let needed = unsafe { MultiByteToWideChar(CP_OEMCP, none, bytes, None) };
    let mut wide = vec![0u16; usize::try_from(needed).unwrap_or(0)];
    let written = if wide.is_empty() {
        0
    } else {
        unsafe { MultiByteToWideChar(CP_OEMCP, none, bytes, Some(&mut wide)) }
    };
    match usize::try_from(written) {
        Ok(written) if written > 0 => String::from_utf16_lossy(&wide[..written.min(wide.len())]),
        _ => String::from_utf8_lossy(bytes).into_owned(),
    }
}

pub(super) fn search(path: Option<&str>) -> Search {
    let path = path.map_or_else(
        || std::env::var_os("PATH").unwrap_or_default(),
        |path| OsStr::new(path).to_owned(),
    );
    let allowed = std::env::var("PATHEXT").unwrap_or_default();
    let mut extensions: Vec<String> = allowed
        .split(';')
        .map(|extension| extension.trim().to_ascii_lowercase())
        .filter(|extension| RUNNABLE.contains(&extension.as_str()))
        .collect();
    if extensions.is_empty() {
        extensions = RUNNABLE.map(str::to_owned).to_vec();
    }
    Search::new(&path, extensions)
}

pub(super) fn login_env() -> Result<BTreeMap<String, String>> {
    Ok(std::env::vars_os()
        .map(|(name, value)| (name.to_string_lossy().into_owned(), value.to_string_lossy().into_owned()))
        .filter(|(name, _)| !name.is_empty() && !name.starts_with('='))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_environment_is_told_without_starting_a_program() {
        let env = login_env().expect("environment");
        assert!(env.keys().any(|name| name.eq_ignore_ascii_case("PATH")));
        assert!(env.keys().all(|name| !name.starts_with('=')));
    }

    #[test]
    fn command_lines_are_split_the_way_programs_read_them() {
        assert_eq!(
            split_command_line(r#""C:\Program Files\a b.exe" --token=abc  "x \"y\"" C:\d\ """#),
            [
                r"C:\Program Files\a b.exe",
                "--token=abc",
                r#"x "y""#,
                r"C:\d\",
                ""
            ]
        );
        assert!(split_command_line("").is_empty());
    }

    #[test]
    fn environment_blocks_leave_the_drive_entries_out() {
        let block: Vec<u16> = "=C:=C:\\\0Path=a;b\0X=a=b\0E=\0\0junk=1\0"
            .encode_utf16()
            .collect();
        let found = variables(&block);
        let found: Vec<(&str, &str)> = found
            .iter()
            .map(|(name, value)| (name.as_str(), value.as_str()))
            .collect();
        assert_eq!(found, [("E", ""), ("Path", "a;b"), ("X", "a=b")]);
    }
}
