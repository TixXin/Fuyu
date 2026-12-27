#![allow(unsafe_code)]

use std::fs;
use std::io::{self, Read, Write};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};
use std::process::Child;
use std::ptr::{null, null_mut};
use std::sync::{Arc, atomic::{AtomicBool, Ordering}};
use std::thread::sleep;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED, FILETIME, GENERIC_READ, GENERIC_WRITE, GetLastError, HANDLE,
    INVALID_HANDLE_VALUE, LocalFree,
};
use windows_sys::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, GetSecurityInfo, SDDL_REVISION_1,
    SE_KERNEL_OBJECT,
};
use windows_sys::Win32::Security::{
    GetTokenInformation, OWNER_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID, SECURITY_ATTRIBUTES, TOKEN_QUERY,
    TOKEN_USER, TokenUser,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_FIRST_PIPE_INSTANCE, GetShortPathNameW, OPEN_EXISTING, PIPE_ACCESS_DUPLEX, ReadFile, SECURITY_IDENTIFICATION,
    SECURITY_SQOS_PRESENT, WriteFile,
};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::JobObjects::{AssignProcessToJobObject, CreateJobObjectW, TerminateJobObject};
use windows_sys::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, GetNamedPipeServerProcessId, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS,
    PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT, PeekNamedPipe, WaitNamedPipeW,
};
use windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW;
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, GetProcessTimes, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
    QueryFullProcessImageNameW,
};

use crate::endpoint::Endpoint;
use crate::message::Ancestor;

pub(crate) fn interrupt(handle: &std::thread::JoinHandle<()>) {
    unsafe { windows_sys::Win32::System::IO::CancelSynchronousIo(handle.as_raw_handle()) };
}

const BUFFER: u32 = 64 * 1024;
const LOOK: Duration = Duration::from_millis(5);
const BUSY_FOR: Duration = Duration::from_secs(2);

pub(crate) enum Connect {
    Open(Stream),
    Nobody,
    Stranger,
}

struct Handle(HANDLE);

unsafe impl Send for Handle {}

impl Drop for Handle {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

/// A child process and everything it starts, so a command that hangs can be ended whole.
pub struct Tree(Handle);

impl Tree {
    /// Take `child` in; `None` when Windows refuses.
    pub fn of(child: &Child) -> Option<Tree> {
        let job = unsafe { CreateJobObjectW(null(), null()) };
        if job.is_null() {
            return None;
        }
        let job = Handle(job);
        let joined = unsafe { AssignProcessToJobObject(job.0, child.as_raw_handle().cast()) };
        (joined != 0).then_some(Tree(job))
    }

    /// End every process in it.
    pub fn end(&self) {
        unsafe { TerminateJobObject(self.0.0, 1) };
    }
}

pub(crate) struct Stream {
    handle: Handle,
    deadline: Option<Instant>,
    stopped: Option<Arc<AtomicBool>>,
}

impl Stream {
    fn new(handle: Handle) -> Self {
        Self { handle, deadline: None, stopped: None }
    }

    pub fn stop_with(&mut self, stop: Arc<AtomicBool>) {
        self.stopped = Some(stop);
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

    fn available(&self) -> io::Result<u32> {
        let mut available = 0;
        let ok = unsafe { PeekNamedPipe(self.handle.0, null_mut(), 0, null_mut(), &mut available, null_mut()) };
        if ok == 0 { Err(io::Error::last_os_error()) } else { Ok(available) }
    }

    pub fn ready(&mut self) -> io::Result<bool> {
        Ok(self.available()? > 0)
    }

    pub fn closed(&mut self) -> bool {
        self.available().is_err()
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
        if let Some(deadline) = self.deadline {
            while self.available()? == 0 {
                self.check()?;
                if Instant::now() >= deadline {
                    return Err(io::ErrorKind::TimedOut.into());
                }
                sleep(LOOK);
            }
        }
        self.check()?;
        let mut read = 0;
        let size = u32::try_from(buffer.len()).unwrap_or(u32::MAX);
        let ok = unsafe { ReadFile(self.handle.0, buffer.as_mut_ptr(), size, &mut read, null_mut()) };
        if ok == 0 { Err(io::Error::last_os_error()) } else { Ok(read as usize) }
    }
}

impl Write for Stream {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        self.check()?;
        let mut written = 0;
        let size = u32::try_from(buffer.len()).unwrap_or(u32::MAX);
        let ok = unsafe { WriteFile(self.handle.0, buffer.as_ptr(), size, &mut written, null_mut()) };
        if ok == 0 { Err(io::Error::last_os_error()) } else { Ok(written as usize) }
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

pub(crate) struct Listener {
    name: Vec<u16>,
    user: String,
    waiting: Option<Handle>,
}

impl Listener {
    pub fn bind(endpoint: &Endpoint) -> io::Result<Listener> {
        let user = user_sid()?;
        let name = pipe_name(endpoint, &user);
        let waiting = Some(instance(&name, &user, FILE_FLAG_FIRST_PIPE_INSTANCE)?);
        Ok(Listener { name, user, waiting })
    }

    pub fn accept(&mut self) -> io::Result<Stream> {
        let pipe = match self.waiting.take() {
            Some(pipe) => pipe,
            None => instance(&self.name, &self.user, 0)?,
        };
        let ok = unsafe { ConnectNamedPipe(pipe.0, null_mut()) };
        let code = if ok == 0 { unsafe { GetLastError() } } else { ERROR_PIPE_CONNECTED };
        self.waiting = instance(&self.name, &self.user, 0).ok();
        if code != ERROR_PIPE_CONNECTED {
            return Err(io::Error::from_raw_os_error(code as i32));
        }
        Ok(Stream::new(pipe))
    }
}

fn instance(name: &[u16], user: &str, first: u32) -> io::Result<Handle> {
    let rules = wide(&format!("O:{user}D:P(A;;GA;;;{user})"));
    let mut descriptor: PSECURITY_DESCRIPTOR = null_mut();
    let converted = unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(rules.as_ptr(), SDDL_REVISION_1, &mut descriptor, null_mut())
    };
    if converted == 0 {
        return Err(io::Error::last_os_error());
    }
    let attributes = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: descriptor,
        bInheritHandle: 0,
    };
    let pipe = unsafe {
        CreateNamedPipeW(
            name.as_ptr(),
            PIPE_ACCESS_DUPLEX | first,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            PIPE_UNLIMITED_INSTANCES,
            BUFFER,
            BUFFER,
            0,
            &attributes,
        )
    };
    let failed = io::Error::last_os_error();
    unsafe { LocalFree(descriptor) };
    if pipe == INVALID_HANDLE_VALUE { Err(failed) } else { Ok(Handle(pipe)) }
}

pub(crate) fn connect(endpoint: &Endpoint) -> Connect {
    let Ok(user) = user_sid() else { return Connect::Nobody };
    let name = pipe_name(endpoint, &user);
    let until = Instant::now() + BUSY_FOR;
    loop {
        let pipe = unsafe {
            CreateFileW(
                name.as_ptr(),
                GENERIC_READ | GENERIC_WRITE,
                0,
                null(),
                OPEN_EXISTING,
                SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION,
                null_mut(),
            )
        };
        if pipe != INVALID_HANDLE_VALUE {
            let pipe = Handle(pipe);
            return if trusted(&pipe, endpoint, &user) { Connect::Open(Stream::new(pipe)) } else { Connect::Stranger };
        }
        if unsafe { GetLastError() } != ERROR_PIPE_BUSY || Instant::now() >= until {
            return Connect::Nobody;
        }
        unsafe { WaitNamedPipeW(name.as_ptr(), 100) };
    }
}

fn trusted(pipe: &Handle, endpoint: &Endpoint, user: &str) -> bool {
    let mut owner: PSID = null_mut();
    let mut descriptor: PSECURITY_DESCRIPTOR = null_mut();
    let status = unsafe {
        GetSecurityInfo(
            pipe.0,
            SE_KERNEL_OBJECT,
            OWNER_SECURITY_INFORMATION,
            &mut owner,
            null_mut(),
            null_mut(),
            null_mut(),
            &mut descriptor,
        )
    };
    if status != 0 {
        return false;
    }
    let owned = sid_text(owner).is_ok_and(|owner| owner == user);
    unsafe { LocalFree(descriptor) };
    let mut server = 0;
    if !owned || unsafe { GetNamedPipeServerProcessId(pipe.0, &mut server) } == 0 {
        return false;
    }
    let recorded = endpoint.process();
    if recorded.is_some() && recorded == running(server) {
        return true;
    }
    let Some(expected) = endpoint.program() else { return false };
    program_of(server).is_some_and(|program| same_file(Path::new(&program), &expected))
}

fn same_file(one: &Path, other: &Path) -> bool {
    let plain = |path: &Path| fs::canonicalize(path).ok().map(|path| path.to_string_lossy().to_lowercase());
    plain(one).is_some_and(|one| Some(one) == plain(other))
}

fn program_of(process: u32) -> Option<String> {
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, process) };
    if handle.is_null() {
        return None;
    }
    let handle = Handle(handle);
    let mut text = vec![0u16; 32 * 1024];
    let mut size = text.len() as u32;
    let ok = unsafe { QueryFullProcessImageNameW(handle.0, 0, text.as_mut_ptr(), &mut size) };
    (ok != 0).then(|| String::from_utf16_lossy(&text[..size as usize]))
}

fn user_sid() -> io::Result<String> {
    let mut token: HANDLE = null_mut();
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let token = Handle(token);
    let mut space = vec![0u64; 64];
    let size = (space.len() * size_of::<u64>()) as u32;
    let mut needed = 0;
    if unsafe { GetTokenInformation(token.0, TokenUser, space.as_mut_ptr().cast(), size, &mut needed) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let user = unsafe { &*space.as_ptr().cast::<TOKEN_USER>() };
    sid_text(user.User.Sid)
}

fn sid_text(sid: PSID) -> io::Result<String> {
    let mut text: *mut u16 = null_mut();
    if unsafe { ConvertSidToStringSidW(sid, &mut text) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let mut size = 0;
    while unsafe { *text.add(size) } != 0 {
        size += 1;
    }
    let owned = String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(text, size) });
    unsafe { LocalFree(text.cast()) };
    Ok(owned)
}

fn pipe_name(endpoint: &Endpoint, user: &str) -> Vec<u16> {
    wide(&format!(r"\\.\pipe\fuyu.relay.{}", endpoint.key(user)))
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// The processes above this one, nearest first, at most twelve.
pub fn ancestors() -> Vec<Ancestor> {
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snapshot == INVALID_HANDLE_VALUE {
        return Vec::new();
    }
    let snapshot = Handle(snapshot);
    let mut all = Vec::new();
    let mut entry: PROCESSENTRY32W = unsafe { std::mem::zeroed() };
    entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
    let mut more = unsafe { Process32FirstW(snapshot.0, &mut entry) };
    while more != 0 {
        let end = entry.szExeFile.iter().position(|&unit| unit == 0).unwrap_or(entry.szExeFile.len());
        let name = String::from_utf16_lossy(&entry.szExeFile[..end]).to_lowercase();
        all.push((entry.th32ProcessID, entry.th32ParentProcessID, name));
        more = unsafe { Process32NextW(snapshot.0, &mut entry) };
    }
    let mut chain: Vec<Ancestor> = Vec::new();
    let mut current = std::process::id();
    while chain.len() < 12 {
        let Some(&(_, parent, _)) = all.iter().find(|(id, _, _)| *id == current) else { break };
        let Some((pid, _, name)) = all.iter().find(|(id, _, _)| *id == parent) else { break };
        if *pid == 0 || chain.iter().any(|seen| seen.pid == *pid) {
            break;
        }
        chain.push(Ancestor { pid: *pid, name: name.clone(), started: started(*pid) });
        current = parent;
    }
    chain
}

pub(crate) fn running(process: u32) -> Option<(u32, u64)> {
    Some((process, started(process)?))
}

fn started(process: u32) -> Option<u64> {
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, process) };
    if handle.is_null() {
        return None;
    }
    let handle = Handle(handle);
    let zero = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
    let (mut created, mut exited, mut kernel, mut user) = (zero, zero, zero, zero);
    let ok = unsafe { GetProcessTimes(handle.0, &mut created, &mut exited, &mut kernel, &mut user) };
    (ok != 0).then(|| (u64::from(created.dwHighDateTime) << 32) | u64::from(created.dwLowDateTime))
}

/// The Git Bash that agents such as Claude Code run hooks with, when there is one.
pub fn git_bash() -> Option<PathBuf> {
    let absolute = |name: &str| std::env::var_os(name).map(PathBuf::from).filter(|path| path.is_absolute());
    let mut candidates: Vec<PathBuf> = absolute("CLAUDE_CODE_GIT_BASH_PATH").into_iter().collect();
    if let Some(root) = absolute("EXEPATH") {
        candidates.push(root.join("bin").join("bash.exe"));
        candidates.push(root.join("bash.exe"));
    }
    if let Some(git) = git() {
        candidates.extend(git.ancestors().skip(1).take(4).map(|dir| dir.join("bin").join("bash.exe")));
    }
    candidates.into_iter().find(|path| path.is_file())
}

fn git() -> Option<PathBuf> {
    std::env::split_paths(&std::env::var_os("PATH")?)
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join("git.exe"))
        .find(|path| path.is_file())
}

/// The Windows system folder, such as `C:\Windows\system32`.
pub fn system_directory() -> Option<String> {
    let mut text = vec![0u16; 1024];
    let size = unsafe { GetSystemDirectoryW(text.as_mut_ptr(), text.len() as u32) } as usize;
    (size > 0 && size < text.len()).then(|| String::from_utf16_lossy(&text[..size]))
}

/// The path in short names, such as `C:\AB~1\fuyu.exe`; `None` when it is not there. A disk that
/// keeps no short names gives the long ones back.
pub fn short_path(path: &Path) -> Option<String> {
    let path: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let mut text = vec![0u16; 1024];
    let size = unsafe { GetShortPathNameW(path.as_ptr(), text.as_mut_ptr(), text.len() as u32) } as usize;
    (size > 0 && size < text.len()).then(|| String::from_utf16_lossy(&text[..size]))
}
