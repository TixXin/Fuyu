use std::{
    fs,
    path::{Path, PathBuf},
};

pub(crate) use fuyu_kernel::uninstall_cleanup::*;

pub(crate) fn run_cleanup_in(
    fuyu_home: &Path,
    profile: Option<&Path>,
    delete_data: bool,
    clean_credentials: impl FnOnce(&Path),
) {
    run_cleanup_in_with(
        fuyu_home,
        profile,
        delete_data,
        crate::agent_status::cleanup_for_app_uninstall,
        clean_credentials,
    );
}

#[cfg(windows)]
fn delete_release_credentials(_fuyu_home: &Path) {
    let _ = crate::win32::credentials::delete_generic_credentials(is_release_credential_target);
}

#[cfg(not(windows))]
fn delete_release_credentials(fuyu_home: &Path) {
    for (service, user) in collect_non_windows_credential_pairs(fuyu_home) {
        if let Ok(entry) = keyring::Entry::new(&service, &user) {
            let _ = entry.delete_credential();
        }
    }
}

fn fallback_app_data(profile: Option<&Path>) -> Option<PathBuf> {
    #[cfg(windows)]
    {
        profile.map(|dir| {
            dir.join("AppData")
                .join("Roaming")
                .join(crate::rename_migration::NEW_IDENTIFIER)
        })
    }
    #[cfg(not(windows))]
    {
        let _ = profile;
        None
    }
}

pub(crate) fn maybe_run_from_args() -> bool {
    let Some(options) = parse_args(std::env::args_os()) else {
        return false;
    };
    let profile = crate::system::windows_home_dir().ok();
    let app_data = crate::home_dir::app_data_dir(crate::rename_migration::NEW_IDENTIFIER)
        .or_else(|| fallback_app_data(profile.as_deref()));
    let env_home = std::env::var(crate::home_dir::ENV).ok();
    let fuyu_home = match app_data {
        Some(app_data) => {
            let pointer = fs::read_to_string(app_data.join(crate::home_dir::POINTER_FILE)).ok();
            crate::home_dir::resolve(
                env_home.as_deref(),
                crate::home_dir::existing_portable_home().as_deref(),
                pointer.as_deref(),
                profile.as_deref(),
                &app_data,
            )
            .0
        }
        None => match env_home
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .or_else(crate::home_dir::existing_portable_home)
            .or_else(|| profile.as_ref().map(|dir| dir.join(".fuyu")))
        {
            Some(home) => home,
            None => return true,
        },
    };
    crate::shell_integration::cleanup_for_uninstall(&fuyu_home);
    run_cleanup_in(
        &fuyu_home,
        profile.as_deref(),
        options.delete_data,
        delete_release_credentials,
    );
    true
}

#[cfg(test)]
mod tests {
    use super::{cleanup_fuyu_home, run_cleanup_in};
    use std::{cell::Cell, fs, path::PathBuf};

    fn temp_root(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "fuyu-uninstall-cleanup-shell-{label}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn keep_data_uninstall_removes_hooks_and_records_marker_while_delete_data_cleans_dirs() {
        let root = temp_root("flow");
        let profile = root.join("profile");
        let dot_fuyu = profile.join(".fuyu");
        fs::create_dir_all(profile.join(".claude")).unwrap();
        fs::create_dir_all(dot_fuyu.join("screenshots")).unwrap();
        fs::write(
            profile.join(".claude").join("CLAUDE.md"),
            "user rules\n<!-- fuyu: reply marker v5 -->\nmarker\n<!-- /fuyu: reply marker -->\n",
        )
        .unwrap();
        fs::write(dot_fuyu.join("todos.json"), "{}").unwrap();
        let creds_called = Cell::new(false);

        run_cleanup_in(&dot_fuyu, Some(&profile), false, |_| creds_called.set(true));
        assert!(!creds_called.get());
        assert!(dot_fuyu.join("todos.json").exists());
        assert!(dot_fuyu.join("uninstalled-hooks.json").is_file());
        assert!(!fs::read_to_string(profile.join(".claude").join("CLAUDE.md"))
            .unwrap()
            .contains("fuyu: reply marker"));

        run_cleanup_in(&dot_fuyu, Some(&profile), true, |_| creds_called.set(true));
        assert!(creds_called.get());
        assert!(!dot_fuyu.exists());

        let shared = root.join("SyncFolder");
        fs::create_dir_all(shared.join("plugins-v3").join("data")).unwrap();
        fs::create_dir_all(shared.join("agent-sessions")).unwrap();
        fs::write(shared.join("todos.json"), "{}").unwrap();
        fs::write(shared.join("todos-migration-backup-1.json"), "{}").unwrap();
        fs::write(shared.join("todos.json.bak"), "{}").unwrap();
        fs::write(shared.join("todos.json.bad-1"), "{").unwrap();
        fs::write(shared.join("file-shelf.json.bak"), "{}").unwrap();
        fs::write(shared.join("file-shelf.json.bad-1"), "{").unwrap();
        fs::write(shared.join("fuyu-agent-running.cmd"), "@echo off").unwrap();
        fs::write(shared.join("sync-encrypted.json"), "{}").unwrap();
        fs::write(shared.join("notes.md"), "keep me").unwrap();
        fs::write(shared.join("photo.jpg"), "binary").unwrap();
        cleanup_fuyu_home(&shared, Some(&profile));
        assert!(shared.is_dir());
        assert_eq!(fs::read_to_string(shared.join("notes.md")).unwrap(), "keep me");
        assert_eq!(fs::read_to_string(shared.join("photo.jpg")).unwrap(), "binary");
        for removed in ["todos.json", "todos.json.bak", "todos.json.bad-1", "file-shelf.json.bak", "file-shelf.json.bad-1", "todos-migration-backup-1.json", "fuyu-agent-running.cmd", "sync-encrypted.json", "plugins-v3", "agent-sessions"] {
            assert!(!shared.join(removed).exists(), "{removed}");
        }
        let dedicated = root.join("DedicatedFuyu");
        fs::create_dir_all(&dedicated).unwrap();
        fs::write(dedicated.join("settings.json"), "{}").unwrap();
        cleanup_fuyu_home(&dedicated, Some(&profile));
        assert!(!dedicated.exists());
        let _ = fs::remove_dir_all(&root);
    }
}
