const PRIVATE_SUFFIXES: &[&str] = &[
    "localhost",
    "localdomain",
    "local",
    "internal",
    "intranet",
    "corp",
    "private",
    "lan",
    "home",
    "arpa",
    "test",
    "invalid",
    "onion",
    "nip.io",
    "sslip.io",
    "xip.io",
    "localtest.me",
    "lvh.me",
];
const SHARED_SECOND_LEVEL: &[&str] = &["co", "com", "net", "org", "gov", "edu", "ac"];
const READING: &[&str] = &["get", "list", "read", "search", "find", "describe"];
const NOT_ONLY_READING: &[&str] = &[
    "run", "runs", "exec", "execute", "eval", "evaluate", "script", "scripts", "code", "sql", "shell", "bash", "powershell", "terminal", "command", "commands", "cmd", "process", "start", "spawn", "invoke", "call",
    "create", "update", "delete", "remove", "write", "edit", "replace", "set", "put", "insert", "move", "send", "post", "push", "publish", "deploy", "pay", "upload", "secret", "secrets", "token", "tokens", "password", "passwords",
    "credential", "credentials", "key", "keys", "env",
];

pub(super) fn public_host(host: &str) -> bool {
    let labels: Vec<&str> = host.split('.').collect();
    let spelled = labels.iter().all(|label| {
        !label.is_empty()
            && !label.starts_with('-')
            && !label.ends_with('-')
            && !label.starts_with("xn--")
            && label.chars().all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-')
    });
    let Some((last, before)) = labels.split_last() else {
        return false;
    };
    spelled
        && !before.is_empty()
        && last.len() >= 2
        && last.chars().all(|ch| ch.is_ascii_lowercase())
        && !matches!(before, [only] if last.len() == 2 && SHARED_SECOND_LEVEL.contains(only))
        && !PRIVATE_SUFFIXES.iter().any(|suffix| host == *suffix || host.strip_suffix(suffix).is_some_and(|rest| rest.ends_with('.')))
}

pub(super) fn reading_mcp_tool(name: &str) -> bool {
    let Some(parts) = name.strip_prefix("mcp__").map(|rest| rest.split("__").collect::<Vec<_>>()) else {
        return false;
    };
    let [server, tool] = parts.as_slice() else {
        return false;
    };
    let spelled = |part: &str| {
        !part.is_empty()
            && !part.starts_with('_')
            && !part.ends_with('_')
            && part.chars().all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-'))
    };
    if !spelled(server) || !spelled(tool) {
        return false;
    }
    let words = words_of(tool);
    words.first().is_some_and(|word| READING.contains(&word.as_str())) && !words.iter().any(|word| NOT_ONLY_READING.contains(&word.as_str()))
}

fn words_of(name: &str) -> Vec<String> {
    let mut words = vec![String::new()];
    let mut after_lower = false;
    for ch in name.chars() {
        let separator = matches!(ch, '_' | '-');
        if separator || (ch.is_ascii_uppercase() && after_lower) {
            words.push(String::new());
        }
        if let Some(word) = words.last_mut().filter(|_| !separator) {
            word.push(ch.to_ascii_lowercase());
        }
        after_lower = ch.is_ascii_lowercase() || ch.is_ascii_digit();
    }
    words.retain(|word| !word.is_empty());
    words
}
