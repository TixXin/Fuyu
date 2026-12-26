use crate::shell::{is_js_space, is_word_char};

fn is_cmd_start(prev: Option<char>) -> bool {
    match prev {
        None => true,
        Some(c) => is_js_space(c) || matches!(c, ';' | '&' | '|' | '('),
    }
}

fn is_word_boundary(ch: Option<char>) -> bool {
    !ch.is_some_and(is_word_char)
}

fn begins(word: &str, expected: &str) -> bool {
    word.strip_prefix(expected).is_some_and(|rest| is_word_boundary(rest.chars().next()))
}

fn says(text: &str, expected: &str) -> bool {
    text.match_indices(expected).any(|(at, _)| is_word_boundary(text[at + expected.len()..].chars().next()))
}

fn find_word(lower: &str, word: &str, cmd_start_only: bool) -> Vec<usize> {
    let mut hits = Vec::new();
    for (at, _) in lower.match_indices(word) {
        let prev = lower[..at].chars().next_back();
        let next = lower[at + word.len()..].chars().next();
        let left_ok = if cmd_start_only { is_cmd_start(prev) } else { is_word_boundary(prev) };
        if left_ok && is_word_boundary(next) {
            hits.push(at + word.len());
        }
    }
    hits
}

fn has_rm_rf(lower: &str) -> bool {
    for after in find_word(lower, "rm", true) {
        let tail = &lower[after..];
        if !tail.starts_with(is_js_space) {
            continue;
        }
        for tok in tail.split_whitespace() {
            if !tok.starts_with('-') {
                break;
            }
            if tok[1..].contains(['r', 'f']) {
                return true;
            }
        }
    }
    false
}

fn has_win_delete_tree(lower: &str) -> bool {
    for cmd in ["rmdir", "rd", "del", "erase"] {
        for after in find_word(lower, cmd, true) {
            let tail = &lower[after..];
            if tail.starts_with(is_js_space) && says(tail, "/s") {
                return true;
            }
        }
    }
    false
}

fn has_remove_item_force(lower: &str) -> bool {
    for after in find_word(lower, "remove-item", false) {
        let tail = &lower[after..];
        if says(tail, "-recurse") || says(tail, "-force") {
            return true;
        }
    }
    false
}

fn has_elevation(lower: &str) -> bool {
    ["sudo", "su", "doas", "runas"].iter().any(|cmd| {
        find_word(lower, cmd, true)
            .into_iter()
            .any(|after| lower[after..].starts_with(is_js_space))
    })
}

fn has_dangerous_git(lower: &str) -> bool {
    for after in find_word(lower, "git", false) {
        let tail = &lower[after..];
        if !tail.starts_with(is_js_space) {
            continue;
        }
        let words: Vec<&str> = tail.split_whitespace().collect();
        let Some(&sub) = words.first() else { continue };
        let next = words.get(1).copied().unwrap_or("");
        let dangerous = match sub {
            "reset" => next.starts_with("--hard"),
            "clean" => next.starts_with('-') && next.contains('f'),
            "checkout" => next == "--" && words.len() > 2,
            "branch" => begins(next, "-d"),
            _ => sub.starts_with("filter-branch") || sub.starts_with("filter-repo"),
        };
        let forced = begins(sub, "push")
            && words[1..].iter().any(|&w| begins(w, "-f") || w.contains("--force") || (w.starts_with('+') && w.len() > 1));
        if dangerous || forced {
            return true;
        }
    }
    false
}

fn has_pipe_to_shell(lower: &str) -> bool {
    let fetchers = [
        "curl",
        "wget",
        "iwr",
        "invoke-webrequest",
        "irm",
        "invoke-restmethod",
    ];
    let shells = [
        "sh",
        "bash",
        "zsh",
        "pwsh",
        "powershell",
        "iex",
        "invoke-expression",
        "python",
        "python3",
        "node",
    ];
    for fetcher in fetchers {
        for after in find_word(lower, fetcher, false) {
            let tail = &lower[after..];
            if let Some((_, piped)) = tail.split_once('|') {
                let target = piped.trim_start_matches(is_js_space);
                if shells.iter().any(|shell| begins(target, shell)) {
                    return true;
                }
            }
        }
    }
    false
}

fn has_perm_sweep(lower: &str) -> bool {
    ["chmod", "chown", "icacls", "takeown"].iter().any(|cmd| {
        find_word(lower, cmd, false).into_iter().any(|after| {
            let tail = &lower[after..];
            tail.split_whitespace().skip(usize::from(!tail.starts_with(is_js_space))).any(|w| begins(w, "-r") || begins(w, "777")) || says(tail, "/t")
        })
    })
}

fn has_system_wipe(lower: &str) -> bool {
    for cmd in ["mkfs", "diskpart", "fdisk", "shutdown", "reboot", "halt", "poweroff"] {
        if !find_word(lower, cmd, true).is_empty() {
            return true;
        }
    }
    for after in find_word(lower, "dd", true) {
        if lower[after..]
            .trim_start_matches(is_js_space)
            .starts_with("if=")
        {
            return true;
        }
    }
    for after in find_word(lower, "format", true) {
        let tail = lower[after..].trim_start_matches(is_js_space).as_bytes();
        if tail.len() >= 2 && tail[0].is_ascii_alphabetic() && tail[1] == b':' {
            return true;
        }
    }
    false
}

fn is_path_left(prev: Option<char>) -> bool {
    match prev {
        None => true,
        Some(c) => is_js_space(c) || matches!(c, '\\' | '/' | ':' | '=' | '@' | '"' | '\''),
    }
}

fn is_path_right(next: Option<char>) -> bool {
    match next {
        None => true,
        Some(c) => is_js_space(c) || matches!(c, '\\' | '/' | '"' | '\'' | ';' | '|' | '&' | ',' | ')'),
    }
}

fn has_etc_or_proc_or_hook_dir(lower: &str) -> bool {
    for (at, _) in lower.match_indices("/etc") {
        let prev = lower[..at].chars().next_back();
        let next = lower[at + 4..].chars().next();
        if prev.is_none_or(is_js_space) && next.is_none_or(|c| c == '/' || is_js_space(c)) {
            return true;
        }
    }
    if lower.contains("fuyu-antigravity-approval") || lower.contains("fuyu-next") {
        return true;
    }
    for (at, _) in lower.match_indices("relay.json") {
        let prev = lower[..at].chars().next_back();
        let next = lower[at + 10..].chars().next();
        if prev.is_none_or(|c| is_js_space(c) || matches!(c, '\\' | '/' | '"' | '\'')) && is_word_boundary(next) {
            return true;
        }
    }
    for (at, _) in lower.match_indices("/proc/") {
        let rest = &lower[at + 6..];
        if let Some((pid, after)) = rest.split_once("/environ")
            && !pid.is_empty()
            && !pid.contains('/')
            && !pid.chars().any(is_js_space)
            && is_word_boundary(after.chars().next())
        {
            return true;
        }
    }
    false
}

fn has_secret_paths(lower: &str) -> bool {
    for dir in [".ssh", ".aws", ".gnupg", ".kube"] {
        for (at, _) in lower.match_indices(dir) {
            let prev = lower[..at].chars().next_back();
            let next = lower[at + dir.len()..].chars().next();
            if is_path_left(prev)
                && next.is_none_or(|c| is_js_space(c) || matches!(c, '\\' | '/' | '"' | '\'' | ';' | '|' | '&'))
            {
                return true;
            }
        }
    }
    if lower.contains("/.docker/config") || lower.contains("\\.docker\\config") {
        return true;
    }
    for file in [".netrc", "_netrc", ".npmrc", ".pypirc", ".git-credentials", ".envrc"] {
        for (at, _) in lower.match_indices(file) {
            let prev = lower[..at].chars().next_back();
            let next = lower[at + file.len()..].chars().next();
            if is_path_left(prev) && is_path_right(next) {
                return true;
            }
        }
    }
    for (at, _) in lower.match_indices(".env") {
        let prev = lower[..at].chars().next_back();
        if !is_path_left(prev) {
            continue;
        }
        let rest = &lower[at + 4..];
        if is_path_right(rest.chars().next()) {
            return true;
        }
        if let Some(after_dot) = rest.strip_prefix('.') {
            let end = after_dot
                .find(|c: char| !(is_word_char(c) || matches!(c, '.' | '-')))
                .unwrap_or(after_dot.len());
            let suffix = &after_dot[..end];
            if !suffix.is_empty()
                && !suffix.starts_with("example")
                && !suffix.starts_with("sample")
                && !suffix.starts_with("template")
                && is_path_right(after_dot[end..].chars().next())
            {
                return true;
            }
        }
    }
    false
}

fn has_gemini_sensitive(lower: &str) -> bool {
    for (at, _) in lower.match_indices(".gemini") {
        let rest = &lower[at + 7..];
        if rest.starts_with(['/', '\\', '.']) {
            let trimmed = rest.trim_start_matches(['/', '\\', '.']);
            if let Some(after_cfg) = trimmed.strip_prefix("config")
                && after_cfg.starts_with(['/', '\\', '.'])
                && after_cfg.trim_start_matches(['/', '\\', '.']).starts_with("plugins")
            {
                return true;
            }
            let token_end = rest
                .find(|c: char| is_js_space(c) || matches!(c, '"' | '\'' | ';' | '|' | '&'))
                .unwrap_or(rest.len());
            if rest[..token_end].contains(['*', '?', '[']) {
                return true;
            }
        }
        let before = &lower[..at];
        let trimmed_before = before.trim_end_matches(['/', '\\']);
        let rooted = trimmed_before.len() < before.len()
            && (trimmed_before.ends_with('~')
                || trimmed_before.ends_with("$home")
                || trimmed_before.ends_with("${home}")
                || trimmed_before.ends_with("$env:userprofile")
                || trimmed_before.ends_with("%userprofile%")
                || trimmed_before.contains("/users/")
                || trimmed_before.contains("\\users\\")
                || trimmed_before.contains("/home/"));
        if rooted {
            let is_end = |next: Option<char>| match next {
                None => true,
                Some(c) => is_js_space(c) || matches!(c, '"' | '\'' | ';' | '|' | '&' | ',' | ')'),
            };
            if is_end(rest.chars().next()) {
                return true;
            }
            if rest.starts_with(['/', '\\']) {
                let sub = rest.trim_start_matches(['/', '\\', '.']);
                if sub.is_empty() || is_end(sub.chars().next()) {
                    return true;
                }
                if let Some(after_cfg) = sub.strip_prefix("config")
                    && (is_end(after_cfg.chars().next())
                        || (after_cfg.starts_with(['/', '\\'])
                            && is_end(after_cfg.trim_start_matches(['/', '\\', '.']).chars().next())))
                {
                    return true;
                }
            }
        }
    }
    false
}

fn loosely(lower: &str, tool: &str, wanted: &[&str]) -> bool {
    find_word(lower, tool, false).into_iter().any(|after| {
        let mut words = lower[after..].split_whitespace();
        lower[after..].starts_with(is_js_space) && wanted.iter().all(|expected| words.next().is_some_and(|word| word.starts_with(expected)))
    })
}

fn has_home_secrets(lower: &str) -> bool {
    [".ssh", ".aws", ".gnupg", ".kube", ".docker/config", ".docker\\config"].iter().any(|folder| {
        lower.match_indices(folder).any(|(at, _)| {
            let Some(before) = lower[..at].strip_suffix(['/', '\\']) else { return false };
            if ["~", "$home", "%userprofile%"].iter().any(|home| before.ends_with(home)) {
                return true;
            }
            let Some(cut) = before.rfind(['/', '\\']) else { return false };
            let (parent, user) = before.split_at(cut);
            let user = &user[1..];
            !user.is_empty() && !user.contains(is_js_space) && ["/users", "\\users", "/home"].iter().any(|root| parent.ends_with(root))
        })
    })
}

fn has_publish_or_destructive_ops(lower: &str) -> bool {
    let follows = |tool: &str, wanted: &[&str]| {
        find_word(lower, tool, false).into_iter().any(|after| {
            let mut words = lower[after..].split_whitespace();
            let mut pattern = wanted.iter();
            pattern.all(|expected| {
                words.next().is_some_and(|word| {
                    if expected.ends_with('-') { word.starts_with(expected) } else { begins(word, expected) }
                })
            })
        })
    };
    ["npm", "pnpm", "yarn", "cargo", "twine", "gem"].iter().any(|tool| follows(tool, &["publish"]))
        || follows("gh", &["repo", "delete"])
        || follows("gh", &["release", "delete"])
        || follows("gh", &["secret", "set"])
        || loosely(lower, "kubectl", &["delete"])
        || loosely(lower, "terraform", &["destroy"])
        || loosely(lower, "docker", &["system", "prune"])
        || follows("drop", &["table"])
        || follows("drop", &["database"])
        || follows("drop", &["schema"])
        || follows("truncate", &["table"])
        || follows("security", &["delete-"])
        || follows("security", &["dump-"])
        || follows("cmdkey", &["/delete"])
        || follows("reg", &["delete"])
        || ["rm", "rmi"].iter().any(|removal| {
            find_word(lower, "docker", false).into_iter().any(|after| {
                let mut words = lower[after..].split_whitespace();
                words.next() == Some(*removal) && words.any(|w| w.starts_with('-') && w.contains('f'))
            })
        })
}

pub fn is_high_risk(command: &str) -> bool {
    let lower = command.to_ascii_lowercase();
    has_rm_rf(&lower)
        || has_win_delete_tree(&lower)
        || has_remove_item_force(&lower)
        || has_elevation(&lower)
        || has_dangerous_git(&lower)
        || has_pipe_to_shell(&lower)
        || has_perm_sweep(&lower)
        || has_system_wipe(&lower)
        || has_etc_or_proc_or_hook_dir(&lower)
        || has_secret_paths(&lower)
        || has_home_secrets(&lower)
        || has_gemini_sensitive(&lower)
        || has_publish_or_destructive_ops(&lower)
}
