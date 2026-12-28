use std::{
    ffi::{OsString, c_void},
    fs::{self, File},
    io,
    os::windows::{
        ffi::{OsStrExt, OsStringExt},
        fs::{MetadataExt, OpenOptionsExt},
    },
    path::Path,
};

use app_system_base::reply::Call;
use windows::{
    Win32::{
        Foundation::HANDLE,
        Storage::FileSystem::{
            COPY_FILE_FAIL_IF_EXISTS, COPYPROGRESSROUTINE_PROGRESS, CopyFileExW,
            FILE_ATTRIBUTE_READONLY, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAGS_AND_ATTRIBUTES,
            GetVolumePathNameW,
            LPPROGRESS_ROUTINE_CALLBACK_REASON, MOVEFILE_WRITE_THROUGH, MoveFileExW,
            PROGRESS_CANCEL, PROGRESS_CONTINUE, SetFileAttributesW,
        },
    },
    core::HSTRING,
};

const SHORT: usize = 240;
const LONGEST: usize = 32_768;

struct Told<'a> {
    call: &'a Call,
    step: &'a mut dyn FnMut(u64),
}

fn wide(path: &Path) -> io::Result<HSTRING> {
    let full = std::path::absolute(path)?;
    let units: Vec<u16> = full.as_os_str().encode_wide().collect();
    let verbatim: Vec<u16> = r"\\?\".encode_utf16().collect();
    if units.len() < SHORT || units.starts_with(&verbatim) {
        return Ok(HSTRING::from(full.as_os_str()));
    }
    let share: Vec<u16> = r"\\".encode_utf16().collect();
    let long = match units.strip_prefix(share.as_slice()) {
        Some(rest) => {
            let mut long = OsString::from(r"\\?\UNC\");
            long.push(OsString::from_wide(rest));
            long
        }
        None => {
            let mut long = OsString::from(r"\\?\");
            long.push(full.as_os_str());
            long
        }
    };
    Ok(HSTRING::from(long.as_os_str()))
}

fn os_error(error: windows::core::Error) -> io::Error {
    io::Error::from_raw_os_error(error.code().0 & 0xffff)
}

unsafe extern "system" fn report(
    _total: i64,
    done: i64,
    _stream_size: i64,
    _stream_done: i64,
    _stream: u32,
    _reason: LPPROGRESS_ROUTINE_CALLBACK_REASON,
    _source: HANDLE,
    _target: HANDLE,
    data: *const c_void,
) -> COPYPROGRESSROUTINE_PROGRESS {
    let told = unsafe { &mut *data.cast_mut().cast::<Told<'_>>() };
    if told.call.check().is_err() {
        return PROGRESS_CANCEL;
    }
    (told.step)(u64::try_from(done).unwrap_or_default());
    PROGRESS_CONTINUE
}

pub(in crate::fs) fn copy_file(
    from: &Path,
    to: &Path,
    call: &Call,
    step: &mut dyn FnMut(u64),
) -> io::Result<()> {
    let (source, target) = (wide(from)?, wide(to)?);
    let mut told = Told { call, step };
    unsafe {
        CopyFileExW(
            &source,
            &target,
            Some(report),
            Some((&raw mut told).cast_const().cast()),
            None,
            COPY_FILE_FAIL_IF_EXISTS,
        )
    }
    .map_err(os_error)?;
    flush(to)
}

fn set_attributes(path: &Path, attributes: u32) -> io::Result<()> {
    let path = wide(path)?;
    unsafe { SetFileAttributesW(&path, FILE_FLAGS_AND_ATTRIBUTES(attributes)) }.map_err(os_error)
}

fn flush(path: &Path) -> io::Result<()> {
    let attributes = fs::symlink_metadata(path)?.file_attributes();
    let locked = attributes & FILE_ATTRIBUTE_READONLY.0 != 0;
    if locked {
        set_attributes(path, attributes & !FILE_ATTRIBUTE_READONLY.0)?;
    }
    let done = File::options()
        .write(true)
        .open(path)
        .and_then(|file| file.sync_all());
    if locked {
        set_attributes(path, attributes)?;
    }
    done
}

pub(in crate::fs) fn unlock(path: &Path) {
    let Ok(found) = fs::symlink_metadata(path) else {
        return;
    };
    let attributes = found.file_attributes();
    if attributes & FILE_ATTRIBUTE_READONLY.0 != 0 {
        let _ = set_attributes(path, attributes & !FILE_ATTRIBUTE_READONLY.0);
    }
}

pub(in crate::fs) fn settle(folder: &Path) -> io::Result<()> {
    let _ = File::options()
        .write(true)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0)
        .open(folder)
        .and_then(|folder| folder.sync_all());
    Ok(())
}

fn mount_point(path: &Path) -> io::Result<String> {
    let mut mount = vec![0u16; LONGEST];
    unsafe { GetVolumePathNameW(&wide(path)?, &mut mount) }.map_err(os_error)?;
    let end = mount.iter().position(|unit| *unit == 0).unwrap_or(mount.len());
    Ok(String::from_utf16_lossy(&mount[..end]).to_lowercase())
}

pub(in crate::fs) fn same_volume(one: &Path, two: &Path) -> io::Result<bool> {
    Ok(mount_point(one)? == mount_point(two)?)
}

pub(in crate::fs) fn commit(staged: &Path, to: &Path, call: &Call) -> io::Result<()> {
    call.check_io()?;
    let (staged, to) = (wide(staged)?, wide(to)?);
    unsafe { MoveFileExW(&staged, &to, MOVEFILE_WRITE_THROUGH) }.map_err(os_error)
}
