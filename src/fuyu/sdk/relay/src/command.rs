/// How an agent runs its hook commands on Windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shell {
    /// Git Bash.
    Bash,
    /// Anything else: cmd, Windows PowerShell, PowerShell 7, or unknown.
    Any,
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

/// Qwen Code turns quotes into `\"`, so it gets no quotes when `short` needs none.
pub fn qwen_hook(program: &str, short: &str, args: &[&str]) -> String {
    let short = forward(short);
    let args = args.iter().map(|arg| word(arg)).collect::<Vec<_>>().join(" ");
    if plain(&short) {
        return format!("{short} {args}");
    }
    let program = forward(program);
    let expands = program.contains(['$', '`', '"']);
    let program = if expands { single_quoted(&program) } else { format!("\"{program}\"") };
    format!("{program} {args}")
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
