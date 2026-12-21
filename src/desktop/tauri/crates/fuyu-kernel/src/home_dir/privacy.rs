use std::{fs, path::Path};

use fuyu_base::private_files::{is_symlink, tighten};

const EXTRA_PRIVATE_PREFIXES: &[&str] = &[
    "claude-statusline",
    "antigravity-statusline",
    "approval-plugin-grants",
    "plugin-secrets",
    "sync-lan-peers",
    "mobile-new-session",
    "mobile-surface-grants",
];

const EXTRA_PRIVATE_NAMES: &[&str] = &["todo"];

const COMMON_NAMES_LEFT_IN_PICKED_FOLDERS: &[&str] = &["models", "fonts", "runtime", "pets", "plugins", "sound-packs"];

fn is_private_entry(name: &str, owned: bool) -> bool {
    let lower = name.to_ascii_lowercase();
    if !owned && COMMON_NAMES_LEFT_IN_PICKED_FOLDERS.contains(&lower.as_str()) {
        return false;
    }
    crate::uninstall_cleanup::is_managed_home_entry(&lower)
        || EXTRA_PRIVATE_NAMES.contains(&lower.as_str())
        || EXTRA_PRIVATE_PREFIXES.iter().any(|prefix| lower.starts_with(prefix))
}

pub fn tighten_own_dir(dir: &Path) {
    if !is_symlink(dir) {
        let _ = tighten(dir);
    }
}

pub fn tighten_home(home: &Path, owned: bool) -> usize {
    if !cfg!(unix) {
        return 0;
    }
    if owned {
        tighten_own_dir(home);
    }
    let Ok(entries) = fs::read_dir(home) else {
        return 0;
    };
    entries
        .flatten()
        .filter(|entry| entry.file_name().to_str().is_some_and(|name| is_private_entry(name, owned)))
        .filter(|entry| tighten(&entry.path()).unwrap_or(false))
        .count()
}

#[cfg(test)]
#[cfg(unix)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn mode(path: &Path) -> u32 {
        fs::symlink_metadata(path).unwrap().permissions().mode() & 0o777
    }

    fn open_up(path: &Path, mode: u32) {
        fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
    }

    fn sample_home(name: &str) -> std::path::PathBuf {
        let home = std::env::temp_dir().join(format!("fuyu-privacy-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(home.join("agent-notifications")).unwrap();
        for file in ["local-api.json", "agent-approval.json", "agent-approval.lane-1.json", "clipboard-history.db", "claude-statusline-next.txt", "my-own-notes.txt"] {
            fs::write(home.join(file), b"x").unwrap();
            open_up(&home.join(file), 0o644);
        }
        fs::write(home.join("fuyu-agent-status.sh"), b"#!/bin/sh").unwrap();
        open_up(&home.join("fuyu-agent-status.sh"), 0o755);
        for folder in ["my-photos", "fonts", "todo"] {
            fs::create_dir(home.join(folder)).unwrap();
            open_up(&home.join(folder), 0o755);
        }
        open_up(&home.join("agent-notifications"), 0o755);
        open_up(&home, 0o755);
        home
    }

    #[test]
    fn a_home_fuyu_owns_becomes_owner_only_with_its_entries() {
        let home = sample_home("owned");
        tighten_home(&home, true);
        assert_eq!(mode(&home), 0o700);
        for file in ["local-api.json", "agent-approval.json", "agent-approval.lane-1.json", "clipboard-history.db", "claude-statusline-next.txt"] {
            assert_eq!(mode(&home.join(file)), 0o600, "{file}");
        }
        assert_eq!(mode(&home.join("agent-notifications")), 0o700);
        assert_eq!(mode(&home.join("fuyu-agent-status.sh")), 0o700);
        assert_eq!(mode(&home.join("fonts")), 0o700);
        assert_eq!(mode(&home.join("my-photos")), 0o755);
        fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn a_folder_the_user_picked_keeps_its_own_permissions_and_their_files() {
        let home = sample_home("picked");
        let changed = tighten_home(&home, false);
        assert_eq!(mode(&home), 0o755);
        assert_eq!(mode(&home.join("my-own-notes.txt")), 0o644);
        assert_eq!(mode(&home.join("my-photos")), 0o755);
        assert_eq!(mode(&home.join("fonts")), 0o755);
        assert_eq!(mode(&home.join("todo")), 0o700);
        assert_eq!(mode(&home.join("local-api.json")), 0o600);
        assert_eq!(mode(&home.join("agent-notifications")), 0o700);
        assert_eq!(changed, 8);
        assert_eq!(tighten_home(&home, false), 0);
        fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn a_symlinked_home_is_not_followed() {
        let root = std::env::temp_dir().join(format!("fuyu-privacy-link-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let target = root.join("synced");
        fs::create_dir_all(&target).unwrap();
        open_up(&target, 0o755);
        let link = root.join(".fuyu");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        tighten_own_dir(&link);
        assert_eq!(mode(&target), 0o755);
        fs::remove_dir_all(&root).unwrap();
    }
}
