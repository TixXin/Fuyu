use crate::user_error::UserError;
use serde::Serialize;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub struct KeychainAccess {
    total: usize,
    needs_approval: usize,
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) fn is_own_service(service: &str, lane: Option<u32>) -> bool {
    let prefix = match lane {
        Some(lane) => format!("{}.", crate::dev_lane::identifier(lane)),
        None => format!("{}.", crate::rename_migration::NEW_IDENTIFIER),
    };
    let Some(rest) = service.strip_prefix(&prefix) else {
        return false;
    };
    !rest.is_empty() && (lane.is_some() || !(rest.starts_with("lane-") || rest.starts_with("verification.")))
}

#[cfg(target_os = "macos")]
mod store {
    use super::{is_own_service, KeychainAccess};
    use crate::macos::keychain::{self, Access, GenericPassword};
    use crate::user_error::{credential, UserError};

    fn own_items() -> Result<Vec<GenericPassword>, UserError> {
        let lane = crate::dev_lane::lane();
        keychain::generic_passwords(|service| is_own_service(service, lane)).map_err(credential::read)
    }

    fn waiting(items: &[GenericPassword]) -> Vec<&GenericPassword> {
        items
            .iter()
            .zip(keychain::access_without_prompts(items))
            .filter(|(_, access)| *access == Ok(Access::NeedsApproval))
            .map(|(item, _)| item)
            .collect()
    }

    pub(super) fn status() -> Result<Option<KeychainAccess>, UserError> {
        let items = own_items()?;
        let needs_approval = waiting(&items).len();
        Ok(Some(KeychainAccess { total: items.len(), needs_approval }))
    }

    pub(super) fn approve() -> Result<Option<KeychainAccess>, UserError> {
        let items = own_items()?;
        for item in waiting(&items) {
            if matches!(keychain::ask_for_access(item), Err(status) if keychain::is_user_cancel(status)) {
                break;
            }
        }
        status()
    }
}

#[cfg(not(target_os = "macos"))]
mod store {
    use super::KeychainAccess;
    use crate::user_error::UserError;

    pub(super) fn status() -> Result<Option<KeychainAccess>, UserError> {
        Ok(None)
    }

    pub(super) fn approve() -> Result<Option<KeychainAccess>, UserError> {
        Ok(None)
    }
}

#[tauri::command]
pub async fn get_keychain_access() -> Result<Option<KeychainAccess>, UserError> {
    tauri::async_runtime::spawn_blocking(store::status)
        .await
        .map_err(|error| UserError::new("internal", "Something went wrong inside the island.").detail(error))?
}

#[tauri::command]
pub async fn approve_keychain_access() -> Result<Option<KeychainAccess>, UserError> {
    tauri::async_runtime::spawn_blocking(store::approve)
        .await
        .map_err(|error| UserError::new("internal", "Something went wrong inside the island.").detail(error))?
}

#[cfg(test)]
mod tests {
    use super::is_own_service;

    #[test]
    fn only_this_builds_keychain_services_count_as_its_own() {
        for own in ["com.tixxin.fuyu.translation", "com.tixxin.fuyu.plugin.@fuyu/mobile-bridge", "com.tixxin.fuyu.qq-mail"] {
            assert!(is_own_service(own, None), "{own}");
        }
        for other in [
            "com.tixxin.fuyu",
            "com.tixxin.fuyu.",
            "com.tixxin.fuyu.lane-1.calendar",
            "com.tixxin.fuyu.verification.run1.bark",
            "com.tixxin.fuyuu.bark",
            "Claude Code-credentials",
        ] {
            assert!(!is_own_service(other, None), "{other}");
        }
        assert!(is_own_service("com.tixxin.fuyu.lane-1.calendar", Some(1)));
        assert!(!is_own_service("com.tixxin.fuyu.lane-2.calendar", Some(1)));
        assert!(!is_own_service("com.tixxin.fuyu.translation", Some(1)));
    }
}
