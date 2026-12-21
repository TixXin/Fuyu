use crate::settings::DESKTOP_WIDGETS_KEY;

pub const DESKTOP_WIDGETS_SETTING_PERMISSION: &str = "settings:desktop-widgets";

pub const SETTINGS_KV_EXPOSED_KEYS: &[(&str, &str)] = &[
    (DESKTOP_WIDGETS_KEY, DESKTOP_WIDGETS_SETTING_PERMISSION),
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingsKvAuthError {
    BadParams,
    Forbidden,
    PermissionUndeclared(&'static str),
}

impl SettingsKvAuthError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::BadParams => "bad-params",
            Self::Forbidden => "forbidden",
            Self::PermissionUndeclared(_) => "permission-undeclared",
        }
    }
}

pub fn permission_for_settings_kv_key(key: &str) -> Option<&'static str> {
    let trimmed = key.trim();
    SETTINGS_KV_EXPOSED_KEYS
        .iter()
        .find_map(|(exposed, permission)| (*exposed == trimmed).then_some(*permission))
}

pub fn authorize_settings_kv_key(
    key: &str,
    declared_permissions: &[String],
) -> Result<&'static str, SettingsKvAuthError> {
    let trimmed = key.trim();
    if trimmed.is_empty() {
        return Err(SettingsKvAuthError::BadParams);
    }
    let Some(required) = permission_for_settings_kv_key(trimmed) else {
        return Err(SettingsKvAuthError::Forbidden);
    };
    if declared_permissions.iter().any(|perm| perm == required) {
        Ok(required)
    } else {
        Err(SettingsKvAuthError::PermissionUndeclared(required))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allowlisted_key_requires_matching_declared_permission_and_blocks_kernel_reserved_keys() {
        assert_eq!(
            permission_for_settings_kv_key("fuyu-desktop-widgets"),
            Some("settings:desktop-widgets")
        );
        assert_eq!(permission_for_settings_kv_key("fuyu-settings"), None);

        let perms = vec!["settings:desktop-widgets".to_owned()];
        assert_eq!(
            authorize_settings_kv_key("fuyu-desktop-widgets", &perms),
            Ok("settings:desktop-widgets")
        );
        assert_eq!(
            authorize_settings_kv_key("  fuyu-desktop-widgets  ", &perms),
            Ok("settings:desktop-widgets")
        );
        assert_eq!(
            authorize_settings_kv_key("fuyu-desktop-widgets", &[]),
            Err(SettingsKvAuthError::PermissionUndeclared("settings:desktop-widgets"))
        );
        assert_eq!(
            authorize_settings_kv_key("   ", &perms),
            Err(SettingsKvAuthError::BadParams)
        );
        for forbidden in [
            "fuyu-settings",
            "fuyu-market-plugins",
            "fuyu-agent-approval",
            "fuyu-plugin-storage",
            "fuyu-actions",
        ] {
            let err = authorize_settings_kv_key(forbidden, &perms).unwrap_err();
            assert_eq!(err, SettingsKvAuthError::Forbidden, "{forbidden}");
            assert_eq!(err.code(), "forbidden");
        }
    }
}
