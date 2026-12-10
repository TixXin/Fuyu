use std::{collections::HashSet, sync::OnceLock};

const KNOWN_BROWSERS: &[&str] = &[
    "chrome.exe",
    "msedge.exe",
    "firefox.exe",
    "brave.exe",
    "opera.exe",
    "vivaldi.exe",
    "arc.exe",
    "zen.exe",
    "chromium.exe",
    "360chrome.exe",
    "360chromex.exe",
    "360se.exe",
    "qqbrowser.exe",
    "sogouexplorer.exe",
    "quark.exe",
    "floorp.exe",
    "waterfox.exe",
    "librewolf.exe",
    "thorium.exe",
    "yandex.exe",
    "browser.exe",
    "safari",
    "google chrome",
    "microsoft edge",
    "firefox",
    "brave browser",
    "arc",
    "zen",
    "opera",
    "vivaldi",
];

const EXCLUDED_BROWSER_PROCESSES: &[&str] = &["doubao.exe", "doubao"];

static REGISTERED_BROWSERS: OnceLock<HashSet<String>> = OnceLock::new();

pub(crate) fn is_excluded_browser_path(path: &str) -> bool {
    let normalized = path.replace('/', "\\").to_ascii_lowercase();
    normalized.contains("\\application\\app\\")
}

pub(crate) fn is_excluded_browser_process(process: &str) -> bool {
    let trimmed = process.trim();
    EXCLUDED_BROWSER_PROCESSES.iter().any(|item| item.eq_ignore_ascii_case(trimmed))
}

#[cfg(any(windows, test))]
pub(crate) fn extract_command_executable(command: &str) -> Option<&str> {
    let trimmed = command.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(rest) = trimmed.strip_prefix('"') {
        let end = rest.find('"')?;
        let candidate = rest[..end].trim();
        return (!candidate.is_empty()).then_some(candidate);
    }
    let lowered = trimmed.to_ascii_lowercase();
    let mut search_from = 0;
    while let Some(offset) = lowered[search_from..].find(".exe") {
        let end = search_from + offset + 4;
        if end == trimmed.len() || trimmed.as_bytes()[end].is_ascii_whitespace() {
            let candidate = trimmed[..end].trim();
            return (!candidate.is_empty()).then_some(candidate);
        }
        search_from = end;
    }
    let token = trimmed.split_whitespace().next()?;
    (!token.is_empty()).then_some(token)
}

#[cfg(any(windows, test))]
pub(crate) fn parse_registered_browser(command: &str) -> Option<String> {
    let exe_path = extract_command_executable(command)?;
    let file_name = exe_path.rsplit(['\\', '/']).next()?.trim();
    if file_name.is_empty() {
        return None;
    }
    if is_excluded_browser_path(exe_path) || is_excluded_browser_process(file_name) {
        return None;
    }
    Some(file_name.to_ascii_lowercase())
}

pub(crate) fn is_browser_with_registry(image_path: &str, process: &str, registered: &HashSet<String>) -> bool {
    if is_excluded_browser_path(image_path) || is_excluded_browser_process(process) {
        return false;
    }
    let lowered = process.trim().to_ascii_lowercase();
    if lowered.is_empty() {
        return false;
    }
    registered.contains(&lowered) || KNOWN_BROWSERS.iter().any(|item| *item == lowered)
}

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_registered_browser_commands_and_keeps_legitimate_chromium_paths() {
        assert_eq!(
            parse_registered_browser(r#""C:\Program Files\Google\Chrome\Application\chrome.exe" -- "%1""#).as_deref(),
            Some("chrome.exe")
        );
        assert_eq!(
            parse_registered_browser(r#""C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe""#).as_deref(),
            Some("msedge.exe")
        );
        assert_eq!(
            parse_registered_browser(r"C:\Program Files\Mozilla Firefox\firefox.exe -url %1").as_deref(),
            Some("firefox.exe")
        );
        assert_eq!(
            parse_registered_browser(r#""D:\Apps\MyBrowser\mybrowser.exe" "%1""#).as_deref(),
            Some("mybrowser.exe")
        );
        assert_eq!(parse_registered_browser("   "), None);
    }

    #[test]
    fn excludes_electron_application_app_paths_and_known_false_positives() {
        assert_eq!(
            parse_registered_browser(r#""C:\Users\me\AppData\Local\Doubao\Application\app\Doubao.exe" "%1""#),
            None
        );
        assert_eq!(
            parse_registered_browser(r#""C:/Users/me/AppData/Local/SomeElectron/Application/app/SomeApp.exe""#),
            None
        );
        assert_eq!(parse_registered_browser(r#""D:\Tools\Doubao.EXE""#), None);
        assert!(is_excluded_browser_path(r"C:\Users\me\AppData\Local\Foo\Application\app\Foo.exe"));
        assert!(!is_excluded_browser_path(r"C:\Program Files\Google\Chrome\Application\chrome.exe"));
    }

    #[test]
    fn runtime_browser_check_blocks_electron_even_if_present_in_registry_set() {
        let mut registered = HashSet::new();
        registered.insert("mybrowser.exe".to_string());
        registered.insert("doubao.exe".to_string());
        registered.insert("fakebrowser.exe".to_string());

        assert!(is_browser_with_registry(
            r"D:\Apps\MyBrowser\mybrowser.exe",
            "mybrowser.exe",
            &registered
        ));
        assert!(is_browser_with_registry(
            r"C:\Program Files\Google\Chrome\Application\chrome.exe",
            "Chrome.exe",
            &registered
        ));
        assert!(!is_browser_with_registry(
            r"C:\Users\me\AppData\Local\Doubao\Application\app\Doubao.exe",
            "Doubao.exe",
            &registered
        ));
        assert!(!is_browser_with_registry(
            r"D:\Apps\Doubao\doubao.exe",
            "doubao.exe",
            &registered
        ));
        assert!(!is_browser_with_registry(
            r"C:\Users\me\AppData\Local\Wrapper\Application\app\fakebrowser.exe",
            "fakebrowser.exe",
            &registered
        ));
        assert!(!is_browser_with_registry(r"C:\Windows\System32\notepad.exe", "notepad.exe", &registered));
    }
}
