use fuyu_system_desktop::apps::App;

const TERMINALS: [&str; 22] = [
    "alacritty", "conemu", "conemu64", "conhost", "ghostty", "hyper", "iterm", "iterm2", "kitty", "mintty", "mobaxterm",
    "openconsole", "putty", "securecrt", "tabby", "terminal", "termius", "warp", "wezterm", "wezterm-gui", "windowsterminal", "xshell",
];
const KEEPS_SECRETS: [&str; 14] = [
    "1password", "bitwarden", "consent", "coreautha", "credentialuibroker", "dashlane", "enpass", "keepass", "keepassxc",
    "keychain access", "lastpass", "localauthentication", "passwords", "securityagent",
];

pub fn may_use_the_clipboard(front: Option<&App>) -> bool {
    front.is_some_and(|app| {
        let names = [app.name.to_lowercase(), app.file.to_lowercase()];
        let secretive = KEEPS_SECRETS.iter().any(|secretive| names.iter().any(|name| name.contains(secretive)));
        !secretive && !app.is_one_of(&TERMINALS.map(str::to_owned))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terminals_and_password_managers_keep_their_clipboard() {
        let allowed = |file: &str| {
            let name = file.trim_end_matches(".exe").to_owned();
            may_use_the_clipboard(Some(&App { name, file: file.to_owned(), path: String::new(), own: false }))
        };
        for ordinary in ["Code.exe", "chrome.exe", "Notepad.exe", "WINWORD.EXE"] {
            assert!(allowed(ordinary), "{ordinary}");
        }
        for kept in ["WindowsTerminal.exe", "conhost.exe", "Alacritty", "Terminal.app", "KeePassXC.exe", "1Password 7", "consent.exe"] {
            assert!(!allowed(kept), "{kept}");
        }
        assert!(!may_use_the_clipboard(None));
    }
}
