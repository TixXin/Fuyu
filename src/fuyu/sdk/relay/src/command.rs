/// How the hook of an agent has to be written on Windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shell {
    /// For Git Bash: the hook itself can say that it wants bash.
    Bash,
    /// For whatever starts it: cmd, Windows PowerShell, PowerShell 7 or Git Bash.
    Any,
    /// Like [`Shell::Any`], but without quotes: the agent changes them before cmd sees them.
    Unquoted,
}

/// The agents whose hooks are commands, and how each one is written on Windows. Where each entry
/// comes from is in the README.
pub const HOOK_SHELLS: [(&str, Shell); 15] = [
    ("claudeCode", Shell::Bash),
    ("codex", Shell::Any),
    ("cursor", Shell::Any),
    ("codebuddy", Shell::Any),
    ("workbuddy", Shell::Any),
    ("qoder", Shell::Any),
    ("qwen", Shell::Unquoted),
    ("grok", Shell::Any),
    ("trae", Shell::Any),
    ("traeCn", Shell::Any),
    ("copilot", Shell::Any),
    ("droid", Shell::Any),
    ("zcode", Shell::Any),
    ("kimiCode", Shell::Any),
    ("antigravity", Shell::Any),
];

impl Shell {
    /// How the hook of `agent` is written on Windows; one that is not known gets [`Shell::Any`].
    pub fn of(agent: &str) -> Self {
        HOOK_SHELLS.iter().find(|(id, _)| *id == agent).map_or(Self::Any, |(_, shell)| *shell)
    }
}

/// The hook of an agent that runs it with Git Bash: silent when the program is gone or broken.
pub fn bash_hook(program: &str, args: &[&str]) -> String {
    let program = single_quoted(program);
    let args = args.iter().map(|arg| word(arg)).collect::<Vec<_>>().join(" ");
    format!("[ -f {program} ] && {program} {args} 2>/dev/null; exit 0")
}

/// The status line hook under Git Bash; the user's own command still runs when the program is gone.
pub fn statusline_bash_hook(program: &str, saved: &str, kind: &str) -> String {
    let program = single_quoted(program);
    let saved = single_quoted(saved);
    let kind = word(kind);
    format!("[ -f {program} ] && {program} relay statusline {kind} 2>/dev/null || {{ [ -f {saved} ] && eval \"$(cat {saved})\"; }}; exit 0")
}

/// The hook of an agent that may run it with any shell; `system` is the system folder.
pub fn plain_hook(system: &str, program: &str, args: &[&str]) -> String {
    let powershell = format!("{}/WindowsPowerShell/v1.0/powershell.exe", forward(system));
    let powershell = if plain(&powershell) { powershell } else { "powershell.exe".to_owned() };
    let program = powershell_quoted(&forward(program));
    let args = args.iter().map(|arg| powershell_quoted(arg)).collect::<Vec<_>>().join(" ");
    format!(
        "{powershell} -NoProfile -ExecutionPolicy Bypass -Command \"if (Test-Path -LiteralPath {program}) {{ try {{ & {program} {args} }} catch {{}} }}; exit 0\""
    )
}

/// A hook without any quotes, the same in every shell; `None` when the path or an argument needs
/// them. The agent says so itself when the program is gone.
pub fn unquoted_hook(program: &str, args: &[&str]) -> Option<String> {
    let words: Vec<String> = std::iter::once(program).chain(args.iter().copied()).map(forward).collect();
    words.iter().all(|word| !word.is_empty() && plain(word)).then(|| words.join(" "))
}

fn forward(path: &str) -> String {
    path.replace('\\', "/")
}

fn plain(text: &str) -> bool {
    !text.chars().any(|c| c.is_whitespace() || "\"'`$&|<>^()!%;,={}[]*?@#\u{2018}\u{2019}\u{201a}\u{201b}".contains(c))
}

fn single_quoted(text: &str) -> String {
    format!("'{}'", forward(text).replace('\'', "'\\''"))
}

fn word(text: &str) -> String {
    let bare = !text.is_empty() && text.chars().all(|c| c.is_ascii_alphanumeric() || "_.-".contains(c));
    if bare { text.to_owned() } else { format!("'{}'", text.replace('\'', "'\\''")) }
}

fn powershell_quoted(text: &str) -> String {
    if !text.is_empty() && text.chars().all(|c| c.is_ascii_alphanumeric() || "_.-".contains(c)) {
        return text.to_owned();
    }
    let expands = text.matches('%').count() >= 2;
    let mut quoted = String::from("'");
    for c in text.chars() {
        if "'\u{2018}\u{2019}\u{201a}\u{201b}".contains(c) {
            quoted.push(c);
        }
        quoted.push(c);
    }
    quoted.push('\'');
    if !expands && !text.contains(['$', '`', '"']) {
        return quoted;
    }
    if expands {
        quoted = quoted.replace('%', "'+[char]37+'");
    }
    quoted = quoted.replace('$', "'+[char]36+'").replace('`', "'+[char]96+'").replace('"', "'+[char]34+'");
    format!("({quoted})")
}
