use std::{io::Cursor, path::Path};

use base64::{engine::general_purpose, Engine as _};
use image::{ImageFormat, RgbaImage};
use serde::Serialize;

use crate::cc_connect::locate::is_network_path;
use fuyu_platform::platform;

#[cfg(not(target_os = "macos"))]
const APP_EXTENSIONS: &[&str] = &["exe", "lnk"];
#[cfg(target_os = "macos")]
const APP_EXTENSIONS: &[&str] = &["app"];

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuickAppInfo {
    path: String,
    name: String,
    icon: Option<String>,
}

fn extension(path: &Path) -> Option<String> {
    path.extension().and_then(|extension| extension.to_str()).map(str::to_ascii_lowercase)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    NotApp,
    Network,
    TempFolder,
}

pub fn check(path: &str) -> Result<(), Refusal> {
    let path = Path::new(path);
    if !extension(path).is_some_and(|extension| APP_EXTENSIONS.contains(&extension.as_str())) {
        return Err(Refusal::NotApp);
    }
    if is_network_path(path) {
        return Err(Refusal::Network);
    }
    if !path.is_absolute() || !is_there(path) {
        return Err(Refusal::NotApp);
    }
    if in_temp_folder(path) {
        return Err(Refusal::TempFolder);
    }
    Ok(())
}

pub fn is_there(path: &Path) -> bool {
    if extension(path).as_deref() == Some("app") {
        path.is_dir()
    } else {
        path.is_file()
    }
}

fn in_temp_folder(path: &Path) -> bool {
    let temp = std::env::temp_dir();
    let real = |path: &Path| std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    real(path).starts_with(real(&temp))
}

fn name_of(path: &Path) -> String {
    path.file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_default()
}

#[cfg(windows)]
fn icon_pixels(path: &str) -> Option<platform::icon::IconPixels> {
    if extension(Path::new(path)).as_deref() == Some("exe") {
        platform::icon::exe_icon(path)
    } else {
        platform::icon::shell_icon(path)
    }
}

#[cfg(not(windows))]
fn icon_pixels(path: &str) -> Option<platform::icon::IconPixels> {
    platform::icon::exe_icon(path)
}

fn icon_url(path: &str) -> Option<String> {
    let icon = icon_pixels(path)?;
    let image = RgbaImage::from_raw(icon.width, icon.height, icon.rgba)?;
    let mut png = Cursor::new(Vec::new());
    image.write_to(&mut png, ImageFormat::Png).ok()?;
    Some(format!("data:image/png;base64,{}", general_purpose::STANDARD.encode(png.into_inner())))
}

pub fn info(path: &str, network_allowed: bool) -> Result<QuickAppInfo, Refusal> {
    let icon = match check(path) {
        Ok(()) => icon_url(path),
        Err(Refusal::Network) if network_allowed => icon_url(path),
        Err(Refusal::Network) => None,
        Err(refusal) => return Err(refusal),
    };
    Ok(QuickAppInfo { path: path.to_owned(), name: name_of(Path::new(path)), icon })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opens(path: &str) -> bool {
        check(path).is_ok()
    }

    #[test]
    fn only_existing_absolute_programs_are_apps() {
        assert!(!opens(""));
        assert!(!opens("calc.exe"));
        assert!(!opens("Calculator.app"));
        assert!(!opens("/bin/sh"));
        assert!(!opens(r"C:\does\not\exist.exe"));
        assert!(!opens("/Applications/Does Not Exist.app"));
        assert_eq!(info("/etc/hosts", false).unwrap_err(), Refusal::NotApp);
    }

    #[test]
    fn programs_on_a_network_share_or_in_the_temp_folder_are_not_launched() {
        let extension = APP_EXTENSIONS[0];
        for shared in [r"\\server\share\tool", r"\\?\UNC\server\share\tool", "//server/share/tool"] {
            let shared = format!("{shared}.{extension}");
            assert_eq!(check(&shared), Err(Refusal::Network), "{shared}");
            assert!(info(&shared, false).unwrap().icon.is_none(), "the share is not read before the user agreed");
        }
        assert_eq!(check(r"\\server\share\notes.txt"), Err(Refusal::NotApp));
        let dir = std::env::temp_dir().join(format!("fuyu-quick-app-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let dropped = if cfg!(target_os = "macos") { dir.join("Dropped.app") } else { dir.join("dropped.exe") };
        if cfg!(target_os = "macos") {
            std::fs::create_dir_all(&dropped).unwrap();
        } else {
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(&dropped, b"MZ").unwrap();
        }
        assert_eq!(check(dropped.to_str().unwrap()), Err(Refusal::TempFolder), "something a download or a plugin left in the temp folder");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_mac_app_has_its_bundle_name_and_icon() {
        let found = info("/System/Applications/Calculator.app", false).expect("Calculator is an app");
        assert_eq!(found.name, "Calculator");
        assert!(found.icon.is_some_and(|icon| icon.starts_with("data:image/png;base64,")));
    }

    #[cfg(windows)]
    #[test]
    fn a_windows_program_has_its_file_name_and_icon() {
        let explorer = std::env::var("WINDIR").map(|dir| format!(r"{dir}\explorer.exe")).unwrap_or_default();
        let found = info(&explorer, false).expect("explorer.exe is an app");
        assert_eq!(found.name.to_lowercase(), "explorer");
        assert!(found.icon.is_some());
    }
}
