mod legacy;

use std::{
    io,
    path::PathBuf,
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use crate::win32::{
    message_box::{self, Answer},
    named_mutex,
};
pub(crate) use fuyu_kernel::rename_migration::{
    data_dirs, renamed_credential, MigrationState, NEW_IDENTIFIER, OLD_IDENTIFIER,
};

fn roaming_dir() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(PathBuf::from)
}

fn local_dir() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|elapsed| elapsed.as_millis() as u64).unwrap_or(0)
}

const COPY_PATIENCE: Duration = Duration::from_secs(10);
const COPY_PAUSE: Duration = Duration::from_millis(250);
const COPYING_MUTEX: &str = "com.tixxin.fuyu.rename-copy";
const TURN_PATIENCE: Duration = Duration::from_secs(15);
const TURN_PAUSE: Duration = Duration::from_millis(100);

fn takes_the_copy(identifier: &str) -> bool {
    let island = format!("{identifier}-sim");
    let deadline = Instant::now() + TURN_PATIENCE;
    loop {
        if let Some(held) = named_mutex::claim(COPYING_MUTEX) {
            std::mem::forget(held);
            return true;
        }
        if named_mutex::exists(&island) {
            return false;
        }
        if Instant::now() >= deadline {
            if named_mutex::exists(COPYING_MUTEX) {
                std::process::exit(0);
            }
            return true;
        }
        thread::sleep(TURN_PAUSE);
    }
}

fn copy_when_released(bases: &[PathBuf], identifier: &str, text: &str) -> io::Result<bool> {
    let deadline = Instant::now() + COPY_PATIENCE;
    loop {
        match data_dirs::copy_data_dirs(bases, OLD_IDENTIFIER, identifier, text) {
            Err(_) if Instant::now() < deadline => thread::sleep(COPY_PAUSE),
            result => return result,
        }
    }
}

fn not_copied_message(bases: &[PathBuf], error: &io::Error) -> String {
    let folders: Vec<String> =
        bases.iter().map(|base| base.join(OLD_IDENTIFIER)).filter(|dir| dir.is_dir()).map(|dir| dir.display().to_string()).collect();
    let folders = folders.join("\n");
    format!(
        "旧版的待办、设置和剪贴板历史还没有搬过来（{error}）。旧数据都还在：\n{folders}\n\n重试：现在再搬一次\n继续：用空的浮屿开始，以后不再自动搬；旧文件夹不会删\n取消：退出浮屿，下次打开时接着搬。可以先重启电脑，或腾出一些硬盘空间\n\nYour todos, settings and clipboard history from the old version have not been copied yet. They are still in the folders above.\n\nTry Again: copy them again now\nContinue: start with an empty Fuyu and do not copy them later. The old folders are kept\nCancel: quit Fuyu and copy them the next time it opens. Restarting the computer or freeing some disk space can help"
    )
}

pub(crate) fn before_start() {
    if crate::system::msix::is_packaged() {
        return;
    }
    let identifier = NEW_IDENTIFIER;
    let (Some(roaming), Some(local)) = (roaming_dir(), local_dir()) else {
        return;
    };
    let bases = [roaming.clone(), local];
    if !bases.iter().any(|base| base.join(OLD_IDENTIFIER).is_dir()) || !takes_the_copy(identifier) || roaming.join(identifier).exists() {
        return;
    }
    legacy::stop_old_island();
    let state = MigrationState { from: OLD_IDENTIFIER.into(), copied_at: now_ms(), ..Default::default() };
    let text = serde_json::to_string_pretty(&state).unwrap_or_default();
    loop {
        match copy_when_released(&bases, identifier, &text) {
            Ok(true) => eprintln!("copied the data of {OLD_IDENTIFIER} to {identifier}"),
            Ok(false) => {}
            Err(error) => {
                eprintln!("could not copy the data of {OLD_IDENTIFIER}: {error}");
                match message_box::ask_to_retry("浮屿 Fuyu", &not_copied_message(&bases, &error)) {
                    Answer::Retry => continue,
                    Answer::Continue => {}
                    Answer::Cancel => std::process::exit(0),
                }
            }
        }
        return;
    }
}

pub(crate) fn after_start(app: tauri::AppHandle) {
    if crate::system::msix::is_packaged() {
        return;
    }
    let Some(dir) = roaming_dir().map(|roaming| roaming.join(NEW_IDENTIFIER)) else {
        return;
    };
    let release = !cfg!(debug_assertions);
    let _ = std::thread::Builder::new().name("rename-migration".into()).spawn(move || {
        let path = dir.join(data_dirs::STATE_FILE);
        let mut state: Option<MigrationState> = std::fs::read_to_string(&path).ok().and_then(|text| serde_json::from_str(&text).ok());
        if let Some(state) = state.as_mut().filter(|state| !state.credentials) {
            match crate::win32::credentials::copy_generic_credentials(renamed_credential) {
                Ok(count) => {
                    eprintln!("copied {count} credentials to the new service names");
                    state.credentials = true;
                }
                Err(error) => eprintln!("could not copy the credentials: {error}"),
            }
        }
        if fuyu_base::home_dir::allows_auto_hooks(crate::home_dir::source()) {
            if let Some(state) = state.as_mut().filter(|state| !state.hooks) {
                match crate::agent_status::reinstall_hooks_after_rename(&app) {
                    Ok(reinstalled) => {
                        eprintln!("agent status hooks {}", if reinstalled { "reinstalled for the new folder" } else { "were not installed" });
                        state.hooks = true;
                    }
                    Err(error) => eprintln!("could not reinstall the agent status hooks: {error}"),
                }
            }
        }
        if release {
            if let Err(error) = crate::system::startup::migrate_legacy_value() {
                eprintln!("could not move launch at startup: {error}");
            }
        }
        if release && state.is_some() && legacy::is_installed_copy() {
            let outcome = match legacy::uninstall_old() {
                Ok(true) => Some("removed".to_string()),
                Ok(false) => None,
                Err(error) => {
                    eprintln!("could not remove the old installed copy: {error}");
                    Some(error)
                }
            };
            if let (Some(state), Some(outcome)) = (state.as_mut(), outcome) {
                state.old_install = Some(outcome);
            }
        }
        if let Some(state) = state {
            if let Ok(text) = serde_json::to_string_pretty(&state) {
                let _ = std::fs::write(&path, text);
            }
        }
    });
}
