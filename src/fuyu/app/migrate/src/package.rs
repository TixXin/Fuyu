use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Package {
    Portable,
    Installer,
    Msi,
    Store,
    Unknown,
}

pub fn of(program_folder: &Path) -> Package {
    if program_folder.join("AppxManifest.xml").is_file()
        || program_folder.ancestors().any(|path| path.file_name().is_some_and(|name| name.eq_ignore_ascii_case("WindowsApps")))
    {
        Package::Store
    } else if program_folder.join("fuyu-portable.txt").is_file() {
        Package::Portable
    } else if program_folder.join("fuyu-msi.txt").is_file() {
        Package::Msi
    } else if program_folder.join("uninstall.exe").is_file() {
        Package::Installer
    } else {
        Package::Unknown
    }
}
