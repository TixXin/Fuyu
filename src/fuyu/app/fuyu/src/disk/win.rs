use std::{
    fs::OpenOptions,
    os::windows::{fs::OpenOptionsExt, io::AsRawHandle},
    path::{Component, Path, Prefix},
};

use app_market::moving::Disk;
use windows::{
    Win32::{
        Foundation::HANDLE,
        Storage::FileSystem::{BusType1394, BusTypeMmc, BusTypeSd, BusTypeUsb, GetDriveTypeW, GetVolumeNameForVolumeMountPointW, GetVolumePathNameW},
        System::{
            IO::DeviceIoControl,
            Ioctl::{IOCTL_STORAGE_QUERY_PROPERTY, PropertyStandardQuery, STORAGE_DEVICE_DESCRIPTOR, STORAGE_PROPERTY_QUERY, StorageDeviceProperty},
            WindowsProgramming::{DRIVE_REMOTE, DRIVE_REMOVABLE},
        },
    },
    core::HSTRING,
};

pub fn kind(folder: &Path) -> Disk {
    let Some(Component::Prefix(prefix)) = folder.components().next() else {
        return Disk::Fixed;
    };
    if matches!(prefix.kind(), Prefix::UNC(..) | Prefix::VerbatimUNC(..)) {
        return Disk::Network;
    }
    let mut root = vec![0u16; 1024];
    if unsafe { GetVolumePathNameW(&HSTRING::from(folder.as_os_str()), &mut root) }.is_err() {
        return Disk::Fixed;
    }
    let root = text(&root);
    match unsafe { GetDriveTypeW(&root) } {
        DRIVE_REMOTE => Disk::Network,
        DRIVE_REMOVABLE => Disk::Removable,
        _ if is_plugged_in(&root) => Disk::Removable,
        _ => Disk::Fixed,
    }
}

fn text(wide: &[u16]) -> HSTRING {
    let end = wide.iter().position(|unit| *unit == 0).unwrap_or(wide.len());
    HSTRING::from_wide(&wide[..end])
}

fn is_plugged_in(root: &HSTRING) -> bool {
    let mut volume = [0u16; 64];
    if unsafe { GetVolumeNameForVolumeMountPointW(root, &mut volume) }.is_err() {
        return false;
    }
    let volume = text(&volume).to_string_lossy();
    let Ok(device) = OpenOptions::new().access_mode(0).open(volume.trim_end_matches('\\')) else {
        return false;
    };
    let query = STORAGE_PROPERTY_QUERY { PropertyId: StorageDeviceProperty, QueryType: PropertyStandardQuery, ..Default::default() };
    let mut found = STORAGE_DEVICE_DESCRIPTOR::default();
    let asked = unsafe {
        DeviceIoControl(
            HANDLE(device.as_raw_handle()),
            IOCTL_STORAGE_QUERY_PROPERTY,
            Some((&raw const query).cast()),
            size_of_val(&query) as u32,
            Some((&raw mut found).cast()),
            size_of_val(&found) as u32,
            None,
            None,
        )
    };
    asked.is_ok() && [BusTypeUsb, BusType1394, BusTypeSd, BusTypeMmc].contains(&found.BusType)
}
