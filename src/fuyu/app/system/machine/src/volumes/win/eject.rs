use std::{mem::offset_of, thread, time::Duration};

use app_system_base::{Error, OsResultExt, Result};
use windows::{
    Win32::{
        Devices::DeviceAndDriverInstallation::{
            CM_Get_Parent, CM_Request_Device_EjectW, CR_REMOVE_VETOED, CR_SUCCESS,
            DIGCF_DEVICEINTERFACE, DIGCF_PRESENT, HDEVINFO, PNP_VETO_TYPE,
            SP_DEVICE_INTERFACE_DATA, SP_DEVICE_INTERFACE_DETAIL_DATA_W, SP_DEVINFO_DATA,
            SetupDiEnumDeviceInterfaces, SetupDiGetClassDevsW, SetupDiGetDeviceInterfaceDetailW,
        },
        Foundation::{GENERIC_READ, GENERIC_WRITE, HANDLE},
        Storage::FileSystem::{
            CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE,
            GetDriveTypeW, OPEN_EXISTING,
        },
        System::{
            IO::DeviceIoControl,
            Ioctl::{
                FSCTL_DISMOUNT_VOLUME, FSCTL_LOCK_VOLUME, GUID_DEVINTERFACE_DISK,
                IOCTL_STORAGE_EJECT_MEDIA, IOCTL_STORAGE_GET_DEVICE_NUMBER,
                IOCTL_STORAGE_MEDIA_REMOVAL, PREVENT_MEDIA_REMOVAL, STORAGE_DEVICE_NUMBER,
            },
            SystemInformation::GetWindowsDirectoryW,
        },
    },
    core::{HSTRING, Owned, PCWSTR},
};

use super::{ExternalKind, FIXED, LONGEST, Quiet, REMOVABLE, external_kind};

const NOTHING_THERE: u32 = 1;
const TRIES: u32 = 3;
const PAUSE: Duration = Duration::from_millis(500);
const DETAIL_WORDS: usize = 1024;

pub(super) fn eject(root: &str) -> Result<()> {
    let _quiet = Quiet::new();
    let letter = letter(root).ok_or_else(|| Error::not_found("no external drive is there"))?;
    let system = system_letter()?;
    if letter == system {
        return Err(Error::protected("the drive Windows runs on is not taken out"));
    }
    let kind = unsafe { GetDriveTypeW(&HSTRING::from(format!("{letter}:\\"))) };
    if kind == NOTHING_THERE {
        return Err(Error::not_found("no external drive is there"));
    }
    let outside = || Error::protected("that is not an external drive");
    if kind != REMOVABLE && kind != FIXED {
        return Err(outside());
    }
    let bus_kind = external_kind(letter);
    if kind == FIXED && bus_kind.is_none() {
        return Err(outside());
    }
    let disk = disk_number(&volume(letter))?;
    if disk_number(&volume(system))? == disk {
        return Err(Error::protected("the disk Windows runs on is not taken out"));
    }
    if bus_kind == Some(ExternalKind::WholeDevice) {
        remove_device(disk)
    } else {
        eject_media(letter)
    }
}

pub(super) fn system_drive_and_disk() -> (Option<char>, Option<u32>) {
    let Ok(letter) = system_letter() else {
        return (None, None);
    };
    (Some(letter), disk_number(&volume(letter)).ok())
}

pub(super) fn disk_of(letter: char) -> Option<u32> {
    disk_number(&volume(letter)).ok()
}

fn letter(root: &str) -> Option<char> {
    let mut chars = root.chars();
    let letter = chars.next()?.to_ascii_uppercase();
    let rest = chars.as_str();
    (letter.is_ascii_uppercase() && matches!(rest, ":" | ":/" | ":\\")).then_some(letter)
}

fn system_letter() -> Result<char> {
    let mut folder = [0u16; LONGEST];
    let length = unsafe { GetWindowsDirectoryW(Some(&mut folder)) } as usize;
    let first = (length > 0).then(|| char::from_u32(folder[0].into())).flatten();
    first
        .map(|letter| letter.to_ascii_uppercase())
        .ok_or_else(|| Error::failed("Windows does not tell which drive it runs on"))
}

fn volume(letter: char) -> HSTRING {
    HSTRING::from(format!("\\\\.\\{letter}:"))
}

fn open(path: PCWSTR, access: u32) -> Result<Owned<HANDLE>> {
    let handle = unsafe {
        CreateFileW(
            path,
            access,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            FILE_FLAGS_AND_ATTRIBUTES(0),
            None,
        )
    }
    .os()?;
    Ok(unsafe { Owned::new(handle) })
}

fn number_of(handle: &Owned<HANDLE>) -> Result<u32> {
    let mut told = STORAGE_DEVICE_NUMBER::default();
    unsafe {
        DeviceIoControl(
            **handle,
            IOCTL_STORAGE_GET_DEVICE_NUMBER,
            None,
            0,
            Some((&raw mut told).cast()),
            size_of::<STORAGE_DEVICE_NUMBER>() as u32,
            None,
            None,
        )
    }
    .os()?;
    Ok(told.DeviceNumber)
}

fn disk_number(path: &HSTRING) -> Result<u32> {
    number_of(&open(PCWSTR(path.as_ptr()), 0)?)
}

fn disk_node(number: u32) -> Result<u32> {
    let set: Owned<HDEVINFO> = unsafe {
        Owned::new(
            SetupDiGetClassDevsW(
                Some(&GUID_DEVINTERFACE_DISK),
                None,
                None,
                DIGCF_PRESENT | DIGCF_DEVICEINTERFACE,
            )
            .os()?,
        )
    };
    for index in 0.. {
        let mut face = SP_DEVICE_INTERFACE_DATA {
            cbSize: size_of::<SP_DEVICE_INTERFACE_DATA>() as u32,
            ..Default::default()
        };
        let found = unsafe {
            SetupDiEnumDeviceInterfaces(*set, None, &GUID_DEVINTERFACE_DISK, index, &mut face)
        };
        if found.is_err() {
            break;
        }
        let mut buffer = [0u32; DETAIL_WORDS];
        let detail = buffer.as_mut_ptr().cast::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>();
        unsafe { (*detail).cbSize = size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32 };
        let mut node = SP_DEVINFO_DATA {
            cbSize: size_of::<SP_DEVINFO_DATA>() as u32,
            ..Default::default()
        };
        let detailed = unsafe {
            SetupDiGetDeviceInterfaceDetailW(
                *set,
                &face,
                Some(detail),
                size_of_val(&buffer) as u32,
                None,
                Some(&mut node),
            )
        };
        if detailed.is_err() {
            continue;
        }
        let skip = offset_of!(SP_DEVICE_INTERFACE_DETAIL_DATA_W, DevicePath);
        let path = PCWSTR(buffer.as_ptr().cast::<u8>().wrapping_add(skip).cast());
        let theirs = open(path, 0).and_then(|handle| number_of(&handle));
        if theirs.is_ok_and(|theirs| theirs == number) {
            return Ok(node.DevInst);
        }
    }
    Err(Error::failed("Windows does not list the disk of that drive"))
}

fn remove_device(disk: u32) -> Result<()> {
    let node = disk_node(disk)?;
    let mut parent = 0;
    if unsafe { CM_Get_Parent(&mut parent, node, 0) } != CR_SUCCESS {
        return Err(Error::failed("Windows does not tell what the disk is plugged into"));
    }
    let mut tries = 1;
    loop {
        let mut veto = PNP_VETO_TYPE::default();
        let mut name = [0u16; LONGEST];
        let done =
            unsafe { CM_Request_Device_EjectW(parent, Some(&mut veto), Some(&mut name), 0) };
        if done == CR_SUCCESS && veto == PNP_VETO_TYPE::default() {
            return Ok(());
        }
        if tries == TRIES {
            let who = super::text(&name);
            return Err(if done == CR_REMOVE_VETOED || done == CR_SUCCESS {
                Error::busy(format!("the drive is still in use ({}): {who}", veto.0))
            } else {
                Error::failed(format!("Windows could not remove the drive ({})", done.0))
            });
        }
        tries += 1;
        thread::sleep(PAUSE);
    }
}

fn control(handle: &Owned<HANDLE>, code: u32) -> Result<()> {
    unsafe { DeviceIoControl(**handle, code, None, 0, None, 0, None, None) }.os()
}

fn eject_media(letter: char) -> Result<()> {
    let path = volume(letter);
    let handle = open(PCWSTR(path.as_ptr()), (GENERIC_READ | GENERIC_WRITE).0)?;
    let mut tries = 1;
    while control(&handle, FSCTL_LOCK_VOLUME).is_err() {
        if tries == TRIES {
            return Err(Error::busy("something still has files on the drive open"));
        }
        tries += 1;
        thread::sleep(PAUSE);
    }
    control(&handle, FSCTL_DISMOUNT_VOLUME)?;
    let allow = PREVENT_MEDIA_REMOVAL { PreventMediaRemoval: false };
    let _ = unsafe {
        DeviceIoControl(
            *handle,
            IOCTL_STORAGE_MEDIA_REMOVAL,
            Some((&raw const allow).cast()),
            size_of::<PREVENT_MEDIA_REMOVAL>() as u32,
            None,
            0,
            None,
            None,
        )
    };
    control(&handle, IOCTL_STORAGE_EJECT_MEDIA)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_drive_letter_is_taken_and_the_system_drive_is_refused() {
        assert_eq!(letter("e:/"), Some('E'));
        assert_eq!(letter("E:"), Some('E'));
        assert_eq!(letter("E:/folder"), None);
        assert_eq!(letter("/Volumes/x"), None);
        let system = system_letter().unwrap();
        let refused = eject(&format!("{system}:/")).unwrap_err();
        assert_eq!(refused.code.as_str(), "protected");
    }
}
