use std::{
    ffi::OsStr,
    fs, io,
    path::{Component, Path},
};

const MANAGED_HOME_ITEMS: &[&str] = &[
    "todos.json",
    "settings.json",
    crate::settings_file::ORIGINAL_DIR,
    crate::settings_file::DAMAGED_FILE,
    crate::ui_language::FILE_NAME,
    crate::timer::standby::FILE_NAME,
    "settings-sync-meta.json",
    "settings-window.json",
    "tray-icon.json",
    "desktop-forms.json",
    "notice-pause.json",
    "agent-attention.json",
    "network-proxy.json",
    "tray-mark.bin",
    "webview-crashes.log",
    "webview-gpu.json",
    "panic.log",
    "crash.log",
    "frontend-errors.log",
    "island-frames.log",
    crate::home_dir::zorder_log::FILE_NAME,
    crate::home_dir::crash_notice::FILE_NAME,
    crate::home_dir::visibility_log::FILE_NAME,
    crate::home_dir::credits_log::FILE_NAME,
    crate::home_dir::CREDITS_FILE,
    "plugin-host-errors.log",
    "window-open-trace.log",
    "clipboard-open-trace.log",
    "clipboard-history.json",
    "clipboard-links.json",
    "clipboard-images",
    "clipboard-text",
    "screenshots",
    "models",
    "ssh-tunnels.json",
    "ssh",
    "cc-connect",
    "file-shelf.json",
    "media-custom-players.json",
    "calendar-sources.json",
    "calendar-background.json",
    "pets",
    "plugins",
    "plugins.json",
    "plugins-data",
    "plugin-secrets.json",
    "dev-plugins.json",
    "plugins-v3",
    "runtime",
    "agent-approval.json",
    "local-api.json",
    "island-lab.json",
    "backups",
    "fonts",
    "sound-packs",
    "dsh-plugin",
    "fuyu-dsh-hooks.json",
    "remote-sessions",
    "lyrics-cache",
    "wechat-gate",
    "home-migration.json",
    "rename-migration.json",
    "fuyu.lock",
    "shell-integration.json",
    "uninstalled-hooks.json",
    "sync-config.json",
    "sync-device.json",
    "sync-encrypted.json",
    "sync-state",
];

const MANAGED_HOME_PREFIXES: &[&str] = &[
    "todos-migration-backup",
    "todos.before-reimport-",
    "todos.json.",
    "file-shelf.json.",
    "plugins.broken-",
    "clipboard-history.db",
    "sync-device.damaged-",
    "sync-encrypted.damaged-",
    "agent-",
    "fuyu-agent-",
    "focusd-agent-",
    "claude-statusline",
    "antigravity-statusline",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CleanupOptions {
    pub delete_data: bool,
}

pub fn parse_args<I, S>(args: I) -> Option<CleanupOptions>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    let mut run = false;
    let mut delete_data = false;
    for arg in args.into_iter().skip(1) {
        let arg = arg.as_ref();
        if arg == "--uninstall-cleanup" {
            run = true;
        } else if arg == "--delete-data" {
            delete_data = true;
        }
    }
    run.then_some(CleanupOptions { delete_data })
}

pub fn is_release_credential_target(target: &str) -> bool {
    let id = crate::rename_migration::NEW_IDENTIFIER;
    if target.contains(&format!("{id}.lane-")) || target.contains(&format!("{id}.verification.")) {
        return false;
    }
    if target == id {
        return true;
    }
    if let Some(rest) = target.strip_prefix(id).and_then(|rest| rest.strip_prefix('.')) {
        return !rest.is_empty();
    }
    if let Some(before) = target.strip_suffix(id) {
        return before.ends_with('.') && before.len() > 1;
    }
    let needle = format!(".{id}.");
    if let Some(at) = target.rfind(&needle) {
        let before = &target[..at];
        let rest = &target[at + needle.len()..];
        return !before.is_empty() && !rest.is_empty();
    }
    false
}

pub fn is_safe_default_dot_fuyu(fuyu_home: &Path, profile: Option<&Path>) -> bool {
    let Some(profile) = profile else {
        return false;
    };
    if !profile.is_absolute() || profile.parent().is_none() || !fuyu_home.is_absolute() {
        return false;
    }
    if fuyu_home
        .components()
        .any(|part| matches!(part, Component::ParentDir | Component::CurDir))
    {
        return false;
    }
    if fuyu_home == profile
        || fuyu_home.parent() != Some(profile)
        || fuyu_home.file_name().and_then(|name| name.to_str()) != Some(".fuyu")
        || fuyu_home != profile.join(".fuyu")
    {
        return false;
    }
    match fs::symlink_metadata(fuyu_home) {
        Ok(meta) => !meta.file_type().is_symlink() && meta.file_type().is_dir(),
        Err(error) => error.kind() == io::ErrorKind::NotFound,
    }
}

pub fn is_managed_home_entry(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    MANAGED_HOME_ITEMS.contains(&lower.as_str())
        || MANAGED_HOME_PREFIXES
            .iter()
            .any(|prefix| lower.starts_with(prefix))
}

pub fn cleanup_fuyu_home(fuyu_home: &Path, profile: Option<&Path>) {
    if !fuyu_home.is_absolute() || fuyu_home.parent().is_none() {
        return;
    }
    if is_safe_default_dot_fuyu(fuyu_home, profile) {
        let _ = fs::remove_dir_all(fuyu_home);
        return;
    }
    let Ok(entries) = fs::read_dir(fuyu_home) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        if !is_managed_home_entry(&name.to_string_lossy()) {
            continue;
        }
        let path = entry.path();
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_symlink() {
            if fs::remove_file(&path).is_err() {
                let _ = fs::remove_dir(&path);
            }
        } else if file_type.is_dir() {
            let _ = fs::remove_dir_all(&path);
        } else {
            let _ = fs::remove_file(&path);
        }
    }
    if profile.is_none_or(|dir| dir != fuyu_home) {
        let _ = fs::remove_dir(fuyu_home);
    }
}

pub fn run_cleanup_in_with(
    fuyu_home: &Path,
    profile: Option<&Path>,
    delete_data: bool,
    clean_hooks: impl FnOnce(&Path, &Path, bool),
    clean_credentials: impl FnOnce(&Path),
) {
    if let Some(profile) = profile {
        clean_hooks(fuyu_home, profile, delete_data);
    }
    if delete_data {
        clean_credentials(fuyu_home);
        cleanup_fuyu_home(fuyu_home, profile);
    }
}

pub fn collect_non_windows_credential_pairs(fuyu_home: &Path) -> Vec<(String, String)> {
    use serde_json::Value;

    let mut pairs = vec![
        ("com.tixxin.fuyu.bark".to_string(), "device-key".to_string()),
        ("com.tixxin.fuyu.plan-usage".to_string(), "glm".to_string()),
        ("com.tixxin.fuyu.plan-usage".to_string(), "kimi".to_string()),
        ("com.tixxin.fuyu.sync".to_string(), "webdav-password".to_string()),
        ("com.tixxin.fuyu.apple-music".to_string(), "media-user-token".to_string()),
    ];
    for account in [
        "custom-address",
        "custom-key-origins",
        "deepseek",
        "volcengine",
        "dashscope",
        "moonshot",
        "siliconflow",
        "openai",
        "custom",
    ] {
        pairs.push(("com.tixxin.fuyu.translation".to_string(), account.to_string()));
    }
    if let Ok(text) = fs::read_to_string(fuyu_home.join("calendar-sources.json")) {
        if let Ok(Value::Array(items)) = serde_json::from_str::<Value>(&text) {
            for id in items
                .iter()
                .filter_map(|item| item.get("id").and_then(Value::as_str))
            {
                pairs.push(("com.tixxin.fuyu.calendar".to_string(), id.to_string()));
            }
        }
    }
    if let Ok(text) = fs::read_to_string(fuyu_home.join("mcp-servers.json")) {
        let servers = serde_json::from_str::<Value>(&text).ok().and_then(|file| file.get("servers").and_then(Value::as_array).cloned()).unwrap_or_default();
        for server in &servers {
            let Some(id) = server.get("id").and_then(Value::as_str) else {
                continue;
            };
            for (kind, list) in [("env", "env"), ("header", "headers")] {
                for field in server.get(list).and_then(Value::as_array).into_iter().flatten() {
                    if field.get("secret").and_then(Value::as_bool) == Some(true) {
                        if let Some(name) = field.get("name").and_then(Value::as_str) {
                            pairs.push(("com.tixxin.fuyu.mcp".to_string(), format!("{id}/{kind}/{name}")));
                        }
                    }
                }
            }
        }
    }
    if let Ok(text) = fs::read_to_string(fuyu_home.join("plugin-secrets.json")) {
        if let Ok(Value::Object(plugins)) = serde_json::from_str::<Value>(&text) {
            for (plugin_id, keys) in plugins {
                for key in keys.as_array().into_iter().flatten().filter_map(Value::as_str) {
                    pairs.push((
                        format!("com.tixxin.fuyu.plugin.{plugin_id}"),
                        key.to_string(),
                    ));
                }
            }
        }
    }
    if let Ok(text) = fs::read_to_string(fuyu_home.join("settings.json")) {
        if let Some(raw_mail) = serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}'))
            .ok()
            .and_then(|file| {
                file.get("keys")?
                    .get("fuyu-qq-mail-settings")?
                    .as_str()
                    .map(str::to_owned)
            })
        {
            if let Ok(mail) = serde_json::from_str::<Value>(&raw_mail) {
                if let Some(email) = mail.get("email").and_then(Value::as_str) {
                    pairs.push(("com.tixxin.fuyu.qq-mail".to_string(), email.to_string()));
                }
                for email in mail
                    .get("accounts")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(|account| account.get("email").and_then(Value::as_str))
                {
                    pairs.push(("com.tixxin.fuyu.qq-mail".to_string(), email.to_string()));
                }
            }
        }
    }
    pairs
}

#[cfg(test)]
mod tests {
    use super::{
        is_managed_home_entry, is_release_credential_target, is_safe_default_dot_fuyu, parse_args, CleanupOptions,
    };
    use std::{
        fs,
        path::{Path, PathBuf},
    };

    fn temp_root(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "fuyu-uninstall-cleanup-{label}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn parses_exact_uninstall_cleanup_arguments() {
        assert_eq!(parse_args(["fuyu.exe"]), None);
        assert_eq!(parse_args(["fuyu.exe", "--delete-data"]), None);
        assert_eq!(parse_args(["fuyu.exe", "--uninstall-cleanup=1"]), None);
        assert_eq!(parse_args(["--uninstall-cleanup"]), None);
        assert_eq!(
            parse_args(["fuyu.exe", "--uninstall-cleanup"]),
            Some(CleanupOptions { delete_data: false })
        );
        assert_eq!(
            parse_args(["fuyu.exe", "--uninstall-cleanup", "--delete-data"]),
            Some(CleanupOptions { delete_data: true })
        );
    }

    #[test]
    fn matches_release_credentials_and_excludes_lanes_verification_and_others() {
        for matched in [
            "com.tixxin.fuyu",
            "com.tixxin.fuyu.bark",
            "x.com.tixxin.fuyu",
            "device-key.com.tixxin.fuyu.bark",
            "deepl.com.tixxin.fuyu.translation",
            "me@qq.com.com.tixxin.fuyu.qq-mail",
            "token.com.tixxin.fuyu.plugin.dev.focusd.github-issues",
        ] {
            assert!(is_release_credential_target(matched), "{matched}");
        }
        for excluded in [
            "device-key.com.tixxin.fuyu.lane-1.bark",
            "device-key.com.tixxin.fuyu.lane-20.bark",
            "com.tixxin.fuyu.lane-1",
            "x.com.tixxin.fuyu.verification.abc.bark",
            "com.tixxin.fuyu.verification.run1",
            "x.com.tixxin.fuyu.",
            "com.tixxin.fuyu.",
            ".com.tixxin.fuyu",
            ".com.tixxin.fuyu.bark",
            "x.com.tixxin.fuyuu.bark",
            "x.com.focusd.island.bark",
            "git:https://github.com",
        ] {
            assert!(!is_release_credential_target(excluded), "{excluded}");
        }
    }

    #[test]
    fn gatekeeper_accepts_only_real_profile_dot_fuyu_directory() {
        let root = temp_root("gate");
        let profile = root.join("user");
        let dot_fuyu = profile.join(".fuyu");
        let custom = root.join("OneDrive").join("Sync");
        fs::create_dir_all(&dot_fuyu).unwrap();
        fs::create_dir_all(&custom).unwrap();

        assert!(is_safe_default_dot_fuyu(&dot_fuyu, Some(&profile)));
        assert!(!is_safe_default_dot_fuyu(&dot_fuyu, None));
        assert!(!is_safe_default_dot_fuyu(&profile, Some(&profile)));
        assert!(!is_safe_default_dot_fuyu(&custom, Some(&profile)));
        assert!(!is_safe_default_dot_fuyu(
            &profile.join("sub").join("..").join(".fuyu"),
            Some(&profile)
        ));
        assert!(!is_safe_default_dot_fuyu(Path::new(".fuyu"), Some(&profile)));

        #[cfg(unix)]
        {
            let link_profile = root.join("linked-user");
            fs::create_dir_all(&link_profile).unwrap();
            let linked_dot_fuyu = link_profile.join(".fuyu");
            std::os::unix::fs::symlink(&custom, &linked_dot_fuyu).unwrap();
            assert!(!is_safe_default_dot_fuyu(&linked_dot_fuyu, Some(&link_profile)));
        }
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn managed_home_entries_include_the_island_logs() {
        assert!(is_managed_home_entry("island-zorder.log"));
        assert!(is_managed_home_entry("island-visibility.log"));
        assert!(is_managed_home_entry("workbuddy-credits.log"));
        assert!(is_managed_home_entry("workbuddy-credits.json"));
        assert!(is_managed_home_entry("sync-encrypted.json"));
        for name in ["claude-statusline-parked.json", "claude-statusline-next.txt", "claude-statusline-installed", "antigravity-statusline-parked.json"] {
            assert!(is_managed_home_entry(name), "{name} may hold the user's own command");
        }
    }
}
