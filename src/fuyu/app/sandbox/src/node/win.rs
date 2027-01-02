use std::{
    io::{self, Error},
    os::windows::{
        ffi::OsStrExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
        process::CommandExt,
    },
    path::{Path, PathBuf},
    process::{Child, Command},
    ptr::null,
};

use windows_sys::Win32::{
    Foundation::{HANDLE, INVALID_HANDLE_VALUE},
    System::{
        Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
        },
        JobObjects::{
            AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
            JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
            SetInformationJobObject,
        },
        Threading::{
            CREATE_NO_WINDOW, CREATE_SUSPENDED, GetExitCodeProcess, OpenProcess, OpenThread,
            PROCESS_QUERY_LIMITED_INFORMATION, ResumeThread, THREAD_SUSPEND_RESUME,
        },
    },
};

const POOL: &str = "UV_THREADPOOL_SIZE";

pub(super) fn executable(path: &Path) -> bool {
    path.extension().and_then(|ext| ext.to_str()).is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
}

pub(super) fn pid_alive(pid: u32) -> bool {
    let Ok(handle) = own(unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) }) else {
        return false;
    };
    let mut code = 0u32;
    unsafe { GetExitCodeProcess(handle.as_raw_handle(), &mut code) != 0 && code == 259 }
}

pub(super) fn prepare(command: &mut Command) {
    command.creation_flags(CREATE_NO_WINDOW | CREATE_SUSPENDED);
    if std::env::var_os(POOL).is_none() {
        command.env(POOL, "2");
    }
}

pub(super) fn working_dir(root: &Path) -> io::Result<PathBuf> {
    let short = |path: &Path| path.is_absolute() && path.as_os_str().encode_wide().count() <= 200;
    if short(root) {
        return Ok(root.to_owned());
    }
    std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .filter(|path| short(path) && path.is_dir())
        .or_else(|| root.ancestors().find(|path| short(path)).map(Path::to_owned))
        .ok_or_else(|| Error::other("no short working directory for Node"))
}

pub(super) struct Tree {
    _job: OwnedHandle,
}

fn own(handle: HANDLE) -> io::Result<OwnedHandle> {
    if handle.is_null() || handle == INVALID_HANDLE_VALUE {
        return Err(Error::last_os_error());
    }
    Ok(unsafe { OwnedHandle::from_raw_handle(handle) })
}

impl Tree {
    pub(super) fn adopt(child: &Child) -> io::Result<Self> {
        let job = own(unsafe { CreateJobObjectW(null(), null()) })?;
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        let ok = unsafe {
            SetInformationJobObject(
                job.as_raw_handle(),
                JobObjectExtendedLimitInformation,
                (&raw const limits).cast(),
                std::mem::size_of_val(&limits) as u32,
            ) != 0 && AssignProcessToJobObject(job.as_raw_handle(), child.as_raw_handle()) != 0
        };
        if !ok {
            return Err(Error::last_os_error());
        }
        resume(child.id())?;
        Ok(Self { _job: job })
    }
}

fn resume(pid: u32) -> io::Result<()> {
    let list = own(unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) })?;
    let mut item = THREADENTRY32 {
        dwSize: size_of::<THREADENTRY32>() as u32,
        ..Default::default()
    };
    let mut more = unsafe { Thread32First(list.as_raw_handle(), &mut item) };
    while more != 0 {
        if item.th32OwnerProcessID == pid {
            let thread = own(unsafe { OpenThread(THREAD_SUSPEND_RESUME, 0, item.th32ThreadID) })?;
            if unsafe { ResumeThread(thread.as_raw_handle()) } != u32::MAX {
                return Ok(());
            }
            return Err(Error::last_os_error());
        }
        more = unsafe { Thread32Next(list.as_raw_handle(), &mut item) };
    }
    Err(Error::other("cannot find the Node startup thread"))
}

#[cfg(test)]
mod tests {
    use std::ffi::OsStr;

    use super::*;

    #[test]
    fn node_gets_two_pool_threads_unless_the_user_chose_a_number() {
        let mut command = Command::new("node");
        prepare(&mut command);
        let given = command.get_envs().find(|(name, _)| *name == POOL).and_then(|(_, value)| value);
        let chosen = std::env::var_os(POOL).is_some();
        assert_eq!(given, (!chosen).then_some(OsStr::new("2")));
    }
}
