use std::{
    any::Any,
    collections::HashMap,
    ffi::c_void,
    marker::PhantomData,
    path::{Path, PathBuf},
    ptr,
    sync::atomic::{AtomicBool, Ordering},
    thread,
};

use app_system_base::{Error, OsResultExt, Result, os_error, path::to_slash};
use fuyu_system_desktop::apps::Source;
use windows::{
    ApplicationModel::PackageCatalog,
    Foundation::TypedEventHandler,
    Win32::{
        Foundation::{ERROR_NOT_FOUND, HANDLE, LPARAM},
        Globalization::{
            LCMAP_SORTKEY, LCMapStringEx, LINGUISTIC_IGNORECASE, SORT_DIGITSASNUMBERS,
        },
        Storage::{
            EnhancedStorage::PKEY_AppUserModel_ID,
            FileSystem::{
                FILE_NOTIFY_CHANGE_DIR_NAME, FILE_NOTIFY_CHANGE_FILE_NAME,
                FILE_NOTIFY_CHANGE_LAST_WRITE, FindCloseChangeNotification,
                FindFirstChangeNotificationW, FindNextChangeNotification,
            },
        },
        System::{
            Com::{
                CLSCTX_ALL, CLSCTX_INPROC_SERVER, COINIT, COINIT_APARTMENTTHREADED,
                COINIT_DISABLE_OLE1DDE, COINIT_MULTITHREADED, CoAllowSetForegroundWindow,
                CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, IPersistFile,
                STGM_READ, StructuredStorage::PropVariantToStringAlloc,
            },
            Threading::{
                CloseThreadpoolWait, CreateThreadpoolWait, PTP_CALLBACK_INSTANCE, PTP_WAIT,
                SetThreadpoolWait, WaitForThreadpoolWaitCallbacks,
            },
        },
        UI::{
            Shell::{
                AO_NONE, ApplicationActivationManager, BHID_EnumItems, FOLDERID_AppsFolder,
                FOLDERID_CommonPrograms, FOLDERID_Programs, IApplicationActivationManager,
                IEnumShellItems, IShellItem, IShellLinkW, KF_FLAG_DEFAULT,
                PropertiesSystem::IPropertyStore, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC,
                SHCreateItemFromParsingName, SHELLEXECUTEINFOW, SHGetKnownFolderItem,
                SHGetKnownFolderPath, SHGetNameFromIDList, SIGDN, SIGDN_DESKTOPABSOLUTEPARSING,
                SIGDN_NORMALDISPLAY, SIGDN_PARENTRELATIVEPARSING, ShellExecuteExW, ShellLink,
            },
            WindowsAndMessaging::SW_SHOWNORMAL,
        },
    },
    core::{GUID, HRESULT, HSTRING, Interface, PCWSTR, PWSTR, RuntimeType},
};

use super::{
    Found, Ring, STORE, Shelf, Target,
    tidy::{Walked, extension_of, walk},
};
use crate::apps::System;

const SHORTCUTS: [&str; 3] = ["lnk", "url", "appref-ms"];
const AT_ONCE: usize = 64;
const HASH_LETTERS: usize = 13;
const LINK_UNITS: usize = 4096;

impl Shelf for System {
    fn found(&self) -> Result<Vec<Found>> {
        apart(|| {
            let mut found = store_apps();
            for root in roots() {
                found.extend(shortcuts(&root));
            }
            Ok(found)
        })
    }

    fn order(&self, name: &str) -> Vec<u8> {
        let name: Vec<u16> = name.encode_utf16().collect();
        let how = LCMAP_SORTKEY | LINGUISTIC_IGNORECASE.0 | SORT_DIGITSASNUMBERS.0;
        let key = |into: Option<&mut [u16]>| {
            let written =
                unsafe { LCMapStringEx(PCWSTR::null(), how, &name, into, None, None, LPARAM(0)) };
            usize::try_from(written).unwrap_or(0)
        };
        if name.is_empty() {
            return Vec::new();
        }
        let mut units = vec![0u16; key(None)];
        let written = key(Some(&mut units));
        let bytes = units.iter().flat_map(|unit| unit.to_le_bytes());
        bytes.take(written).collect()
    }

    fn launch(&self, target: &Target) -> Result<()> {
        apart(|| match target {
            Target::App(id) if is_packaged(id) => activate(id),
            Target::App(id) => execute(&HSTRING::from(format!("{STORE}{id}")), None),
            Target::File(path) => {
                let name = path.to_string_lossy();
                let bare = extension_of(&name, &["exe"]).is_some();
                let folder = path.parent().filter(|_| bare);
                execute(&HSTRING::from(path.as_os_str()), folder)
            }
        })
    }

    fn watch(&self, ring: Ring) -> Box<dyn Any> {
        let apartment = Apartment::enter(COINIT_MULTITHREADED);
        let folders: Vec<_> = roots()
            .iter()
            .filter_map(|root| FolderWatch::open(root, &ring))
            .collect();
        Box::new((PackageWatch::open(&ring).ok(), folders, apartment))
    }
}

struct Apartment(bool, PhantomData<*const ()>);

impl Apartment {
    fn enter(kind: COINIT) -> Self {
        Self(unsafe { CoInitializeEx(None, kind) }.is_ok(), PhantomData)
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() };
        }
    }
}

fn apart<T: Send>(work: impl FnOnce() -> Result<T> + Send) -> Result<T> {
    thread::scope(|scope| {
        thread::Builder::new()
            .name("fuyu-shell".into())
            .spawn_scoped(scope, || {
                let _apartment =
                    Apartment::enter(COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
                work()
            })
            .map_err(|error| Error::failed(error.to_string()))?
            .join()
            .unwrap_or_else(|_| Err(Error::failed("asking the shell stopped unexpectedly")))
    })
}

fn roots() -> Vec<PathBuf> {
    [FOLDERID_CommonPrograms, FOLDERID_Programs]
        .iter()
        .filter_map(|folder: &GUID| {
            unsafe { SHGetKnownFolderPath(folder, KF_FLAG_DEFAULT, None) }.ok()
        })
        .map(|path| PathBuf::from(taken(path)))
        .collect()
}

fn store_apps() -> Vec<Found> {
    let folder = unsafe { SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None) };
    folder.map_or_else(|_| Vec::new(), |folder| each(&folder, store_app))
}

fn shortcuts(root: &Path) -> Vec<Found> {
    let mut shown = HashMap::new();
    let mut found = Vec::new();
    for one in walk(root, &SHORTCUTS, false) {
        let folder = one.path.parent().unwrap_or(root).to_owned();
        let names = shown
            .entry(folder)
            .or_insert_with_key(|folder| shown_names(folder));
        let file = one.path.file_name().unwrap_or_default().to_string_lossy();
        let name = names.get(file.as_ref()).cloned();
        found.push(shortcut(one, name));
    }
    found
}

fn shown_names(folder: &Path) -> HashMap<String, String> {
    let path = HSTRING::from(folder.as_os_str());
    let folder = unsafe { SHCreateItemFromParsingName(&path, None) };
    let named = |item: &IShellItem| {
        let file = display(item, SIGDN_PARENTRELATIVEPARSING)?;
        let name = display(item, SIGDN_NORMALDISPLAY)?;
        let cut = extension_of(&name, &SHORTCUTS).map_or(0, |extension| extension.len() + 1);
        Some((file, name[..name.len() - cut].to_owned()))
    };
    let names = folder.map_or_else(|_| Vec::new(), |folder| each(&folder, named));
    names.into_iter().collect()
}

fn each<T>(folder: &IShellItem, read: impl Fn(&IShellItem) -> Option<T>) -> Vec<T> {
    let entries: windows::core::Result<IEnumShellItems> =
        unsafe { folder.BindToHandler(None, &BHID_EnumItems) };
    let Ok(entries) = entries else {
        return Vec::new();
    };
    let mut found = Vec::new();
    loop {
        let mut items: [Option<IShellItem>; AT_ONCE] = [const { None }; AT_ONCE];
        let mut given = 0;
        let asked = unsafe { entries.Next(&mut items, Some(&mut given)) };
        found.extend(items.iter().flatten().filter_map(&read));
        if asked.is_err() || given == 0 {
            return found;
        }
    }
}

fn store_app(item: &IShellItem) -> Option<Found> {
    let id = display(item, SIGDN_PARENTRELATIVEPARSING)?;
    let package = package_of(&id)?;
    let short = package.rsplit('.').next().unwrap_or(package).to_owned();
    Some(Found {
        name: display(item, SIGDN_NORMALDISPLAY)?,
        path: format!("{STORE}{id}"),
        folder: String::new(),
        source: Source::Store,
        file: short,
        program: None,
        same: Some(id),
    })
}

fn shortcut(walked: Walked, name: Option<String>) -> Found {
    let link = Link::read(&walked.path).unwrap_or_default();
    let packaged = [
        link.id.as_str(),
        in_apps_folder(&link.target),
        in_apps_folder(&link.arguments),
    ];
    let same = match packaged.into_iter().find(|id| is_packaged(id)) {
        Some(id) => Some(id.to_owned()),
        None => (!link.target.is_empty()).then(|| format!("{}\0{}", link.target, link.arguments)),
    };
    let file = link.target.rsplit('\\').next().unwrap_or_default();
    let program = extension_of(file, &["exe"])
        .filter(|_| link.arguments.is_empty())
        .map(|extension| file[..file.len() - extension.len() - 1].to_owned());
    Found {
        name: name.unwrap_or_else(|| walked.stem.clone()),
        path: to_slash(&walked.path),
        folder: walked.folder,
        source: Source::StartMenu,
        file: walked.stem,
        program,
        same,
    }
}

#[derive(Default)]
struct Link {
    target: String,
    arguments: String,
    id: String,
}

impl Link {
    fn read(path: &Path) -> Option<Self> {
        extension_of(&path.to_string_lossy(), &["lnk"])?;
        let read = || -> windows::core::Result<Self> {
            let link: IShellLinkW =
                unsafe { CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER) }?;
            let file: IPersistFile = link.cast()?;
            unsafe { file.Load(&HSTRING::from(path.as_os_str()), STGM_READ) }?;
            let mut units = vec![0u16; LINK_UNITS];
            let _ = unsafe { link.GetPath(&mut units, ptr::null_mut(), 0) };
            let target = Some(until_null(&units)).filter(|target| !target.is_empty());
            units.fill(0);
            let _ = unsafe { link.GetArguments(&mut units) };
            Ok(Self {
                target: target.or_else(|| parsing_name(&link)).unwrap_or_default(),
                arguments: until_null(&units),
                id: app_id(&link).unwrap_or_default(),
            })
        };
        read().ok()
    }
}

fn parsing_name(link: &IShellLinkW) -> Option<String> {
    let place = unsafe { link.GetIDList() }
        .ok()
        .filter(|place| !place.is_null())?;
    let name = unsafe { SHGetNameFromIDList(place, SIGDN_DESKTOPABSOLUTEPARSING) };
    unsafe { CoTaskMemFree(Some(place.cast_const().cast())) };
    name.ok().map(taken)
}

fn app_id(link: &IShellLinkW) -> Option<String> {
    let store: IPropertyStore = link.cast().ok()?;
    let value = unsafe { store.GetValue(&PKEY_AppUserModel_ID) }.ok()?;
    unsafe { PropVariantToStringAlloc(&value) }.ok().map(taken)
}

fn until_null(units: &[u16]) -> String {
    let end = units.iter().position(|unit| *unit == 0);
    String::from_utf16_lossy(&units[..end.unwrap_or(units.len())])
}

fn in_apps_folder(text: &str) -> &str {
    text.trim()
        .trim_matches('"')
        .rsplit('\\')
        .next()
        .unwrap_or(text)
}

fn is_packaged(id: &str) -> bool {
    package_of(id).is_some()
}

fn package_of(id: &str) -> Option<&str> {
    let (family, app) = id.split_once('!')?;
    let (package, hash) = family.rsplit_once('_')?;
    let hashed =
        hash.len() == HASH_LETTERS && hash.chars().all(|letter| letter.is_ascii_alphanumeric());
    (hashed && !app.is_empty() && !package.is_empty() && !package.contains(['\\', '/']))
        .then_some(package)
}

fn display(item: &IShellItem, how: SIGDN) -> Option<String> {
    let name = unsafe { item.GetDisplayName(how) }.ok()?;
    Some(taken(name).trim().to_owned()).filter(|name| !name.is_empty())
}

fn taken(text: PWSTR) -> String {
    if text.is_null() {
        return String::new();
    }
    let owned = String::from_utf16_lossy(unsafe { text.as_wide() });
    unsafe { CoTaskMemFree(Some(text.0.cast())) };
    owned
}

fn activate(id: &str) -> Result<()> {
    let manager: IApplicationActivationManager =
        unsafe { CoCreateInstance(&ApplicationActivationManager, None, CLSCTX_ALL) }.os()?;
    let _ = unsafe { CoAllowSetForegroundWindow(&manager, None) };
    let started =
        unsafe { manager.ActivateApplication(&HSTRING::from(id), PCWSTR::null(), AO_NONE) };
    started.map(drop).map_err(|error| {
        if error.code() == HRESULT::from_win32(ERROR_NOT_FOUND.0) {
            Error::not_found(format!("{id} is not installed"))
        } else {
            os_error(error)
        }
    })
}

fn execute(what: &HSTRING, folder: Option<&Path>) -> Result<()> {
    let folder = folder.map(|folder| HSTRING::from(folder.as_os_str()));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        lpFile: PCWSTR(what.as_ptr()),
        lpDirectory: folder
            .as_ref()
            .map_or(PCWSTR::null(), |folder| PCWSTR(folder.as_ptr())),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    unsafe { ShellExecuteExW(&mut info) }.os()
}

fn told<A: RuntimeType + 'static>(ring: &Ring) -> TypedEventHandler<PackageCatalog, A> {
    let ring = Ring::clone(ring);
    TypedEventHandler::new(move |_, _| {
        ring();
        Ok(())
    })
}

struct PackageWatch {
    catalog: PackageCatalog,
    tokens: [i64; 4],
}

impl PackageWatch {
    fn open(ring: &Ring) -> windows::core::Result<Self> {
        let catalog = PackageCatalog::OpenForCurrentUser()?;
        let tokens = [
            catalog.PackageInstalling(&told(ring))?,
            catalog.PackageUpdating(&told(ring))?,
            catalog.PackageUninstalling(&told(ring))?,
            catalog.PackageStatusChanged(&told(ring))?,
        ];
        Ok(Self { catalog, tokens })
    }
}

impl Drop for PackageWatch {
    fn drop(&mut self) {
        let _ = self.catalog.RemovePackageInstalling(self.tokens[0]);
        let _ = self.catalog.RemovePackageUpdating(self.tokens[1]);
        let _ = self.catalog.RemovePackageUninstalling(self.tokens[2]);
        let _ = self.catalog.RemovePackageStatusChanged(self.tokens[3]);
    }
}

struct Told {
    notify: HANDLE,
    ring: Ring,
    closing: AtomicBool,
}

struct FolderWatch {
    told: *mut Told,
    wait: PTP_WAIT,
}

impl FolderWatch {
    fn open(root: &Path, ring: &Ring) -> Option<Self> {
        let filter = FILE_NOTIFY_CHANGE_FILE_NAME
            | FILE_NOTIFY_CHANGE_DIR_NAME
            | FILE_NOTIFY_CHANGE_LAST_WRITE;
        let path = HSTRING::from(root.as_os_str());
        let notify = unsafe { FindFirstChangeNotificationW(&path, true, filter) }.ok()?;
        let told = Box::into_raw(Box::new(Told {
            notify,
            ring: Ring::clone(ring),
            closing: AtomicBool::new(false),
        }));
        let wait = unsafe { CreateThreadpoolWait(Some(folder_changed), Some(told.cast()), None) };
        let Ok(wait) = wait else {
            drop(unsafe { Box::from_raw(told) });
            let _ = unsafe { FindCloseChangeNotification(notify) };
            return None;
        };
        unsafe { SetThreadpoolWait(wait, Some(notify), None) };
        Some(Self { told, wait })
    }
}

impl Drop for FolderWatch {
    fn drop(&mut self) {
        unsafe {
            (*self.told).closing.store(true, Ordering::SeqCst);
            WaitForThreadpoolWaitCallbacks(self.wait, true);
            SetThreadpoolWait(self.wait, None, None);
            WaitForThreadpoolWaitCallbacks(self.wait, true);
            CloseThreadpoolWait(self.wait);
            let told = Box::from_raw(self.told);
            let _ = FindCloseChangeNotification(told.notify);
        }
    }
}

unsafe extern "system" fn folder_changed(
    _: PTP_CALLBACK_INSTANCE,
    told: *mut c_void,
    wait: PTP_WAIT,
    _: u32,
) {
    let told = unsafe { &*told.cast_const().cast::<Told>() };
    if told.closing.load(Ordering::SeqCst) {
        return;
    }
    if unsafe { FindNextChangeNotification(told.notify) }.is_ok() {
        unsafe { SetThreadpoolWait(wait, Some(told.notify), None) };
    }
    (told.ring)();
}

#[cfg(test)]
mod tests {
    use std::{sync::mpsc, time::Duration};

    use app_system_base::test_dir::TestDir;

    use super::*;

    const PATIENCE: Duration = Duration::from_secs(10);

    #[test]
    fn a_change_anywhere_below_a_folder_rings_until_the_watch_is_dropped() {
        let dir = TestDir::new("apps-watch");
        std::fs::create_dir(dir.join("Tools")).unwrap();
        let (give, take) = mpsc::channel();
        let ring: Ring = std::sync::Arc::new(move || give.send(()).unwrap());
        let watch = FolderWatch::open(dir.path(), &ring).expect("a watch");
        for name in ["Tools/one.lnk", "two.lnk"] {
            while take.recv_timeout(Duration::from_millis(300)).is_ok() {}
            std::fs::write(dir.join(name), "x").unwrap();
            assert!(take.recv_timeout(PATIENCE).is_ok(), "{name}");
        }
        drop(watch);
        drop(ring);
        while take.try_recv().is_ok() {}
        assert_eq!(take.try_recv(), Err(mpsc::TryRecvError::Disconnected));
        assert!(
            FolderWatch::open(&dir.join("gone"), &(std::sync::Arc::new(|| {}) as Ring)).is_none()
        );
    }

    #[test]
    fn a_package_is_told_from_other_app_ids() {
        assert_eq!(package_of("A.Calc_8wekyb3d8bbwe!App"), Some("A.Calc"));
        for id in [
            "Chrome",
            "Foo!Bar",
            "Foo_short!App",
            "Foo_8wekyb3d8bbwe",
            "Foo_8wekyb3d8bbwe!",
            r"{6D809377-6AF0-444B-8957-A3773F02200E}\Foo_8wekyb3d8bbwe!App",
        ] {
            assert!(!is_packaged(id), "{id}");
        }
    }

    #[test]
    fn names_are_ordered_by_the_system_without_regard_to_case_and_with_numbers_as_numbers() {
        let mut names = ["app 10", "Zed", "App 9", "app 2", "beta"];
        names.sort_by_cached_key(|name| System.order(name));
        assert_eq!(names, ["app 2", "App 9", "app 10", "beta", "Zed"]);
        assert!(System.order("").is_empty());
    }

    #[test]
    fn this_computer_can_be_listed_and_watched() {
        let found = System.found().unwrap();
        assert!(
            found
                .iter()
                .all(|one| !one.name.is_empty() && !one.path.is_empty())
        );
        let ring: Ring = std::sync::Arc::new(|| {});
        drop(System.watch(ring));
    }

    #[test]
    #[ignore = "reads what is installed on this computer and prints how much there is"]
    fn how_long_listing_takes() {
        let ring: Ring = std::sync::Arc::new(|| {});
        let _apartment = Apartment::enter(COINIT_MULTITHREADED);
        println!(
            "packages can be watched: {}",
            PackageWatch::open(&ring).is_ok()
        );
        let library = crate::apps::installed::Library::new(
            std::sync::Arc::new(System),
            app_system_base::trace::silent(),
        );
        for _ in 0..3 {
            let began = std::time::Instant::now();
            let found = System.found().unwrap().len();
            let raw = began.elapsed();
            let began = std::time::Instant::now();
            let installed = library.installed().unwrap();
            let store = installed
                .iter()
                .filter(|one| one.source == Source::Store)
                .count();
            println!(
                "{found} found in {raw:?}; {} kept in {:?}, {store} from the store, {} named otherwise, {} bytes",
                installed.len(),
                began.elapsed(),
                installed
                    .iter()
                    .filter(|one| !one.aliases.is_empty())
                    .count(),
                serde_json::to_vec(&installed).unwrap().len(),
            );
        }
    }
}
