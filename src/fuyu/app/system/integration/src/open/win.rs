use std::{path::Path, thread};

use app_system_base::{Error, Result, os_error};
use windows::{
    Win32::{
        Foundation::ERROR_FILE_NOT_FOUND,
        System::Com::{
            COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoUninitialize,
        },
        UI::{
            Shell::{
                Common::ITEMIDLIST, ILCreateFromPathW, ILFree, SEE_MASK_FLAG_NO_UI,
                SEE_MASK_NOASYNC, SHELLEXECUTEINFOW, SHOpenFolderAndSelectItems, ShellExecuteExW,
            },
            WindowsAndMessaging::SW_SHOWNORMAL,
        },
    },
    core::{HSTRING, PCWSTR},
};

use super::{Folder, Target};

pub fn launch(target: &Target) -> Result<()> {
    let what = match target {
        Target::Address(address) => HSTRING::from(address.as_str()),
        Target::File(path) => HSTRING::from(path.as_os_str()),
    };
    apart("fuyu-open", move || execute(&what))
}

pub fn reveal(folders: &[Folder]) -> Result<()> {
    let folders = folders.to_vec();
    apart("fuyu-reveal", move || folders.iter().try_for_each(select))
}

fn apart(name: &str, work: impl FnOnce() -> Result<()> + Send + 'static) -> Result<()> {
    let worker = thread::Builder::new()
        .name(name.into())
        .spawn(move || {
            let com =
                unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
            let done = work();
            if com.is_ok() {
                unsafe { CoUninitialize() };
            }
            done
        })
        .map_err(|error| Error::failed(error.to_string()))?;
    worker
        .join()
        .map_err(|_| Error::failed("opening stopped unexpectedly"))?
}

struct Place(*mut ITEMIDLIST);

impl Place {
    fn of(path: &Path) -> Result<Self> {
        let text = HSTRING::from(path.as_os_str());
        let list = unsafe { ILCreateFromPathW(&text) };
        if list.is_null() {
            return Err(Error::failed("the system does not know this path"));
        }
        Ok(Self(list))
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        unsafe { ILFree(Some(self.0)) };
    }
}

fn select(folder: &Folder) -> Result<()> {
    let holder = Place::of(&folder.path)?;
    let items = folder
        .items
        .iter()
        .map(|item| Place::of(item))
        .collect::<Result<Vec<_>>>()?;
    let lists: Vec<*const ITEMIDLIST> = items.iter().map(|item| item.0.cast_const()).collect();
    let picked = (!lists.is_empty()).then_some(lists.as_slice());
    match unsafe { SHOpenFolderAndSelectItems(holder.0, picked, 0) } {
        Err(error) if error.code() == ERROR_FILE_NOT_FOUND.to_hresult() => {
            execute(&HSTRING::from(folder.path.join("").as_os_str()))
        }
        done => done.map_err(os_error),
    }
}

fn execute(what: &HSTRING) -> Result<()> {
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        lpFile: PCWSTR(what.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    unsafe { ShellExecuteExW(&mut info) }.map_err(os_error)
}

#[cfg(test)]
mod tests {
    use app_system_base::test_dir::TestDir;

    use super::*;

    #[test]
    fn the_system_knows_paths_with_spaces_commas_and_chinese() {
        let dir = TestDir::new("reveal-places");
        let folder = dir.path().join("a b, 文件夹");
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("读书, 笔记 (1).txt");
        std::fs::write(&file, "x").unwrap();
        apart("test-places", move || {
            Place::of(&folder)?;
            Place::of(&file)?;
            assert!(Place::of(&folder.join("missing.txt")).is_err());
            Ok(())
        })
        .unwrap();
    }
}
