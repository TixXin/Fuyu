use std::collections::HashSet;

const KNOWN: [&str; 30] = [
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
const NEVER: [&str; 2] = ["doubao.exe", "doubao"];
const SHELLED: &str = "\\application\\app\\";

pub(crate) fn file_name(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or_default().trim()
}

fn is_something_else(path: &str) -> bool {
    path.replace('/', "\\").to_ascii_lowercase().contains(SHELLED) || NEVER.iter().any(|name| name.eq_ignore_ascii_case(file_name(path)))
}

pub(crate) fn is_browser(path: &str, registered: &HashSet<String>) -> bool {
    let name = file_name(path).to_ascii_lowercase();
    !name.is_empty() && !is_something_else(path) && (registered.contains(&name) || KNOWN.contains(&name.as_str()))
}

#[cfg(any(windows, test))]
fn program_of(command: &str) -> Option<&str> {
    let command = command.trim();
    if let Some(quoted) = command.strip_prefix('"') {
        return quoted.split_once('"').map(|(program, _)| program.trim());
    }
    let ends = command.to_ascii_lowercase().match_indices(".exe").map(|(at, found)| at + found.len()).collect::<Vec<_>>();
    let end = ends.into_iter().find(|end| command[*end..].chars().next().is_none_or(char::is_whitespace));
    end.map_or_else(|| command.split_whitespace().next(), |end| Some(&command[..end]))
}

#[cfg(any(windows, test))]
pub(crate) fn registered(command: &str) -> Option<String> {
    let program = program_of(command).filter(|program| !is_something_else(program))?;
    Some(file_name(program).to_ascii_lowercase()).filter(|name| !name.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_registered_browser_is_known_by_its_program_file() {
        for (command, name) in [
            (r#""C:\Program Files\Google\Chrome\Application\chrome.exe" -- "%1""#, Some("chrome.exe")),
            (r#""C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe""#, Some("msedge.exe")),
            (r"C:\Program Files\Mozilla Firefox\firefox.exe -url %1", Some("firefox.exe")),
            (r#""D:\Apps\MyBrowser\mybrowser.exe" "%1""#, Some("mybrowser.exe")),
            ("   ", None),
            (r#""C:\never closed.exe"#, None),
            (r#""C:\Users\me\AppData\Local\Doubao\Application\app\Doubao.exe" "%1""#, None),
            (r#""C:/Users/me/AppData/Local/SomeElectron/Application/app/SomeApp.exe""#, None),
            (r#""D:\Tools\Doubao.EXE""#, None),
        ] {
            assert_eq!(registered(command).as_deref(), name, "{command}");
        }
    }

    #[test]
    fn programs_that_only_wrap_a_page_are_not_browsers_even_when_registered() {
        let registered = ["mybrowser.exe", "doubao.exe", "fakebrowser.exe"].map(str::to_owned).into();
        for path in [r"D:\Apps\MyBrowser\mybrowser.exe", r"C:\Program Files\Google\Chrome\Application\Chrome.exe", "/Applications/Safari.app/Contents/MacOS/Safari"] {
            assert!(is_browser(path, &registered), "{path}");
        }
        for path in [
            r"C:\Users\me\AppData\Local\Doubao\Application\app\Doubao.exe",
            r"D:\Apps\Doubao\doubao.exe",
            r"C:\Users\me\AppData\Local\Wrapper\Application\app\fakebrowser.exe",
            r"C:\Windows\System32\notepad.exe",
            "",
        ] {
            assert!(!is_browser(path, &registered), "{path}");
        }
    }
}
