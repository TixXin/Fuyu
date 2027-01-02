use std::{mem::offset_of, sync::Arc};

use app_system_base::{OsResultExt, Result, subscription::Subscription, window::Messages};
use fuyu_system_machine::volumes::Volume;
use windows::{
    Win32::{
        Foundation::{ERROR_NO_MEDIA_IN_DRIVE, ERROR_NOT_READY, HANDLE, LPARAM, WPARAM},
        Storage::FileSystem::{
            BusType1394, BusTypeMmc, BusTypeNvme, BusTypeSd, BusTypeUsb, CreateFileW,
            FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE, GetDiskFreeSpaceExW,
            GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW, OPEN_EXISTING,
        },
        System::{
            Diagnostics::Debug::{
                SEM_FAILCRITICALERRORS, SetThreadErrorMode, THREAD_ERROR_MODE,
            },
            IO::DeviceIoControl,
            Ioctl::{
                IOCTL_STORAGE_GET_HOTPLUG_INFO, IOCTL_STORAGE_QUERY_PROPERTY,
                PropertyStandardQuery, STORAGE_DEVICE_DESCRIPTOR, STORAGE_HOTPLUG_INFO,
                STORAGE_PROPERTY_QUERY, StorageDeviceProperty,
            },
        },
        UI::WindowsAndMessaging::{
            DBT_DEVICEARRIVAL, DBT_DEVICEREMOVECOMPLETE, DBT_DEVTYP_VOLUME, DBTF_NET,
            DEV_BROADCAST_HDR, DEV_BROADCAST_VOLUME, DEV_BROADCAST_VOLUME_FLAGS,
            WM_DEVICECHANGE,
        },
    },
    core::{HSTRING, Owned},
};

use super::{Bays, Report};

mod eject;

const REMOVABLE: u32 = 2;
const FIXED: u32 = 3;
const LONGEST: usize = 261;

pub struct System {
    pub messages: Arc<Messages>,
}

impl Bays for System {
    fn external(&self) -> Result<Vec<Volume>> {
        let _quiet = Quiet::new();
        let (sys_letter, sys_disk) = eject::system_drive_and_disk();
        let found = letters(unsafe { GetLogicalDrives() })
            .into_iter()
            .filter_map(|letter| {
                let root = HSTRING::from(format!("{letter}:\\"));
                let kind = unsafe { GetDriveTypeW(&root) };
                let outside =
                    kind == REMOVABLE || (kind == FIXED && external_kind(letter).is_some());
                if !outside || is_system_volume(letter, sys_letter, sys_disk, eject::disk_of) {
                    return None;
                }
                let (volume, empty_slot) = describe(letter, &root);
                if kind == REMOVABLE && (empty_slot || volume.total_bytes == Some(0)) {
                    return None;
                }
                Some(volume)
            })
            .collect();
        Ok(found)
    }

    fn eject(&self, root: &str) -> Result<()> {
        eject::eject(root)
    }

    fn watch(&self, report: Report) -> Result<Subscription> {
        let window = self.messages.open()?;
        Ok(window.listen(WM_DEVICECHANGE, move |message| {
            if unsafe { concerns_a_drive(message.wparam, message.lparam) } {
                report();
            }
            None
        }))
    }
}

struct Quiet(THREAD_ERROR_MODE);

impl Quiet {
    fn new() -> Self {
        let mut before = THREAD_ERROR_MODE::default();
        let _ = unsafe { SetThreadErrorMode(SEM_FAILCRITICALERRORS, Some(&mut before)) };
        Self(before)
    }
}

impl Drop for Quiet {
    fn drop(&mut self) {
        let _ = unsafe { SetThreadErrorMode(self.0, None) };
    }
}

fn letters(mask: u32) -> Vec<char> {
    ('A'..='Z')
        .enumerate()
        .filter(|(bit, _)| mask & (1 << bit) != 0)
        .map(|(_, letter)| letter)
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ExternalKind {
    WholeDevice,
    MediaCard,
}

pub(super) fn external_kind(letter: char) -> Option<ExternalKind> {
    let handle = open_device(letter).ok()?;
    let bus = bus_of(&handle).ok()?;
    let hotplug = hotplug_of(&handle).unwrap_or(false);
    classify_bus(bus, hotplug)
}

fn classify_bus(bus: i32, hotplug: bool) -> Option<ExternalKind> {
    if bus == BusTypeUsb.0 || bus == BusType1394.0 || (bus == BusTypeNvme.0 && hotplug) {
        Some(ExternalKind::WholeDevice)
    } else if bus == BusTypeSd.0 || bus == BusTypeMmc.0 {
        Some(ExternalKind::MediaCard)
    } else {
        None
    }
}

fn is_system_volume(
    letter: char,
    system_letter: Option<char>,
    system_disk: Option<u32>,
    volume_disk: impl FnOnce(char) -> Option<u32>,
) -> bool {
    if system_letter == Some(letter) {
        return true;
    }
    system_disk.is_some() && volume_disk(letter) == system_disk
}

fn open_device(letter: char) -> Result<Owned<HANDLE>> {
    let device = HSTRING::from(format!("\\\\.\\{letter}:"));
    let handle = unsafe {
        CreateFileW(
            &device,
            0,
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

fn bus_of(handle: &Owned<HANDLE>) -> Result<i32> {
    let query = STORAGE_PROPERTY_QUERY {
        PropertyId: StorageDeviceProperty,
        QueryType: PropertyStandardQuery,
        ..Default::default()
    };
    let mut told = STORAGE_DEVICE_DESCRIPTOR::default();
    unsafe {
        DeviceIoControl(
            **handle,
            IOCTL_STORAGE_QUERY_PROPERTY,
            Some((&raw const query).cast()),
            size_of::<STORAGE_PROPERTY_QUERY>() as u32,
            Some((&raw mut told).cast()),
            size_of::<STORAGE_DEVICE_DESCRIPTOR>() as u32,
            None,
            None,
        )
    }
    .os()?;
    Ok(told.BusType.0)
}

fn hotplug_of(handle: &Owned<HANDLE>) -> Result<bool> {
    let mut info = STORAGE_HOTPLUG_INFO::default();
    unsafe {
        DeviceIoControl(
            **handle,
            IOCTL_STORAGE_GET_HOTPLUG_INFO,
            None,
            0,
            Some((&raw mut info).cast()),
            size_of::<STORAGE_HOTPLUG_INFO>() as u32,
            None,
            None,
        )
    }
    .os()?;
    Ok(info.DeviceHotplug)
}

fn is_empty_slot(error: &windows::core::Error) -> bool {
    let code = error.code();
    code == ERROR_NOT_READY.to_hresult() || code == ERROR_NO_MEDIA_IN_DRIVE.to_hresult()
}

fn describe(letter: char, root: &HSTRING) -> (Volume, bool) {
    let (mut label, mut system) = ([0u16; LONGEST], [0u16; LONGEST]);
    let mut serial = 0u32;
    let info = unsafe {
        GetVolumeInformationW(
            root,
            Some(&mut label),
            Some(&mut serial),
            None,
            None,
            Some(&mut system),
        )
    };
    let read = info.is_ok();
    let mut empty_slot = info.as_ref().err().is_some_and(is_empty_slot);
    let (mut total, mut free) = (0u64, 0u64);
    let sized = if read {
        let space = unsafe { GetDiskFreeSpaceExW(root, None, Some(&mut total), Some(&mut free)) };
        empty_slot |= space.as_ref().err().is_some_and(is_empty_slot);
        space.is_ok()
    } else {
        false
    };
    let volume = Volume::new()
        .with_root(format!("{letter}:/"))
        .with_label(text(&label))
        .with_file_system(text(&system))
        .with_serial(if read { format!("{serial:08X}") } else { String::new() })
        .with_total_bytes(sized.then_some(total))
        .with_free_bytes(sized.then_some(free));
    (volume, empty_slot)
}

fn text(buffer: &[u16]) -> String {
    let end = buffer.iter().position(|unit| *unit == 0).unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..end])
}

unsafe fn concerns_a_drive(what: WPARAM, about: LPARAM) -> bool {
    let moved = u32::try_from(what.0)
        .is_ok_and(|what| what == DBT_DEVICEARRIVAL || what == DBT_DEVICEREMOVECOMPLETE);
    if !moved || about.0 == 0 {
        return false;
    }
    let header = unsafe { (about.0 as *const DEV_BROADCAST_HDR).read_unaligned() };
    let flags = offset_of!(DEV_BROADCAST_VOLUME, dbcv_flags);
    if header.dbch_devicetype != DBT_DEVTYP_VOLUME
        || (header.dbch_size as usize) < flags + size_of::<DEV_BROADCAST_VOLUME_FLAGS>()
    {
        return false;
    }
    let flags = (about.0 as *const u8).wrapping_add(flags);
    let flags = unsafe { flags.cast::<DEV_BROADCAST_VOLUME_FLAGS>().read_unaligned() };
    flags.0 & DBTF_NET.0 == 0
}

#[cfg(test)]
mod tests {
    use std::sync::{Mutex, mpsc};

    use windows::Win32::UI::WindowsAndMessaging::{
        DBT_DEVNODES_CHANGED, DBT_DEVTYP_PORT, SendMessageW,
    };

    use super::*;

    fn about(kind: u32, flags: DEV_BROADCAST_VOLUME_FLAGS) -> DEV_BROADCAST_VOLUME {
        DEV_BROADCAST_VOLUME {
            dbcv_size: 18,
            dbcv_devicetype: kind,
            dbcv_unitmask: 1 << 4,
            dbcv_flags: flags,
            ..Default::default()
        }
    }

    #[test]
    fn only_a_drive_coming_or_going_is_told_until_the_watch_is_dropped() {
        let messages = Arc::new(Messages::default());
        let system = System {
            messages: Arc::clone(&messages),
        };
        let (give, take) = mpsc::channel();
        let give = Mutex::new(give);
        let watch = system
            .watch(Box::new(move || {
                let _ = give.lock().map(|give| give.send(()));
            }))
            .unwrap();
        let window = messages.open().unwrap();
        let tell = |what: u32, about: Option<&DEV_BROADCAST_VOLUME>| {
            let about = about.map_or(0, |about| std::ptr::from_ref(about) as isize);
            let what = WPARAM(what as usize);
            unsafe { SendMessageW(window.handle(), WM_DEVICECHANGE, Some(what), Some(LPARAM(about))) };
            take.try_iter().count()
        };
        let none = DEV_BROADCAST_VOLUME_FLAGS::default();
        let stick = about(DBT_DEVTYP_VOLUME.0, none);
        assert_eq!(tell(DBT_DEVICEARRIVAL, Some(&stick)), 1);
        assert_eq!(tell(DBT_DEVICEREMOVECOMPLETE, Some(&stick)), 1);
        assert_eq!(tell(DBT_DEVICEARRIVAL, Some(&about(DBT_DEVTYP_VOLUME.0, DBTF_NET))), 0);
        assert_eq!(tell(DBT_DEVICEARRIVAL, Some(&about(DBT_DEVTYP_PORT.0, none))), 0);
        assert_eq!(tell(DBT_DEVICEARRIVAL, None), 0);
        assert_eq!(tell(DBT_DEVNODES_CHANGED, None), 0);
        drop(window);
        drop(watch);
        assert!(!messages.is_running());
    }

    #[test]
    fn listing_names_each_drive_once_by_its_letter() {
        assert_eq!(letters(0b1_0100), ['C', 'E']);
        let system = System {
            messages: Arc::default(),
        };
        let found = system.external().unwrap();
        let mut roots: Vec<&str> = found.iter().map(|volume| volume.root.as_str()).collect();
        assert!(roots.iter().all(|root| root.len() == 3 && root.ends_with(":/")));
        roots.dedup();
        assert_eq!(roots.len(), found.len());
        assert_eq!(text(&[0x5907, 0x4efd, 0, 0x41]), "备份");
    }

    #[test]
    fn hotplug_nvme_and_locked_removable_drives_are_kept() {
        use windows::Win32::Foundation::{ERROR_ACCESS_DENIED, ERROR_UNRECOGNIZED_VOLUME};
        use windows::Win32::Storage::FileSystem::BusTypeSata;
        use windows::core::Error as WinError;

        assert_eq!(
            classify_bus(BusTypeUsb.0, false),
            Some(ExternalKind::WholeDevice)
        );
        assert_eq!(
            classify_bus(BusTypeNvme.0, true),
            Some(ExternalKind::WholeDevice)
        );
        assert_eq!(
            classify_bus(BusTypeSd.0, false),
            Some(ExternalKind::MediaCard)
        );
        assert_eq!(
            classify_bus(BusTypeMmc.0, false),
            Some(ExternalKind::MediaCard)
        );
        assert_eq!(classify_bus(BusTypeNvme.0, false), None);
        assert_eq!(classify_bus(BusTypeSata.0, true), None);
        assert!(is_empty_slot(&WinError::from_hresult(ERROR_NOT_READY.to_hresult())));
        assert!(is_empty_slot(&WinError::from_hresult(ERROR_NO_MEDIA_IN_DRIVE.to_hresult())));
        assert!(!is_empty_slot(&WinError::from_hresult(ERROR_ACCESS_DENIED.to_hresult())));
        assert!(!is_empty_slot(&WinError::from_hresult(ERROR_UNRECOGNIZED_VOLUME.to_hresult())));
        assert!(is_system_volume('C', Some('C'), Some(0), |_| Some(0)));
        assert!(is_system_volume('D', Some('C'), Some(0), |_| Some(0)));
        assert!(!is_system_volume('E', Some('C'), Some(0), |_| Some(1)));
        assert!(!is_system_volume('E', Some('C'), None, |_| None));
    }
}
