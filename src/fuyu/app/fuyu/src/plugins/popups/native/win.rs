use std::{
    fs::File,
    io,
    os::windows::{
        ffi::OsStrExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::Path,
};

use windows::{
    Win32::{
        Foundation::{HANDLE, HANDLE_FLAG_INHERIT, HANDLE_FLAGS, HLOCAL, LocalFree, SetHandleInformation, WAIT_OBJECT_0},
        Security::{
            ACL,
            Authorization::{
                EXPLICIT_ACCESS_W, GetNamedSecurityInfoW, SE_FILE_OBJECT, SET_ACCESS, SetEntriesInAclW, SetNamedSecurityInfoW, TRUSTEE_IS_SID, TRUSTEE_W,
            },
            CreateWellKnownSid, DACL_SECURITY_INFORMATION, FreeSid,
            Isolation::{CreateAppContainerProfile, DeleteAppContainerProfile, DeriveAppContainerSidFromAppContainerName},
            PSECURITY_DESCRIPTOR, PSID, SECURITY_ATTRIBUTES, SECURITY_CAPABILITIES, SUB_CONTAINERS_AND_OBJECTS_INHERIT, WinBuiltinAnyPackageSid,
        },
        Storage::FileSystem::{FILE_GENERIC_EXECUTE, FILE_GENERIC_READ},
        System::{
            Pipes::CreatePipe,
            Threading::{
                CREATE_NO_WINDOW, CreateProcessW, DeleteProcThreadAttributeList, EXTENDED_STARTUPINFO_PRESENT, InitializeProcThreadAttributeList,
                LPPROC_THREAD_ATTRIBUTE_LIST, PROC_THREAD_ATTRIBUTE_CHILD_PROCESS_POLICY, PROC_THREAD_ATTRIBUTE_HANDLE_LIST,
                PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES, PROCESS_INFORMATION, STARTF_USESTDHANDLES, STARTUPINFOEXW, TerminateProcess, UpdateProcThreadAttribute,
                WaitForSingleObject,
            },
        },
        UI::WindowsAndMessaging::AllowSetForegroundWindow,
    },
    core::{HSTRING, PWSTR, w},
};

const SID_BYTES: usize = 68;
const NO_CHILDREN: u32 = 1;
const END_MS: u32 = 1_000;

struct Container {
    name: HSTRING,
    sid: PSID,
}

unsafe impl Send for Container {}

impl Container {
    fn of(folder: &Path) -> io::Result<Self> {
        let stamp = folder.as_os_str().encode_wide().fold(0xcbf2_9ce4_8422_2325_u64, |sum, unit| (sum ^ u64::from(unit)).wrapping_mul(0x0100_0000_01b3));
        let name = HSTRING::from(format!("fuyu.page.{stamp:016x}"));
        let sid = unsafe {
            CreateAppContainerProfile(&name, w!("Fuyu page"), w!("A plugin page of Fuyu"), None).or_else(|_| DeriveAppContainerSidFromAppContainerName(&name))?
        };
        Ok(Self { name, sid })
    }
}

impl Drop for Container {
    fn drop(&mut self) {
        unsafe {
            if let Err(error) = DeleteAppContainerProfile(&self.name) {
                log::info!("plugins: the fence of a page was not taken down: {error}");
            }
            FreeSid(self.sid);
        }
    }
}

fn let_read(folder: &Path, who: PSID) -> io::Result<()> {
    let name = HSTRING::from(folder.as_os_str());
    let (mut old, mut new): (*mut ACL, *mut ACL) = (std::ptr::null_mut(), std::ptr::null_mut());
    let mut described = PSECURITY_DESCRIPTOR::default();
    unsafe {
        GetNamedSecurityInfoW(&name, SE_FILE_OBJECT, DACL_SECURITY_INFORMATION, None, None, Some(&mut old), None, &mut described).ok()?;
        let rule = EXPLICIT_ACCESS_W {
            grfAccessPermissions: (FILE_GENERIC_READ | FILE_GENERIC_EXECUTE).0,
            grfAccessMode: SET_ACCESS,
            grfInheritance: SUB_CONTAINERS_AND_OBJECTS_INHERIT,
            Trustee: TRUSTEE_W { TrusteeForm: TRUSTEE_IS_SID, ptstrName: PWSTR(who.0.cast()), ..Default::default() },
        };
        let made = SetEntriesInAclW(Some(&[rule]), Some(old), &mut new).ok();
        let set = made.and_then(|()| SetNamedSecurityInfoW(&name, SE_FILE_OBJECT, DACL_SECURITY_INFORMATION, None, None, Some(new), None).ok());
        LocalFree(Some(HLOCAL(new.cast())));
        LocalFree(Some(HLOCAL(described.0)));
        Ok(set?)
    }
}

fn let_containers_run(folder: &Path) -> io::Result<()> {
    let mut room = [0u8; SID_BYTES];
    let mut size = SID_BYTES as u32;
    let everyone = PSID(room.as_mut_ptr().cast());
    unsafe { CreateWellKnownSid(WinBuiltinAnyPackageSid, None, Some(everyone), &mut size)? };
    let_read(folder, everyone)
}

pub struct Running {
    process: OwnedHandle,
    id: u32,
    _container: Container,
}

impl Running {
    fn handle(&self) -> HANDLE {
        HANDLE(self.process.as_raw_handle())
    }

    pub fn is_over(&mut self) -> bool {
        unsafe { WaitForSingleObject(self.handle(), 0) == WAIT_OBJECT_0 }
    }

    pub fn end(&mut self) {
        unsafe {
            _ = TerminateProcess(self.handle(), 1);
            WaitForSingleObject(self.handle(), END_MS);
        }
    }

    pub fn lets_come_up(&self) {
        if let Err(error) = unsafe { AllowSetForegroundWindow(self.id) } {
            log::info!("plugins: a page may open behind other windows: {error}");
        }
    }
}

fn pipe(child_reads: bool) -> io::Result<(OwnedHandle, File)> {
    let inherit = SECURITY_ATTRIBUTES { nLength: size_of::<SECURITY_ATTRIBUTES>() as u32, bInheritHandle: true.into(), ..Default::default() };
    let (mut reads, mut writes) = (HANDLE::default(), HANDLE::default());
    unsafe {
        CreatePipe(&mut reads, &mut writes, Some(&inherit), 0)?;
        let (theirs, ours) = if child_reads { (reads, writes) } else { (writes, reads) };
        let pair = (OwnedHandle::from_raw_handle(theirs.0), File::from_raw_handle(ours.0));
        SetHandleInformation(ours, HANDLE_FLAG_INHERIT.0, HANDLE_FLAGS(0))?;
        Ok(pair)
    }
}

pub fn start(program: &Path, folder: &Path) -> io::Result<(Running, File, File)> {
    let own = program.parent().ok_or_else(|| io::Error::other("the page program is in no folder"))?;
    let container = Container::of(folder)?;
    let_read(folder, container.sid)?;
    let_containers_run(own)?;
    let (their_input, input) = pipe(true)?;
    let (their_output, output) = pipe(false)?;
    let handles = [HANDLE(their_input.as_raw_handle()), HANDLE(their_output.as_raw_handle())];
    let caps = SECURITY_CAPABILITIES { AppContainerSid: container.sid, ..Default::default() };
    let alone = NO_CHILDREN;
    let mut line: Vec<u16> = format!("\"{}\"", program.display()).encode_utf16().chain([0]).collect();
    let mut made = PROCESS_INFORMATION::default();
    unsafe {
        let mut size = 0;
        _ = InitializeProcThreadAttributeList(None, 3, None, &mut size);
        let mut room = vec![0u8; size];
        let list = LPPROC_THREAD_ATTRIBUTE_LIST(room.as_mut_ptr().cast());
        InitializeProcThreadAttributeList(Some(list), 3, None, &mut size)?;
        let set = |what: u32, value: *const core::ffi::c_void, size: usize| UpdateProcThreadAttribute(list, 0, what as usize, Some(value), size, None, None);
        let started = set(PROC_THREAD_ATTRIBUTE_HANDLE_LIST, handles.as_ptr().cast(), size_of_val(&handles))
            .and_then(|()| set(PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES, (&raw const caps).cast(), size_of_val(&caps)))
            .and_then(|()| set(PROC_THREAD_ATTRIBUTE_CHILD_PROCESS_POLICY, (&raw const alone).cast(), size_of_val(&alone)))
            .and_then(|()| {
                let mut startup = STARTUPINFOEXW { lpAttributeList: list, ..Default::default() };
                startup.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
                startup.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
                startup.StartupInfo.hStdInput = handles[0];
                startup.StartupInfo.hStdOutput = handles[1];
                let flags = EXTENDED_STARTUPINFO_PRESENT | CREATE_NO_WINDOW;
                CreateProcessW(&HSTRING::from(program.as_os_str()), Some(PWSTR(line.as_mut_ptr())), None, None, true, flags, None, None, &startup.StartupInfo, &mut made)
            });
        DeleteProcThreadAttributeList(list);
        started?;
        drop(OwnedHandle::from_raw_handle(made.hThread.0));
        let process = OwnedHandle::from_raw_handle(made.hProcess.0);
        Ok((Running { process, id: made.dwProcessId, _container: container }, input, output))
    }
}
