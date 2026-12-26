use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Package {
    Portable,
    Installer,
    Unknown,
}

pub fn of(program_folder: &Path) -> Package {
    if program_folder.join("fuyu-portable.txt").is_file() {
        Package::Portable
    } else if program_folder.join("uninstall.exe").is_file() {
        Package::Installer
    } else {
        Package::Unknown
    }
}
