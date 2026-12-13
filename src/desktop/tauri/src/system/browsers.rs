use std::{collections::HashSet, sync::OnceLock};

use fuyu_kernel::system::browsers::is_browser_with_registry;
#[cfg(windows)]
use fuyu_kernel::system::browsers::parse_registered_browser;

static REGISTERED_BROWSERS: OnceLock<HashSet<String>> = OnceLock::new();

#[cfg(windows)]
fn read_registered_browsers() -> HashSet<String> {
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};

    let mut browsers = HashSet::new();
    let roots = [
        (HKEY_LOCAL_MACHINE, r"SOFTWARE\Clients\StartMenuInternet"),
        (HKEY_LOCAL_MACHINE, r"SOFTWARE\WOW6432Node\Clients\StartMenuInternet"),
        (HKEY_CURRENT_USER, r"SOFTWARE\Clients\StartMenuInternet"),
    ];
    for (root, base) in roots {
        for subkey in crate::win32::registry::subkey_names(root, base) {
            let command_key = format!(r"{base}\{subkey}\shell\open\command");
            let Some(command) = crate::win32::registry::read_string(root, &command_key, "") else {
                continue;
            };
            if let Some(process) = parse_registered_browser(&command) {
                browsers.insert(process);
            }
        }
    }
    browsers
}

#[cfg(not(windows))]
fn read_registered_browsers() -> HashSet<String> {
    HashSet::new()
}

pub(crate) fn is_browser(image_path: &str, process: &str) -> bool {
    let registered = REGISTERED_BROWSERS.get_or_init(read_registered_browsers);
    is_browser_with_registry(image_path, process, registered)
}
