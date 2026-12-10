use std::{
    path::Path,
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex, PoisonError,
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use windows::{
    core::{factory, AgileReference, Interface, HSTRING},
    ApplicationModel::DataTransfer::{
        DataPackageOperation, DataRequestedEventArgs, DataTransferManager,
    },
    Foundation::TypedEventHandler,
    Storage::{IStorageItem, StorageFile, StorageFolder},
    Win32::{Foundation::HWND, UI::Shell::IDataTransferManagerInterop},
};
use windows_collections::IIterable;

use super::com::WinRtApartment;

const FOCUS_GUARD_MS: u64 = 1_500;

static ACTIVE_UNTIL_MS: AtomicU64 = AtomicU64::new(0);
static LAST_REGISTRATION: Mutex<Option<ShareRegistration>> = Mutex::new(None);

struct ShareRegistration {
    manager: AgileReference<DataTransferManager>,
    token: i64,
}

fn now_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| u64::try_from(duration.as_millis()).unwrap_or(u64::MAX))
        .unwrap_or(0)
}

pub(crate) fn is_active() -> bool {
    ACTIVE_UNTIL_MS.load(Ordering::SeqCst) > now_millis()
}

pub(crate) fn normalize_win_path(path: &str) -> String {
    path.replace('/', "\\")
}

pub(crate) fn share_title(paths: &[String]) -> String {
    let first = paths
        .first()
        .and_then(|path| Path::new(path).file_name())
        .map(|name| name.to_string_lossy().into_owned())
        .filter(|name| !name.is_empty());
    match (first, paths.len()) {
        (Some(name), 1) => name,
        (Some(name), count) if count > 1 => format!("{name} (+{})", count - 1),
        _ => "Fuyu".to_string(),
    }
}

pub(crate) fn load_storage_items(
    paths: &[String],
) -> Result<Vec<AgileReference<IStorageItem>>, String> {
    let _apartment = WinRtApartment::multithreaded()
        .map_err(|error| format!("Failed to initialize Windows Runtime: {error}"))?;
    let mut items = Vec::with_capacity(paths.len());
    for path in paths {
        let normalized = normalize_win_path(path);
        let hpath = HSTRING::from(&normalized);
        let item: IStorageItem = if Path::new(&normalized).is_dir() {
            StorageFolder::GetFolderFromPathAsync(&hpath)
                .map_err(|error| format!("Failed to prepare folder for sharing: {error}"))?
                .join()
                .map_err(|error| format!("Failed to load folder for sharing: {error}"))?
                .cast()
                .map_err(|error| format!("Failed to wrap folder for sharing: {error}"))?
        } else {
            StorageFile::GetFileFromPathAsync(&hpath)
                .map_err(|error| format!("Failed to prepare file for sharing: {error}"))?
                .join()
                .map_err(|error| format!("Failed to load file for sharing: {error}"))?
                .cast()
                .map_err(|error| format!("Failed to wrap file for sharing: {error}"))?
        };
        let agile = AgileReference::new(&item)
            .map_err(|error| format!("Failed to prepare item for sharing: {error}"))?;
        items.push(agile);
    }
    if items.is_empty() {
        return Err("No files were provided to share.".to_string());
    }
    Ok(items)
}

pub(crate) fn show_share_ui_on_main_thread(
    hwnd: HWND,
    title: String,
    items: Vec<AgileReference<IStorageItem>>,
) -> Result<(), String> {
    let interop = factory::<DataTransferManager, IDataTransferManagerInterop>()
        .map_err(|error| format!("Failed to open the Windows share service: {error}"))?;
    let manager: DataTransferManager = unsafe { interop.GetForWindow(hwnd) }
        .map_err(|error| format!("Failed to attach the share sheet to the window: {error}"))?;

    if let Some(previous) = LAST_REGISTRATION
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take()
    {
        if let Ok(previous_manager) = previous.manager.resolve() {
            let _ = previous_manager.RemoveDataRequested(previous.token);
        }
    }

    let handler = TypedEventHandler::new(
        move |_sender: windows::core::Ref<DataTransferManager>,
              args: windows::core::Ref<DataRequestedEventArgs>| {
            if let Some(args) = args.as_ref() {
                let request = args.Request()?;
                let data = request.Data()?;
                data.Properties()?.SetTitle(&HSTRING::from(&title))?;
                data.SetRequestedOperation(DataPackageOperation::Copy)?;
                let resolved: Vec<Option<IStorageItem>> = items
                    .iter()
                    .map(|item| item.resolve().map(Some))
                    .collect::<windows::core::Result<_>>()?;
                let iterable = IIterable::<IStorageItem>::from(resolved);
                data.SetStorageItemsReadOnly(&iterable)?;
            }
            Ok(())
        },
    );
    let token = manager
        .DataRequested(&handler)
        .map_err(|error| format!("Failed to prepare the Windows share sheet: {error}"))?;

    if let Ok(agile_manager) = AgileReference::new(&manager) {
        *LAST_REGISTRATION.lock().unwrap_or_else(PoisonError::into_inner) =
            Some(ShareRegistration { manager: agile_manager, token });
    }

    ACTIVE_UNTIL_MS.store(
        now_millis().saturating_add(Duration::from_millis(FOCUS_GUARD_MS).as_millis() as u64),
        Ordering::SeqCst,
    );

    unsafe { interop.ShowShareUIForWindow(hwnd) }
        .map_err(|error| format!("Failed to show the Windows share sheet: {error}"))
}

#[cfg(test)]
mod tests {
    use super::{normalize_win_path, share_title};

    #[test]
    fn windows_share_paths_use_backslashes() {
        assert_eq!(normalize_win_path("C:/Users/me/demo.pdf"), r"C:\Users\me\demo.pdf");
        assert_eq!(normalize_win_path(r"\\nas\share\a.txt"), r"\\nas\share\a.txt");
    }

    #[test]
    fn share_title_uses_first_file_name_and_extra_count() {
        assert_eq!(share_title(&[r"C:\Work\report.pdf".to_string()]), "report.pdf");
        assert_eq!(
            share_title(&[r"C:\Work\a.png".to_string(), r"C:\Work\b.png".to_string()]),
            "a.png (+1)"
        );
        assert_eq!(share_title(&[]), "Fuyu");
    }
}
