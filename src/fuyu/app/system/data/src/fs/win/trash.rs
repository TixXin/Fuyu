use std::{
    fs,
    path::{Component, Path, PathBuf, Prefix},
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};

use app_system_base::{Error, Result, reply::Call};
use windows::{
    Win32::{
        Foundation::E_ABORT,
        Storage::FileSystem::{FindClose, FindFirstFileW, GetDriveTypeW, WIN32_FIND_DATAW},
        System::{
            Com::{
                CLSCTX_ALL, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoCreateInstance,
                CoInitializeEx, CoUninitialize, CreateBindCtx, IBindCtx,
            },
            WindowsProgramming::DRIVE_FIXED,
        },
        UI::Shell::{
            FOF_ALLOWUNDO, FOF_NO_UI, FOFX_EARLYFAILURE, FOFX_RECYCLEONDELETE, FileOperation,
            IFileOperation, IFileOperationProgressSink, IFileOperationProgressSink_Impl,
            IFileSystemBindData, IFileSystemBindData_Impl, IShellItem, SHCreateItemFromParsingName,
            STR_FILE_SYS_BIND_DATA, TSF_DELETE_RECYCLE_IF_POSSIBLE,
        },
    },
    core::{HRESULT, HSTRING, PCWSTR, Ref},
};
use windows_core::implement;

const COPYENGINE_E_RECYCLE_FORCE_NUKE: HRESULT = HRESULT(0x8027_0036_u32 as i32);
const COPYENGINE_E_RECYCLE_SIZE_TOO_BIG: HRESULT = HRESULT(0x8027_0037_u32 as i32);
const COPYENGINE_E_RECYCLE_PATH_TOO_LONG: HRESULT = HRESULT(0x8027_0038_u32 as i32);
const COPYENGINE_E_RECYCLE_BIN_NOT_FOUND: HRESULT = HRESULT(0x8027_003A_u32 as i32);

pub fn trash(path: &Path, call: &Call) -> Result<()> {
    if !on_a_drive_with_a_bin(path) {
        return Err(no_bin(path));
    }
    call.check()?;
    thread::scope(|scope| {
        scope
            .spawn(|| in_apartment(path, call))
            .join()
            .unwrap_or_else(|_| Err(Error::failed("the recycle bin call crashed")))
    })
}

fn on_a_drive_with_a_bin(path: &Path) -> bool {
    let Some(Component::Prefix(prefix)) = path.components().next() else {
        return false;
    };
    let (Prefix::Disk(letter) | Prefix::VerbatimDisk(letter)) = prefix.kind() else {
        return false;
    };
    let root = HSTRING::from(PathBuf::from(format!(r"{}:\", char::from(letter))).as_os_str());
    unsafe { GetDriveTypeW(&root) == DRIVE_FIXED }
}

fn no_bin(path: &Path) -> Error {
    Error::unsupported(format!(
        "{} cannot go to a recycle bin; remove it for good instead",
        path.display()
    ))
}

fn in_apartment(path: &Path, call: &Call) -> Result<()> {
    let started =
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
    started.ok().map_err(|error| failed(path, &error))?;
    let refused = Arc::new(AtomicBool::new(false));
    let done = recycle(path, Arc::clone(&refused), call);
    unsafe { CoUninitialize() };
    if refused.load(Ordering::SeqCst) {
        return Err(no_bin(path));
    }
    done.map_err(|error| failed(path, &error))?;
    if fs::symlink_metadata(path).is_ok() {
        return Err(Error::failed(format!("{} is still there", path.display())));
    }
    Ok(())
}

fn recycle(path: &Path, refused: Arc<AtomicBool>, call: &Call) -> windows::core::Result<()> {
    unsafe {
        let operation: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
        operation.SetOperationFlags(
            FOF_ALLOWUNDO | FOF_NO_UI | FOFX_RECYCLEONDELETE | FOFX_EARLYFAILURE,
        )?;
        let item = shell_item(path)?;
        let sink: IFileOperationProgressSink = OnlyRecycle {
            refused,
            call: call.clone(),
        }
        .into();
        operation.DeleteItem(&item, &sink)?;
        if call.check().is_err() {
            return Err(E_ABORT.into());
        }
        operation.PerformOperations()
    }
}

unsafe fn shell_item(path: &Path) -> windows::core::Result<IShellItem> {
    let wide = HSTRING::from(path.as_os_str());
    let is_link = fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_symlink());
    if is_link && let Ok(bind) = bind_context(path) {
        return unsafe { SHCreateItemFromParsingName(&wide, &bind) };
    }
    match unsafe { SHCreateItemFromParsingName(&wide, None) } {
        Ok(item) => Ok(item),
        Err(error) => match bind_context(path) {
            Ok(bind) => unsafe { SHCreateItemFromParsingName(&wide, &bind) },
            Err(_) => Err(error),
        },
    }
}

fn bind_context(path: &Path) -> windows::core::Result<IBindCtx> {
    let mut data = WIN32_FIND_DATAW::default();
    let wide = HSTRING::from(path.as_os_str());
    let handle = unsafe { FindFirstFileW(&wide, &mut data) }?;
    let _ = unsafe { FindClose(handle) };
    let bind = unsafe { CreateBindCtx(0) }?;
    let info: IFileSystemBindData = BindData(Mutex::new(data)).into();
    unsafe { bind.RegisterObjectParam(STR_FILE_SYS_BIND_DATA, &info) }?;
    Ok(bind)
}

#[implement(IFileSystemBindData)]
struct BindData(Mutex<WIN32_FIND_DATAW>);

impl IFileSystemBindData_Impl for BindData_Impl {
    fn SetFindData(&self, pfd: *const WIN32_FIND_DATAW) -> windows::core::Result<()> {
        if !pfd.is_null() {
            *self.0.lock().unwrap_or_else(PoisonError::into_inner) = unsafe { *pfd };
        }
        Ok(())
    }

    fn GetFindData(&self, pfd: *mut WIN32_FIND_DATAW) -> windows::core::Result<()> {
        if !pfd.is_null() {
            unsafe { *pfd = *self.0.lock().unwrap_or_else(PoisonError::into_inner) };
        }
        Ok(())
    }
}

fn is_recycle_refused(code: HRESULT) -> bool {
    matches!(
        code,
        COPYENGINE_E_RECYCLE_FORCE_NUKE
            | COPYENGINE_E_RECYCLE_SIZE_TOO_BIG
            | COPYENGINE_E_RECYCLE_PATH_TOO_LONG
            | COPYENGINE_E_RECYCLE_BIN_NOT_FOUND
    )
}

fn failed(path: &Path, error: &windows::core::Error) -> Error {
    if is_recycle_refused(error.code()) {
        return no_bin(path);
    }
    Error::failed(format!("{}: {error}", path.display()))
}

#[implement(IFileOperationProgressSink)]
struct OnlyRecycle {
    call: Call,
    refused: Arc<AtomicBool>,
}

#[allow(non_snake_case)]
impl IFileOperationProgressSink_Impl for OnlyRecycle_Impl {
    fn PreDeleteItem(&self, flags: u32, _: Ref<IShellItem>) -> windows::core::Result<()> {
        if self.call.check().is_err() {
            return Err(E_ABORT.into());
        }
        if flags & TSF_DELETE_RECYCLE_IF_POSSIBLE.0 as u32 == 0 {
            self.refused.store(true, Ordering::SeqCst);
            return Err(E_ABORT.into());
        }
        Ok(())
    }

    fn StartOperations(&self) -> windows::core::Result<()> {
        Ok(())
    }

    fn FinishOperations(&self, _: HRESULT) -> windows::core::Result<()> {
        Ok(())
    }

    fn PreRenameItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> windows::core::Result<()> {
        Ok(())
    }

    fn PostRenameItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> windows::core::Result<()> {
        Ok(())
    }

    fn PreMoveItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
    ) -> windows::core::Result<()> {
        Ok(())
    }

    fn PostMoveItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> windows::core::Result<()> {
        Ok(())
    }

    fn PreCopyItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
    ) -> windows::core::Result<()> {
        Ok(())
    }

    fn PostCopyItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> windows::core::Result<()> {
        Ok(())
    }

    fn PostDeleteItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> windows::core::Result<()> {
        Ok(())
    }

    fn PreNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> windows::core::Result<()> {
        Ok(())
    }

    fn PostNewItem(
        &self,
        _: u32,
        _: Ref<IShellItem>,
        _: &PCWSTR,
        _: &PCWSTR,
        _: u32,
        _: HRESULT,
        _: Ref<IShellItem>,
    ) -> windows::core::Result<()> {
        Ok(())
    }

    fn UpdateProgress(&self, _: u32, _: u32) -> windows::core::Result<()> {
        Ok(())
    }

    fn ResetTimer(&self) -> windows::core::Result<()> {
        Ok(())
    }

    fn PauseTimer(&self) -> windows::core::Result<()> {
        Ok(())
    }

    fn ResumeTimer(&self) -> windows::core::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_without_a_recycle_bin_is_refused_before_anything_is_touched() {
        for path in [
            r"\\server\share\file",
            r"\\?\UNC\server\share\file",
            "relative",
        ] {
            let refused = trash(Path::new(path), &Call::default()).unwrap_err();
            assert_eq!(refused.code, app_system_base::Code::Unsupported, "{path}");
        }
        assert!(on_a_drive_with_a_bin(&std::env::temp_dir()));
    }

    #[test]
    fn recycle_engine_refusals_report_unsupported_and_bind_context_builds_shell_item() {
        use app_system_base::{Code, test_dir::TestDir};
        use windows::Win32::Foundation::E_FAIL;

        let sample = Path::new(r"C:\large.bin");
        for code in [
            COPYENGINE_E_RECYCLE_FORCE_NUKE,
            COPYENGINE_E_RECYCLE_SIZE_TOO_BIG,
            COPYENGINE_E_RECYCLE_PATH_TOO_LONG,
            COPYENGINE_E_RECYCLE_BIN_NOT_FOUND,
        ] {
            let err = failed(sample, &windows::core::Error::from_hresult(code));
            assert_eq!(err.code, Code::Unsupported, "{code:?}");
        }
        let other = failed(sample, &windows::core::Error::from_hresult(E_FAIL));
        assert_eq!(other.code, Code::Failed);

        let dir = TestDir::new("win-trash-bind");
        let file = dir.join("item.txt");
        fs::write(&file, b"x").unwrap();
        let started =
            unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
        started.ok().unwrap();
        let bind = bind_context(&file).unwrap();
        let item = unsafe {
            SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(file.as_os_str()), &bind)
        };
        let built = item.as_ref().map(|_| ()).map_err(Clone::clone);
        drop((item, bind));
        unsafe { CoUninitialize() };
        assert!(built.is_ok(), "{built:?}");
    }
}
