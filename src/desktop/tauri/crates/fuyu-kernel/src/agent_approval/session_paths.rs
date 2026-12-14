const PRIVATE_DIRS: &[&str] = &[".git", ".ssh", ".aws", ".gnupg", ".kube", ".docker", ".config", ".claude", ".codex", ".cursor", ".vscode"];
const RUNS_OR_GRANTS: &[&str] = &[
    "package.json",
    "makefile",
    "justfile",
    "node_modules",
    "launchagents",
    "launchdaemons",
    "startup",
    "windowspowershell",
    "powershell",
];

pub(super) fn path_scope_allowed(content: &str, cwd: Option<&str>) -> bool {
    let Some(project) = cwd.and_then(project_dir) else {
        return false;
    };
    let (inside, rooted): (Vec<&str>, bool) = if let Some(absolute) = content.strip_prefix("//") {
        let parts: Vec<&str> = absolute.split('/').collect();
        if parts.len() <= project.len() || !parts.iter().zip(&project).all(|(part, dir)| part == dir) {
            return false;
        }
        (parts[project.len()..].to_vec(), true)
    } else if let Some(rest) = content.strip_prefix('/') {
        (rest.split('/').collect(), true)
    } else {
        (content.strip_prefix("./").unwrap_or(content).split('/').collect(), false)
    };
    let named = inside.iter().take_while(|part| !part.contains('*')).count();
    let (names, globs) = inside.split_at(named);
    let enough = if rooted || !globs.is_empty() { 1 } else { 2 };
    names.len() >= enough && names.iter().all(|part| plain_name(part)) && trailing_glob(globs)
}

fn trailing_glob(globs: &[&str]) -> bool {
    match globs {
        [] | ["**"] | ["*"] => true,
        [last] | ["**", last] => last.strip_prefix("*.").is_some_and(|kind| !kind.is_empty() && kind.chars().all(|ch| ch.is_ascii_alphanumeric())),
        _ => false,
    }
}

fn plain_name(part: &str) -> bool {
    !part.is_empty()
        && !part.starts_with(['.', ' '])
        && !part.ends_with(['.', ' '])
        && part.chars().all(|ch| ch.is_alphanumeric() || matches!(ch, '.' | '_' | '-' | '+' | '@' | ' '))
        && !RUNS_OR_GRANTS.contains(&part.to_lowercase().as_str())
}

fn project_dir(cwd: &str) -> Option<Vec<String>> {
    let bytes = cwd.as_bytes();
    let path = if bytes.len() > 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' && matches!(bytes[2], b'\\' | b'/') {
        format!("/{}/{}", cwd[..1].to_ascii_lowercase(), cwd[3..].replace('\\', "/"))
    } else {
        cwd.to_owned()
    };
    let trimmed = path.strip_prefix('/')?.trim_end_matches('/');
    let parts: Vec<String> = trimmed.split('/').map(str::to_owned).collect();
    if parts.iter().any(|part| part.is_empty() || part == "." || part == ".." || PRIVATE_DIRS.contains(&part.to_lowercase().as_str())) {
        return None;
    }
    let drive = |part: Option<&String>| part.is_some_and(|part| part.len() == 1);
    let skipped = match parts.first().map(String::as_str) {
        Some("mnt") if drive(parts.get(1)) => 2,
        _ if drive(parts.first()) => 1,
        _ => 0,
    };
    let below = &parts[skipped..];
    let home = below.first().is_some_and(|first| matches!(first.to_lowercase().as_str(), "users" | "home"));
    (below.len() >= if home { 3 } else { 2 }).then_some(parts)
}
