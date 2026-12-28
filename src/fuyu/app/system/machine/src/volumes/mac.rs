use std::{
    ffi::{CStr, OsStr, c_char, c_int, c_void},
    os::unix::ffi::OsStrExt,
    path::Path,
    ptr::NonNull,
};

use app_system_base::{Error, Result, subscription::Subscription};
use fuyu_system_machine::volumes::Volume;
use objc2_app_kit::NSWorkspace;
use objc2_core_foundation::{CFArray, CFBoolean, CFDictionary, CFRetained, CFString, CFType};
use objc2_foundation::{NSString, NSURL};

use super::{Bays, Report};

#[cfg(test)]
mod tests;

const MOUNTS: &str = "/Volumes";
const ON_THE_BUS: [&str; 2] = ["USB", "Thunderbolt"];
const NOT_A_DRIVE: [&str; 2] = ["Disk Image", "Virtual Interface"];
const MEMORY_CARD: &str = "Secure Digital";
const DEVICE: &CStr = c"/dev/";

type Session = CFRetained<CFType>;
type Description = CFDictionary<CFString, CFType>;
type Changed = unsafe extern "C" fn(*const CFType, *const CFArray, *mut c_void);
type Gone = unsafe extern "C" fn(*const CFType, *mut c_void);

#[link(name = "DiskArbitration", kind = "framework")]
unsafe extern "C" {
    static kDADiskDescriptionWatchVolumePath: *const CFArray;
    fn DASessionCreate(allocator: *const c_void) -> *mut CFType;
    fn DASessionSetDispatchQueue(session: *const CFType, queue: *mut c_void);
    fn DADiskCreateFromBSDName(
        allocator: *const c_void,
        session: *const CFType,
        name: *const c_char,
    ) -> *mut CFType;
    fn DADiskCopyDescription(disk: *const CFType) -> *mut Description;
    fn DARegisterDiskDescriptionChangedCallback(
        session: *const CFType,
        wanted: *const c_void,
        watch: *const CFArray,
        told: Changed,
        context: *mut c_void,
    );
    fn DARegisterDiskDisappearedCallback(
        session: *const CFType,
        wanted: *const c_void,
        told: Gone,
        context: *mut c_void,
    );
    fn DAUnregisterCallback(session: *const CFType, told: *const c_void, context: *mut c_void);
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFGetTypeID(value: *const c_void) -> usize;
    fn CFUUIDGetTypeID() -> usize;
    fn CFUUIDCreateString(allocator: *const c_void, uuid: *const CFType) -> *mut CFString;
}

unsafe extern "C" {
    fn dispatch_queue_create(label: *const c_char, kind: *const c_void) -> *mut c_void;
    fn dispatch_async_f(
        queue: *mut c_void,
        context: *mut c_void,
        work: unsafe extern "C" fn(*mut c_void),
    );
    fn dispatch_release(object: *mut c_void);
}

#[derive(Debug, Clone, Default, PartialEq)]
struct Facts {
    name: String,
    file_system: String,
    uuid: String,
    protocol: String,
    internal: Option<bool>,
    removable: bool,
    network: bool,
}

impl Facts {
    fn is_external(&self) -> bool {
        let protocol = self.protocol.as_str();
        if self.network || NOT_A_DRIVE.contains(&protocol) {
            return false;
        }
        match self.internal {
            Some(true) => self.removable && protocol == MEMORY_CARD,
            Some(false) => true,
            None => self.removable || ON_THE_BUS.contains(&protocol),
        }
    }
}

fn value(description: &Description, key: &str) -> Option<CFRetained<CFType>> {
    description.get(&CFString::from_str(key))
}

fn text(description: &Description, key: &str) -> String {
    let found = value(description, key);
    let text = found.as_ref().and_then(|found| found.downcast_ref::<CFString>());
    text.map(|text| text.to_string().trim().to_owned()).unwrap_or_default()
}

fn flag(description: &Description, key: &str) -> Option<bool> {
    Some(value(description, key)?.downcast_ref::<CFBoolean>()?.as_bool())
}

fn spelled(kind: &str) -> &str {
    match kind {
        "apfs" => "APFS",
        "exfat" => "exFAT",
        "hfs" => "HFS+",
        "msdos" => "FAT",
        "ntfs" => "NTFS",
        other => other,
    }
}

fn uuid(description: &Description) -> Option<String> {
    let uuid = value(description, "DAVolumeUUID")?;
    unsafe {
        if CFGetTypeID((&raw const *uuid).cast()) != CFUUIDGetTypeID() {
            return None;
        }
        let text = NonNull::new(CFUUIDCreateString(std::ptr::null(), &*uuid))?;
        Some(CFRetained::from_raw(text).to_string())
    }
}

fn facts(disk: *const CFType) -> Option<Facts> {
    let description = NonNull::new(unsafe { DADiskCopyDescription(disk) })?;
    let description = unsafe { CFRetained::from_raw(description) };
    Some(Facts {
        name: text(&description, "DAVolumeName"),
        file_system: spelled(&text(&description, "DAVolumeKind")).to_owned(),
        uuid: uuid(&description).unwrap_or_default(),
        protocol: text(&description, "DADeviceProtocol"),
        internal: flag(&description, "DADeviceInternal"),
        removable: flag(&description, "DAMediaRemovable") == Some(true)
            || flag(&description, "DAMediaEjectable") == Some(true),
        network: flag(&description, "DAVolumeNetwork") == Some(true),
    })
}

fn session() -> Result<Session> {
    NonNull::new(unsafe { DASessionCreate(std::ptr::null()) })
        .map(|session| unsafe { CFRetained::from_raw(session) })
        .ok_or_else(|| Error::failed("macOS does not tell about its disks"))
}

fn mounted() -> Result<Vec<libc::statfs>> {
    let count = unsafe { libc::getfsstat(std::ptr::null_mut(), 0, libc::MNT_NOWAIT) };
    let room = usize::try_from(count).map_err(|_| Error::failed("macOS does not list its disks"))?;
    let mut all: Vec<libc::statfs> = vec![unsafe { std::mem::zeroed() }; room + 8];
    let bytes = c_int::try_from(all.len() * size_of::<libc::statfs>()).unwrap_or(c_int::MAX);
    let found = unsafe { libc::getfsstat(all.as_mut_ptr(), bytes, libc::MNT_NOWAIT) };
    let found = usize::try_from(found).map_err(|_| Error::failed("macOS does not list its disks"))?;
    all.truncate(found);
    Ok(all)
}

fn is_shown(root: &Path, flags: u32) -> bool {
    let name = root.file_name().map(OsStr::as_bytes).unwrap_or_default();
    root.parent() == Some(Path::new(MOUNTS))
        && !name.starts_with(b".")
        && flags & libc::MNT_DONTBROWSE as u32 == 0
}

fn disk_facts(session: &Session, mount: &libc::statfs) -> Option<Facts> {
    let device = unsafe { CStr::from_ptr(mount.f_mntfromname.as_ptr()) };
    if !device.to_bytes().starts_with(DEVICE.to_bytes()) {
        return None;
    }
    let disk =
        unsafe { DADiskCreateFromBSDName(std::ptr::null(), &**session, device.as_ptr()) };
    let disk = unsafe { CFRetained::from_raw(NonNull::new(disk)?) };
    facts(&*disk)
}

fn root(mount: &libc::statfs) -> &Path {
    let path = unsafe { CStr::from_ptr(mount.f_mntonname.as_ptr()) };
    Path::new(OsStr::from_bytes(path.to_bytes()))
}

fn volume(root: &Path, mount: &libc::statfs, facts: Facts) -> Option<Volume> {
    let block = u64::from(mount.f_bsize);
    let total = mount.f_blocks.saturating_mul(block);
    Some(Volume::new()
        .with_root(root.to_str()?.to_owned())
        .with_label(facts.name)
        .with_file_system(facts.file_system)
        .with_serial(facts.uuid)
        .with_total_bytes((total > 0).then_some(total))
        .with_free_bytes((total > 0).then(|| mount.f_bavail.saturating_mul(block))))
}

type Wanted = fn(&Facts) -> bool;

struct Ear {
    wanted: Wanted,
    report: Report,
}

impl Ear {
    fn heard(&self, disk: *const CFType) {
        if facts(disk).is_none_or(|facts| (self.wanted)(&facts)) {
            (self.report)();
        }
    }
}

unsafe extern "C" fn changed(disk: *const CFType, _: *const CFArray, ear: *mut c_void) {
    unsafe { &*ear.cast::<Ear>() }.heard(disk);
}

unsafe extern "C" fn gone(disk: *const CFType, ear: *mut c_void) {
    unsafe { &*ear.cast::<Ear>() }.heard(disk);
}

unsafe extern "C" fn forget(ear: *mut c_void) {
    drop(unsafe { Box::from_raw(ear.cast::<Ear>()) });
}

struct Watch {
    session: Session,
    queue: *mut c_void,
    ear: *mut c_void,
}

unsafe impl Send for Watch {}

impl Watch {
    fn start(wanted: Wanted, report: Report) -> Result<Self> {
        let session = session()?;
        let queue = unsafe { dispatch_queue_create(c"fuyu-disks".as_ptr(), std::ptr::null()) };
        if queue.is_null() {
            return Err(Error::failed("macOS cannot tell about its disks"));
        }
        let ear = Box::into_raw(Box::new(Ear { wanted, report })).cast::<c_void>();
        let every = std::ptr::null();
        unsafe {
            DARegisterDiskDescriptionChangedCallback(
                &*session,
                every,
                kDADiskDescriptionWatchVolumePath,
                changed,
                ear,
            );
            DARegisterDiskDisappearedCallback(&*session, every, gone, ear);
            DASessionSetDispatchQueue(&*session, queue);
        }
        Ok(Self {
            session,
            queue,
            ear,
        })
    }

    fn stop(self) {
        unsafe {
            DAUnregisterCallback(&*self.session, changed as *const c_void, self.ear);
            DAUnregisterCallback(&*self.session, gone as *const c_void, self.ear);
            DASessionSetDispatchQueue(&*self.session, std::ptr::null_mut());
            dispatch_async_f(self.queue, self.ear, forget);
            dispatch_release(self.queue);
        }
    }
}

pub struct System;

fn whole_disk(mount: &libc::statfs) -> Option<String> {
    let device = unsafe { CStr::from_ptr(mount.f_mntfromname.as_ptr()) };
    let name = device.to_bytes().strip_prefix(DEVICE.to_bytes())?;
    let digits = name.strip_prefix(b"disk")?;
    let count = digits.iter().take_while(|byte| byte.is_ascii_digit()).count();
    (count > 0).then(|| String::from_utf8_lossy(&name[..b"disk".len() + count]).into_owned())
}

fn holds_the_system(mount: &libc::statfs, all: &[libc::statfs]) -> Result<bool> {
    let system = all
        .iter()
        .find(|one| root(one) == Path::new("/"))
        .and_then(whole_disk)
        .ok_or_else(|| Error::failed("macOS does not tell which disk it runs on"))?;
    Ok(root(mount) == Path::new("/") || whole_disk(mount).is_some_and(|disk| disk == system))
}

impl Bays for System {
    fn eject(&self, wanted: &str) -> Result<()> {
        let trimmed = wanted.trim_end_matches('/');
        let wanted = Path::new(if trimmed.is_empty() { "/" } else { trimmed });
        let session = session()?;
        let all = mounted()?;
        let mount = all
            .iter()
            .find(|mount| root(mount) == wanted)
            .ok_or_else(|| Error::not_found("no external drive is there"))?;
        if holds_the_system(mount, &all)? {
            return Err(Error::protected("the drive macOS runs on is not taken out"));
        }
        let external = is_shown(wanted, mount.f_flags)
            && disk_facts(&session, mount).is_some_and(|facts| facts.is_external());
        let text = wanted.to_str().filter(|_| external);
        let text = text.ok_or_else(|| Error::protected("that is not an external drive"))?;
        let url = NSURL::fileURLWithPath(&NSString::from_str(text));
        NSWorkspace::sharedWorkspace()
            .unmountAndEjectDeviceAtURL_error(&url)
            .map_err(|error| Error::busy(error.localizedDescription().to_string()))
    }

    fn external(&self) -> Result<Vec<Volume>> {
        let session = session()?;
        let one = |mount: &libc::statfs| {
            let root = root(mount);
            if !is_shown(root, mount.f_flags) {
                return None;
            }
            let facts = disk_facts(&session, mount).filter(Facts::is_external)?;
            volume(root, mount, facts)
        };
        Ok(mounted()?.iter().filter_map(one).collect())
    }

    fn watch(&self, report: Report) -> Result<Subscription> {
        let watch = Watch::start(Facts::is_external, report)?;
        Ok(Subscription::new(move || watch.stop()))
    }
}
