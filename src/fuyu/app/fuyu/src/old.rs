use std::{
    ffi::{OsStr, OsString},
    path::Path,
};

use app_kernel::Kernel;
use app_migrate::{legacy, old::Install, settings, shortcuts};
use app_system_machine::secrets::{RELEASE_SPACE, Secrets};

const OLD: &str = "FUYU_NEXT_OLD";
const VERSION: &str = env!("CARGO_PKG_VERSION");
const BOARD: &str = "fuyu-custom-panels";
const RELEASED: bool = option_env!("FUYU_RELEASE_NAME").is_some();

fn beneath(profile: &OsStr, name: &str) -> Option<OsString> {
    let profile = Path::new(profile);
    let folder = match name {
        "USERPROFILE" | "HOME" => profile.to_path_buf(),
        "APPDATA" => profile.join("AppData").join("Roaming"),
        "LOCALAPPDATA" => profile.join("AppData").join("Local"),
        _ => return None,
    };
    Some(folder.into_os_string())
}

fn install(released: bool, read: impl Fn(&str) -> Option<OsString>, program: Option<&Path>) -> Install {
    if released {
        return Install::here(read, program, VERSION);
    }
    let profile = read(OLD);
    Install::here(|name| beneath(profile.as_deref()?, name), None, VERSION)
}

fn kept(home: &Path, key: &str) -> Option<String> {
    match settings::read(home) {
        Ok(settings::State::Loaded(document)) => document.keys().remove(key),
        Ok(_) => None,
        Err(error) => {
            log::warn!("the settings of the old version were not read: {error}");
            None
        }
    }
}

pub fn board() -> Option<String> {
    let program = std::env::current_exe().ok();
    let install = install(RELEASED, |name| std::env::var_os(name), program.as_deref().and_then(Path::parent));
    kept(&install.home()?, BOARD)
}

pub fn serve(kernel: &Kernel, secrets: Option<&Secrets>) -> Result<(), String> {
    let program = std::env::current_exe().ok();
    let keys = secrets.filter(|_| RELEASED).map(|new| legacy::Keys::system(new.clone(), RELEASE_SPACE));
    let install = install(RELEASED, |name| std::env::var_os(name), program.as_deref().and_then(Path::parent));
    bring_shortcuts(kernel, install.clone());
    legacy::provide(kernel, install, keys)
}

fn bring_shortcuts(kernel: &Kernel, install: Install) {
    let kernel = kernel.downgrade();
    std::thread::spawn(move || {
        let Some(kernel) = kernel.upgrade() else { return };
        match shortcuts::bring(&kernel, &install) {
            Ok(0) => {}
            Ok(moved) => log::info!("{moved} shortcuts came over from the old version"),
            Err(error) => log::warn!("{error}"),
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile() -> tempfile::TempDir {
        let folder = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(folder.path().join(".fuyu")).unwrap();
        std::fs::write(folder.path().join(".fuyu").join("todos.json"), "{}").unwrap();
        folder
    }

    #[test]
    fn a_build_for_development_never_finds_the_data_of_the_installed_fuyu() {
        let mine = profile();
        let read = |name: &str| (name != OLD && name != "FUYU_HOME").then(|| mine.path().as_os_str().to_owned());
        assert!(install(false, read, Some(mine.path())).home().is_none());
        assert_eq!(install(true, read, None).home(), Some(mine.path().join(".fuyu")));
    }

    #[test]
    fn the_old_board_is_read_out_of_the_old_settings() {
        let home = tempfile::tempdir().unwrap();
        assert_eq!(kept(home.path(), BOARD), None);
        let written = r#"{"app":"fuyu","version":1,"keys":{"fuyu-custom-panels":"{}"}}"#;
        std::fs::write(home.path().join(settings::FILE), written).unwrap();
        assert_eq!(kept(home.path(), BOARD).as_deref(), Some("{}"));
    }

    #[test]
    fn a_folder_of_your_own_stands_in_for_the_old_data() {
        let (mine, other) = (profile(), profile());
        let read = |name: &str| Some(if name == OLD { &other } else { &mine }.path().as_os_str().to_owned());
        assert_eq!(install(false, read, None).home(), Some(other.path().join(".fuyu")));
    }
}
