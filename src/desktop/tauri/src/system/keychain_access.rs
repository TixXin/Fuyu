use crate::user_error::UserError;

pub use fuyu_kernel::system::keychain_access::{KeychainAccess, KeychainLabel};

#[cfg(target_os = "macos")]
mod store {
    use super::{KeychainAccess, KeychainLabel};
    use crate::macos::keychain::{self, Access, GenericPassword};
    use crate::user_error::{credential, UserError};
    use fuyu_kernel::system::keychain_access::{describe, is_own_service, usable_label, KeychainItem, Progress, PROGRESS_EVENT};
    use tauri::{AppHandle, Emitter};

    fn own_items() -> Result<Vec<GenericPassword>, UserError> {
        let lane = crate::dev_lane::lane();
        keychain::generic_passwords(|service| is_own_service(service, lane)).map_err(credential::read)
    }

    fn waiting(items: &[GenericPassword]) -> Vec<bool> {
        keychain::access_without_prompts(items)
            .into_iter()
            .map(|access| access == Ok(Access::NeedsApproval))
            .collect()
    }

    fn summary(items: Vec<GenericPassword>) -> KeychainAccess {
        let lane = crate::dev_lane::lane();
        let flags = waiting(&items);
        let items: Vec<KeychainItem> = items
            .into_iter()
            .zip(flags)
            .map(|(item, needs_approval)| {
                let (kind, detail) = describe(&item.service, &item.account, lane);
                KeychainItem { service: item.service, account: item.account, kind, detail, label: item.label, needs_approval }
            })
            .collect();
        KeychainAccess { total: items.len(), needs_approval: items.iter().filter(|item| item.needs_approval).count(), items }
    }

    pub(super) fn status() -> Result<Option<KeychainAccess>, UserError> {
        Ok(Some(summary(own_items()?)))
    }

    fn relabel(items: &[GenericPassword], labels: &[KeychainLabel]) {
        let changes: Vec<(GenericPassword, String)> = items
            .iter()
            .filter_map(|item| {
                let wanted = labels.iter().find(|label| label.service == item.service && label.account == item.account)?;
                let label = usable_label(&wanted.label)?;
                (label != item.label).then(|| (item.clone(), label))
            })
            .collect();
        if !changes.is_empty() {
            let _ = keychain::relabel_without_prompts(&changes);
        }
    }

    pub(super) fn label(labels: Vec<KeychainLabel>) -> Result<Option<KeychainAccess>, UserError> {
        relabel(&own_items()?, &labels);
        status()
    }

    pub(super) fn approve(app: AppHandle, labels: Vec<KeychainLabel>) -> Result<Option<KeychainAccess>, UserError> {
        let items = own_items()?;
        let lane = crate::dev_lane::lane();
        let pending: Vec<&GenericPassword> = items.iter().zip(waiting(&items)).filter(|(_, waits)| *waits).map(|(item, _)| item).collect();
        for (index, item) in pending.iter().enumerate() {
            let (kind, detail) = describe(&item.service, &item.account, lane);
            let progress = Progress { index: index + 1, total: pending.len(), kind, detail };
            let _ = app.emit_to(crate::settings_window::WINDOW_LABEL, PROGRESS_EVENT, progress);
            if matches!(keychain::ask_for_access(item), Err(status) if keychain::is_user_cancel(status)) {
                break;
            }
        }
        relabel(&items, &labels);
        status()
    }
}

#[cfg(not(target_os = "macos"))]
mod store {
    use super::{KeychainAccess, KeychainLabel};
    use crate::user_error::UserError;
    use tauri::AppHandle;

    pub(super) fn status() -> Result<Option<KeychainAccess>, UserError> {
        Ok(None)
    }

    pub(super) fn label(_labels: Vec<KeychainLabel>) -> Result<Option<KeychainAccess>, UserError> {
        Ok(None)
    }

    pub(super) fn approve(_app: AppHandle, _labels: Vec<KeychainLabel>) -> Result<Option<KeychainAccess>, UserError> {
        Ok(None)
    }
}

fn joined(result: Result<Result<Option<KeychainAccess>, UserError>, tauri::Error>) -> Result<Option<KeychainAccess>, UserError> {
    result.map_err(|error| UserError::new("internal", "Something went wrong inside the island.").detail(error))?
}

#[tauri::command]
pub async fn get_keychain_access() -> Result<Option<KeychainAccess>, UserError> {
    joined(tauri::async_runtime::spawn_blocking(store::status).await)
}

#[tauri::command]
pub async fn label_keychain_items(labels: Vec<KeychainLabel>) -> Result<Option<KeychainAccess>, UserError> {
    joined(tauri::async_runtime::spawn_blocking(move || store::label(labels)).await)
}

#[tauri::command]
pub async fn approve_keychain_access(app: tauri::AppHandle, labels: Vec<KeychainLabel>) -> Result<Option<KeychainAccess>, UserError> {
    joined(tauri::async_runtime::spawn_blocking(move || store::approve(app, labels)).await)
}
