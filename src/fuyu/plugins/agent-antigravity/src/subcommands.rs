use crate::shell::is_word_char;

const GH_TOPICS: &[&str] = &[
    "auth", "cache", "codespace", "config", "extension", "gist", "gpg-key", "issue", "label", "org", "pr", "project",
    "release", "repo", "ruleset", "run", "secret", "ssh-key", "variable", "workflow",
];
const GH_ACTIONS: &[&str] = &["list", "view", "status", "diff", "checks"];

const PACKAGE_FLAGS: &[&str] = &[
    "--json", "--depth", "--all", "-a", "--long", "-l", "--parseable", "-p", "--global", "-g", "--prod",
    "--production", "-P", "--dev", "-D", "--recursive", "-r", "--only-projects", "--filter", "-F", "--dir", "-C",
    "--omit", "--include", "--workspace", "-w", "--workspaces", "--ws", "--silent", "-s", "--color", "--no-color",
    "--loglevel", "--prefix", "--cwd", "--pattern",
];

const CARGO_FLAGS: &[&str] = &[
    "-d", "--duplicates", "-i", "--invert", "-p", "--package", "--depth", "--prefix", "-e", "--edges", "-f",
    "--format", "-F", "--features", "--all-features", "--no-default-features", "--target", "--workspace",
    "--no-dedupe", "--format-version", "--no-deps", "--filter-platform", "--limit", "--charset", "-q", "--quiet",
    "-v", "--verbose", "--color", "--manifest-path", "--offline", "--locked", "--frozen",
];

const GIT_VERBS: &[&str] = &[
    "status", "diff", "log", "show", "blame", "rev-parse", "ls-files", "remote", "describe", "shortlog", "branch",
    "tag", "stash", "rev-list", "ls-tree", "cat-file", "merge-base", "grep", "reflog", "worktree", "config",
];
const GIT_GLOBAL_VALUES: &[&str] = &["-C", "--git-dir", "--work-tree", "--namespace"];
const GIT_GLOBAL_SWITCHES: &[&str] = &[
    "--no-pager", "-P", "--paginate", "-p", "--bare", "--no-replace-objects", "--literal-pathspecs",
    "--glob-pathspecs", "--noglob-pathspecs", "--icase-pathspecs", "--no-optional-locks",
];
const CONFIG_SCOPES: &[&str] = &[
    "--global", "--local", "--system", "--worktree", "--show-origin", "--show-scope", "-z", "--null", "--includes",
];

const KUBECTL_REDIRECTS: &[&str] = &[
    "--cache-dir", "--kubeconfig", "--server", "--insecure-skip-tls-verify", "--token", "--user", "--cluster",
];

pub fn flag_name(arg: &str) -> &str {
    arg.split('=').next().unwrap_or(arg)
}

pub fn long_flag(args: &[String], names: &[&str]) -> bool {
    args.iter().any(|arg| {
        let given = flag_name(arg);
        given.len() > 2 && given.starts_with("--") && names.iter().any(|name| name.starts_with(given))
    })
}

pub fn reads_environment(filter: &str) -> bool {
    if filter.contains("$ENV") || filter.contains("$__prog") {
        return true;
    }
    let bytes = filter.as_bytes();
    for (idx, window) in bytes.windows(3).enumerate() {
        if window == b"env" {
            let prev_ok = idx == 0 || {
                let p = bytes[idx - 1] as char;
                p != '.' && p != '"' && !is_word_char(p)
            };
            let next_ok = bytes.get(idx + 3).is_none_or(|&n| !is_word_char(n as char));
            if prev_ok && next_ok {
                return true;
            }
        }
    }
    false
}

fn only_known_flags(args: &[String], known: &[&str]) -> bool {
    args.iter().all(|arg| !arg.starts_with('-') || known.contains(&flag_name(arg)))
}

fn is_git_remote_name(arg: &str) -> bool {
    let mut chars = arg.chars();
    chars.next().is_some_and(is_word_char) && chars.all(|c| is_word_char(c) || matches!(c, '.' | '-'))
}

fn remote_only_reads(args: &[String]) -> bool {
    let rest: Vec<&str> = args
        .iter()
        .map(String::as_str)
        .filter(|&arg| arg != "-v" && arg != "--verbose")
        .collect();
    if rest.is_empty() {
        return true;
    }
    let allowed: &[&str] = match rest[0] {
        "show" => &["-n"],
        "get-url" => &["--push", "--all"],
        _ => return false,
    };
    rest[1..].iter().all(|arg| allowed.contains(arg) || is_git_remote_name(arg))
}

fn is_secret_setting(arg: &str) -> bool {
    let lower = arg.to_ascii_lowercase();
    ["extraheader", "token", "passw", "secret", "credential"]
        .iter()
        .any(|needle| lower.contains(needle))
}

fn config_only_reads(args: &[String]) -> bool {
    let filtered: Vec<&str> = args
        .iter()
        .map(String::as_str)
        .filter(|arg| !CONFIG_SCOPES.contains(arg))
        .collect();
    let Some((&action, rest)) = filtered.split_first() else {
        return false;
    };
    matches!(action, "--get" | "--get-all")
        && !rest.is_empty()
        && rest.iter().all(|arg| !arg.starts_with('-') && !is_secret_setting(arg))
}

fn is_tag_flag(arg: &str) -> bool {
    if arg == "-l" || arg == "--list" {
        return true;
    }
    if let Some(digits) = arg.strip_prefix("-n") {
        return digits.chars().all(|c| c.is_ascii_digit());
    }
    let name = flag_name(arg);
    matches!(
        name,
        "--sort" | "--format" | "--contains" | "--no-contains" | "--merged" | "--no-merged" | "--points-at"
    )
}

fn git_only_reads(verb: &str, args: &[String]) -> bool {
    if long_flag(args, &["--output", "--ext-diff"]) {
        return false;
    }
    match verb {
        "remote" => remote_only_reads(args),
        "branch" => {
            let has_list = args.iter().any(|a| a == "--list");
            args.iter().all(|arg| {
                (!arg.starts_with('-') && has_list)
                    || (arg.starts_with('-')
                        && arg.len() > 1
                        && arg[1..].chars().all(|c| matches!(c, 'a' | 'r' | 'v')))
                    || matches!(
                        arg.as_str(),
                        "--all" | "--remotes" | "--verbose" | "--list" | "--show-current" | "--no-color"
                    )
            })
        }
        "tag" => {
            let listing = args.iter().any(|a| a == "-l" || a == "--list");
            args.iter().all(|arg| if arg.starts_with('-') { is_tag_flag(arg) } else { listing })
        }
        "stash" => args.first().is_some_and(|a| a == "list" || a == "show"),
        "cat-file" => {
            args.first().is_some_and(|a| matches!(a.as_str(), "-p" | "-t" | "-s" | "-e"))
                && args[1..].iter().all(|a| !a.starts_with('-'))
        }
        "grep" => {
            !long_flag(args, &["--open-files-in-pager"])
                && !args.iter().any(|a| {
                    a.strip_prefix('-')
                        .is_some_and(|rest| !rest.starts_with('-') && rest.contains('O'))
                })
        }
        "reflog" => !args.iter().any(|a| matches!(a.as_str(), "expire" | "delete" | "drop" | "write")),
        "worktree" => {
            args.first().is_some_and(|a| a == "list")
                && args[1..]
                    .iter()
                    .all(|a| matches!(a.as_str(), "--porcelain" | "-v" | "--verbose" | "-z"))
        }
        "config" => config_only_reads(args),
        _ => true,
    }
}

fn is_registry_word(arg: &str) -> bool {
    let rest = if let Some(scoped) = arg.strip_prefix('@') {
        let Some((scope, tail)) = scoped.split_once('/') else { return false };
        if scope.is_empty() || !scope.chars().all(|c| is_word_char(c) || matches!(c, '.' | '-')) {
            return false;
        }
        tail
    } else {
        arg
    };
    let (pkg, ver) = match rest.split_once('@') {
        Some((p, v)) => (p, Some(v)),
        None => (rest, None),
    };
    !pkg.is_empty()
        && pkg.chars().all(|c| is_word_char(c) || matches!(c, '.' | '-'))
        && ver.is_none_or(|v| {
            !v.is_empty()
                && v.chars()
                    .all(|c| is_word_char(c) || matches!(c, '.' | '^' | '~' | '<' | '>' | '=' | '*' | '+' | '-'))
        })
}

fn packages_only_read(verb: &str, args: &[String]) -> bool {
    if !only_known_flags(args, PACKAGE_FLAGS) {
        return false;
    }
    (!matches!(verb, "view" | "info")) || args.iter().all(|arg| arg.starts_with('-') || is_registry_word(arg))
}

fn cargo_only_reads(verb: &str, args: &[String], all: &[String]) -> bool {
    only_known_flags(args, CARGO_FLAGS)
        && (verb == "search" || all.iter().any(|a| a == "--locked" || a == "--frozen"))
}

fn mentions_kubectl_secrets(arg: &str) -> bool {
    let lower = arg.to_ascii_lowercase();
    for part in lower.split([',', '/']) {
        let head = part.split('.').next().unwrap_or(part);
        if matches!(head, "secret" | "secrets") {
            return true;
        }
    }
    false
}

fn is_kubectl_short_flag(arg: &str, target: &[char]) -> bool {
    let Some(rest) = arg.strip_prefix('-') else { return false };
    if rest.starts_with('-') || rest.is_empty() {
        return false;
    }
    let mut chars = rest.chars();
    loop {
        match chars.next() {
            Some(c) if target.contains(&c) => return true,
            Some('A' | 'w' | 'R' | 'L') => {}
            _ => return false,
        }
    }
}

fn kubectl_only_reads(verb: &str, args: &[String]) -> bool {
    let redirected = args.iter().any(|arg| {
        KUBECTL_REDIRECTS.contains(&flag_name(arg)) || is_kubectl_short_flag(arg, &['s'])
    });
    if redirected {
        return false;
    }
    verb == "logs"
        || !args.iter().any(|arg| {
            mentions_kubectl_secrets(arg)
                || matches!(flag_name(arg), "--raw" | "--filename" | "--kustomize")
                || is_kubectl_short_flag(arg, &['f', 'k'])
        })
}

fn docker_only_reads(args: &[String], all: &[String]) -> bool {
    let before_len = all.len().saturating_sub(args.len() + 1);
    let before = &all[..before_len];
    let bad_sub = args.iter().any(|arg| {
        arg.starts_with("-H") || arg.starts_with("--host") || arg.starts_with("--config")
    });
    if bad_sub {
        return false;
    }
    before.iter().enumerate().all(|(idx, arg)| {
        if !(arg.starts_with("-H") || arg.starts_with("--host")) {
            return true;
        }
        let target = if let Some((_, val)) = arg.split_once('=') {
            val
        } else {
            before.get(idx + 1).map_or("", String::as_str)
        };
        target.starts_with("unix:") || target.starts_with("npipe:")
    })
}

fn after_globals<'a>(args: &'a [String], values: &[&str], switches: &[&str]) -> &'a [String] {
    let mut idx = 0;
    while idx < args.len() && args[idx].starts_with('-') {
        let arg = args[idx].as_str();
        if switches.contains(&arg) {
            idx += 1;
        } else if values.contains(&arg) {
            if idx + 2 > args.len() {
                return &[];
            }
            idx += 2;
        } else if arg.contains('=') && values.contains(&flag_name(arg)) {
            idx += 1;
        } else {
            return &[];
        }
    }
    &args[idx..]
}

fn gh_only_reads(args: &[String]) -> bool {
    let rest = after_globals(args, &["-R", "--repo", "--hostname"], &[]);
    let Some(topic) = rest.first().map(String::as_str) else { return false };
    if topic == "status" {
        return true;
    }
    let Some(action) = rest.get(1).map(String::as_str) else { return false };
    if !GH_TOPICS.contains(&topic) || !GH_ACTIONS.contains(&action) {
        return false;
    }
    let tail = &rest[2..];
    if topic == "auth"
        && tail.iter().any(|arg| {
            flag_name(arg) == "--show-token"
                || arg
                    .strip_prefix('-')
                    .is_some_and(|s| !s.starts_with('-') && s.contains('t'))
        })
    {
        return false;
    }
    let picks_workflow = topic == "run" && action == "list";
    !tail.iter().any(|arg| {
        flag_name(arg) == "--web"
            || (!picks_workflow
                && arg
                    .strip_prefix('-')
                    .is_some_and(|s| s.chars().all(is_word_char) && s.contains('w')))
            || reads_environment(arg)
    })
}

pub fn subcommand_only_reads(name: &str, args: &[String]) -> Option<bool> {
    if name == "gh" {
        return Some(gh_only_reads(args));
    }
    let (verbs, values, switches): (&[&str], &[&str], &[&str]) = match name {
        "git" => (GIT_VERBS, GIT_GLOBAL_VALUES, GIT_GLOBAL_SWITCHES),
        "npm" => (
            &["ls", "list", "view", "info", "outdated", "why", "explain"],
            &["--prefix", "-w", "--workspace", "--loglevel"],
            &["--silent", "-s", "--workspaces", "--ws", "--json"],
        ),
        "pnpm" => (
            &["ls", "list", "why", "outdated"],
            &["-C", "--dir", "-F", "--filter"],
            &["--silent", "-s", "--offline"],
        ),
        "yarn" => (&["info", "why"], &["--cwd"], &["--silent", "-s", "--json"]),
        "docker" => (
            &["ps", "images", "version", "info", "inspect", "logs"],
            &["-H", "--host", "-c", "--context", "-l", "--log-level"],
            &["-D", "--debug", "--tls", "--tlsverify"],
        ),
        "cargo" => (
            &["tree", "metadata", "search"],
            &["--manifest-path", "--color"],
            &["--quiet", "-q", "--verbose", "-v", "--offline", "--frozen", "--locked"],
        ),
        "kubectl" => (
            &["get", "describe", "logs", "version"],
            &["-n", "--namespace", "--context", "--request-timeout"],
            &[],
        ),
        _ => return None,
    };
    let tail = after_globals(args, values, switches);
    let Some(verb) = tail.first().map(String::as_str) else {
        return Some(false);
    };
    if !verbs.contains(&verb) {
        return Some(false);
    }
    let rest = &tail[1..];
    let ok = match name {
        "git" => git_only_reads(verb, rest),
        "npm" | "pnpm" | "yarn" => packages_only_read(verb, rest),
        "docker" => docker_only_reads(rest, args),
        "cargo" => cargo_only_reads(verb, rest, args),
        "kubectl" => kubectl_only_reads(verb, rest),
        _ => false,
    };
    Some(ok)
}
