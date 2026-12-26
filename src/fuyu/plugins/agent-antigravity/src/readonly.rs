use crate::high_risk::is_high_risk;
use crate::model::MAX_READ_CHARS;
use crate::sed::sed_only_prints;
use crate::shell::{
    CMD, CommandPart, Words, is_js_space, is_windows, is_word_char, read_words, readings, scan_command,
    starts_with_rule,
};
use crate::subcommands::{long_flag, reads_environment, subcommand_only_reads};

const POSIX_READ_ONLY: &[&str] = &[
    "ls", "pwd", "cat", "head", "tail", "less", "more", "wc", "echo", "printf", "which", "whoami", "rg", "grep",
    "tree", "stat", "file", "du", "df", "date", "uname", "hostname", "nl", "shasum", "jq", "test", "[", "command",
    "true", "cd", "find", "sed", "basename", "dirname", "realpath", "readlink", "cut", "tr", "sort", "uniq", "diff",
    "cmp", "id", "uptime", "ps",
];

const POWERSHELL_READ_ONLY: &[&str] = &[
    "dir", "type", "findstr", "get-childitem", "get-content", "get-location", "get-item", "get-itemproperty",
    "select-string", "test-path", "resolve-path", "split-path", "join-path", "get-command", "get-date", "get-host",
    "get-process", "get-service", "get-variable", "get-alias", "get-help", "get-filehash", "set-location",
    "select-object", "where-object", "measure-object", "format-table", "format-list", "format-wide", "sort-object",
    "group-object", "out-string", "convertto-json", "convertfrom-json", "get-unique", "compare-object",
];

const POWERSHELL_ALIASES: &[&str] = &[
    "gci", "gc", "gl", "gi", "gp", "sls", "gcm", "gps", "gsv", "gv", "gal", "select", "where", "measure", "ft", "fl",
    "fw", "group", "gu", "compare",
];

const DISPLAY_VARIABLES: &[&str] = &[
    "LANG", "LANGUAGE", "TZ", "TERM", "COLUMNS", "LINES", "NO_COLOR", "FORCE_COLOR", "CLICOLOR", "CLICOLOR_FORCE",
    "CI", "DEBUG", "NODE_ENV", "RUST_LOG", "RUST_BACKTRACE", "GIT_OPTIONAL_LOCKS", "GIT_TERMINAL_PROMPT",
    "GH_PROMPT_DISABLED", "GH_NO_UPDATE_NOTIFIER", "NO_UPDATE_NOTIFIER",
];

const FIND_WRITERS: &[&str] = &[
    "-delete", "-exec", "-execdir", "-ok", "-okdir", "-fprint", "-fprint0", "-fprintf", "-fls",
];
const HOSTNAME_QUERIES: &[&str] = &["-f", "-s", "-i", "-I", "-d", "-a", "-A", "--fqdn", "--short"];
const DATE_VALUE_FLAGS: &[&str] = &["-d", "-r", "--date", "--reference"];
const UNIQ_VALUE_FLAGS: &[&str] = &["-f", "-s", "-w"];
const PAGER_LONG_FLAGS: &[&str] = &[
    "--no-init",
    "--quit-if-one-screen",
    "--RAW-CONTROL-CHARS",
    "--chop-long-lines",
    "--LINE-NUMBERS",
    "--line-numbers",
    "--ignore-case",
];
const JQ_FLAGS: &[&str] = &[
    "--null-input", "--raw-input", "--slurp", "--compact-output", "--raw-output", "--raw-output0", "--join-output",
    "--ascii-output", "--sort-keys", "--color-output", "--monochrome-output", "--tab", "--indent", "--unbuffered",
    "--stream", "--stream-errors", "--seq", "--arg", "--argjson", "--slurpfile", "--rawfile", "--args", "--jsonargs",
    "--exit-status",
];
const TEST_WORDS: &[&str] = &[
    "-f", "-d", "-e", "-r", "-w", "-x", "-s", "-L", "-h", "-z", "-n", "-a", "-o", "-nt", "-ot", "-ef",
];
const READS_BY_ARGUMENT: &[&str] = &[
    "find", "sed", "sort", "uniq", "tree", "less", "more", "rg", "file", "date", "hostname", "printf", "jq", "test",
    "[", "command", "cd", "set-location", "ps",
];
const COUNTS_ARGUMENTS: &[&str] = &[
    "uniq", "sed", "date", "hostname", "printf", "test", "[", "jq", "command", "cd", "set-location",
];
const FILLS_PATTERNS: &[&str] = &["find", "sort", "uniq", "sed", "tree", "less", "file"];

pub fn is_harmless_assignment(assignment: &str) -> bool {
    let Some((name, value)) = assignment.split_once('=') else { return false };
    if matches!(name, "PAGER" | "GIT_PAGER" | "GH_PAGER") {
        return value.is_empty() || value == "cat";
    }
    DISPLAY_VARIABLES.contains(&name)
        || (name.starts_with("LC_")
            && name.len() > 3
            && name[3..].chars().all(|c| c.is_ascii_uppercase()))
}

fn version_flags(name: &str) -> Option<&'static [&'static str]> {
    Some(match name {
        "node" | "npm" | "pnpm" | "bun" | "docker" | "tsc" => &["--version", "-v"],
        "deno" | "python" | "python3" | "pip" | "pip3" | "uv" | "cargo" | "rustc" | "rustup" | "jq" | "rg"
        | "curl" | "psql" => &["--version", "-V"],
        "ruby" | "perl" | "php" | "bash" | "zsh" | "pwsh" | "swift" | "gcc" | "g++" | "clang" | "clang++"
        | "cmake" | "make" | "ninja" | "sqlite3" => &["--version"],
        "git" | "gh" => &["--version", "version"],
        "go" | "openssl" => &["version"],
        "java" | "javac" => &["--version", "-version"],
        "xcodebuild" | "ffmpeg" => &["-version"],
        "ssh" => &["-V"],
        _ => return None,
    })
}

pub fn is_plain_version_query(name: &str, args: &[String]) -> bool {
    args.len() == 1 && version_flags(name).is_some_and(|flags| flags.contains(&args[0].as_str()))
}

fn is_assignment_prefix(text: &str) -> bool {
    let Some((name, _)) = text.split_once('=') else { return false };
    let mut chars = name.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_') && chars.all(is_word_char)
}

fn is_network_share(arg: &str) -> bool {
    let chars: Vec<char> = arg.chars().collect();
    if chars.len() < 4 || !matches!(chars[0], '\\' | '/') || !matches!(chars[1], '\\' | '/') {
        return false;
    }
    if matches!(chars[2], '\\' | '/') || is_js_space(chars[2]) {
        return false;
    }
    let mut idx = 2;
    while idx < chars.len() && !matches!(chars[idx], '\\' | '/') {
        if is_js_space(chars[idx]) {
            return false;
        }
        idx += 1;
    }
    while idx < chars.len() && matches!(chars[idx], '\\' | '/') {
        idx += 1;
    }
    chars.get(idx).is_some_and(|&c| !matches!(c, '\\' | '/') && !is_js_space(c))
}

fn glob_matches(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    let (mut pi, mut ti) = (0usize, 0usize);
    let (mut star_p, mut star_t) = (None, 0usize);
    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star_p = Some(pi);
            star_t = ti;
            pi += 1;
        } else if let Some(sp) = star_p {
            pi = sp + 1;
            star_t += 1;
            ti = star_t;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

fn fills_into_option(name: &str, arg: &str) -> bool {
    if !arg.contains(['*', '?', '[']) {
        return false;
    }
    if name == "uniq" {
        return true;
    }
    if !arg.starts_with(['-', '*', '?', '[']) {
        return false;
    }
    let plain_pat = !arg.is_empty()
        && arg
            .chars()
            .all(|c| is_word_char(c) || matches!(c, '.' | '/' | '*' | '?' | '-'));
    if name != "find" || !plain_pat {
        return true;
    }
    FIND_WRITERS.iter().any(|writer| glob_matches(arg, writer))
}

fn is_file_ending(text: &str) -> bool {
    text.strip_prefix("*.")
        .is_some_and(|ext| !ext.is_empty() && ext.chars().all(is_word_char))
}

fn is_lone_variable(text: &str) -> bool {
    let Some(rest) = text.strip_prefix('$') else { return false };
    let inner = rest
        .strip_prefix('{')
        .and_then(|s| s.strip_suffix('}'))
        .unwrap_or(rest);
    !inner.is_empty() && inner.chars().all(is_word_char)
}

fn short_flag(args: &[String], check: impl Fn(char) -> bool) -> bool {
    args.iter().any(|arg| {
        let mut chars = arg.chars();
        chars.next() == Some('-')
            && chars.clone().next().is_some_and(|c| c.is_ascii_alphabetic())
            && chars.any(&check)
    })
}

fn positionals<'a>(args: &'a [String], value_flags: &[&str]) -> Vec<&'a str> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        if arg == "--" {
            out.extend(args[i + 1..].iter().map(String::as_str));
            return out;
        }
        if value_flags.contains(&arg) {
            i += 2;
            continue;
        }
        if !arg.starts_with('-') || arg == "-" {
            out.push(arg);
        }
        i += 1;
    }
    out
}

fn pager_only_shows(arg: &str) -> bool {
    if let Some(rest) = arg.strip_prefix('+') {
        let digits_end = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len());
        return matches!(&rest[digits_end..], "" | "G" | "F");
    }
    if arg.starts_with("--") {
        return PAGER_LONG_FLAGS.contains(&arg);
    }
    if !arg.starts_with('-') {
        return true;
    }
    let rest = &arg[1..];
    rest.is_empty()
        || rest.chars().all(|c| c.is_ascii_digit())
        || rest
            .chars()
            .all(|c| "NRSFXiIeEgGmMnqQsuUwW".contains(c))
}

fn is_date_iso(arg: &str) -> bool {
    matches!(
        arg,
        "-I" | "-Idate" | "-Ihours" | "-Iminutes" | "-Iseconds" | "-Ins"
    )
}

fn is_uniq_flag(arg: &str) -> bool {
    if let Some(rest) = arg.strip_prefix("--") {
        if matches!(
            rest,
            "count" | "repeated" | "unique" | "ignore-case" | "zero-terminated"
        ) {
            return true;
        }
        for prefix in ["skip-fields=", "skip-chars=", "check-chars="] {
            if let Some(val) = rest.strip_prefix(prefix) {
                return !val.is_empty() && val.chars().all(|c| c.is_ascii_digit());
            }
        }
        return false;
    }
    if let Some(rest) = arg.strip_prefix('-') {
        if !rest.is_empty() && rest.chars().all(|c| matches!(c, 'c' | 'd' | 'D' | 'u' | 'i' | 'z')) {
            return true;
        }
        let mut chars = rest.chars();
        if matches!(chars.next(), Some('f' | 's' | 'w')) {
            return chars.all(|c| c.is_ascii_digit());
        }
    }
    false
}

fn printf_stores(fmt: &str) -> bool {
    let bytes = fmt.as_bytes();
    for i in 0..bytes.len() {
        if bytes[i] != b'%' {
            continue;
        }
        let mut cur = i + 1;
        while cur < bytes.len() && (b"-+ #.*".contains(&bytes[cur]) || bytes[cur].is_ascii_digit()) {
            cur += 1;
        }
        while cur < bytes.len() && b"hlLqjzt".contains(&bytes[cur]) {
            cur += 1;
        }
        if bytes.get(cur) == Some(&b'n') {
            return true;
        }
    }
    false
}

fn test_only_compares(args: &[String]) -> bool {
    args.iter().all(|arg| {
        (!arg.starts_with('-') || TEST_WORDS.contains(&arg.as_str()))
            && !arg.contains(['[', '`'])
            && !arg.contains("$(")
    })
}

fn is_plain_folder(arg: &str) -> bool {
    let rest = if let Some(after) = arg.strip_prefix('~') {
        after
    } else if arg.len() >= 2
        && arg.as_bytes()[0].is_ascii_alphabetic()
        && arg.as_bytes()[1] == b':'
    {
        &arg[2..]
    } else {
        arg
    };
    rest.chars().all(|c| {
        c.is_alphabetic()
            || c.is_numeric()
            || matches!(c, '_' | ' ' | '.' | '@' | '\\' | '/' | '+' | '-')
    })
}

pub fn only_reads(name: &str, args: &[String]) -> bool {
    match name {
        "find" => !args.iter().any(|arg| FIND_WRITERS.contains(&arg.as_str())),
        "sed" => sed_only_prints(args),
        "sort" => {
            if long_flag(args, &["--output", "--compress-program"]) {
                return false;
            }
            if args.iter().any(|arg| {
                let lower = arg.to_ascii_lowercase();
                lower.starts_with("/o") && !lower[2..].contains('/')
            }) {
                return false;
            }
            let filtered: Vec<String> = args
                .iter()
                .filter(|arg| !matches!(arg.to_ascii_lowercase().as_str(), "-property" | "-descending"))
                .cloned()
                .collect();
            !short_flag(&filtered, |c| matches!(c, 'o' | 'O'))
        }
        "tree" => !short_flag(args, |c| matches!(c, 'o' | 'O' | 'R')),
        "less" | "more" => args.iter().all(|arg| pager_only_shows(arg)),
        "rg" => !long_flag(args, &["--pre", "--hostname-bin"]),
        "file" => !short_flag(args, |c| c == 'C') && !long_flag(args, &["--compile"]),
        "env" => args.is_empty(),
        "printf" => {
            !args.first().is_some_and(|a| a.starts_with('-'))
                && !args.first().is_some_and(|a| printf_stores(a))
        }
        "date" => {
            let filtered: Vec<String> = args.iter().filter(|a| !is_date_iso(a)).cloned().collect();
            !long_flag(args, &["--set"])
                && !short_flag(&filtered, |c| c == 's')
                && positionals(args, DATE_VALUE_FLAGS)
                    .into_iter()
                    .all(|arg| arg.starts_with('+') || arg.eq_ignore_ascii_case("/t"))
        }
        "hostname" => args.iter().all(|arg| HOSTNAME_QUERIES.contains(&arg.as_str())),
        "uniq" => {
            args.iter()
                .all(|arg| arg == "-" || arg == "--" || !arg.starts_with('-') || is_uniq_flag(arg))
                && positionals(args, UNIQ_VALUE_FLAGS).len() < 2
        }
        "jq" => args.iter().all(|arg| {
            let flag_ok = !arg.starts_with('-')
                || JQ_FLAGS.contains(&arg.as_str())
                || arg
                    .strip_prefix('-')
                    .is_some_and(|s| !s.is_empty() && s.chars().all(|c| "nRscrjaSCMe".contains(c)));
            flag_ok && !reads_environment(arg)
        }),
        "test" => test_only_compares(args),
        "[" => args.last().map(String::as_str) == Some("]") && test_only_compares(&args[..args.len() - 1]),
        "command" => {
            args.len() > 1
                && matches!(args[0].as_str(), "-v" | "-V")
                && args[1..].iter().all(|arg| !arg.starts_with('-'))
        }
        "ps" => !args.iter().enumerate().any(|(at, arg)| {
            if let Some(rest) = arg.strip_prefix('-') {
                let alpha_end = rest.find(|c: char| !c.is_ascii_alphabetic()).unwrap_or(rest.len());
                rest[..alpha_end].contains('E')
            } else {
                let prev_dash = at > 0 && args[at - 1].starts_with('-');
                !prev_dash && arg.chars().all(|c| c.is_ascii_alphabetic()) && arg.contains(['e', 'E'])
            }
        }),
        "cd" => {
            args.is_empty()
                || (args.len() == 1 && !args[0].starts_with(['-', '+']) && !args[0].is_empty() && is_plain_folder(&args[0]))
        }
        _ => true,
    }
}

fn call_only_reads(words: &Words, piped: bool, platform: &str, runs_on: bool) -> bool {
    if words.odd || words.tokens.is_empty() {
        return false;
    }
    let mut start = 0;
    while start < words.tokens.len() && is_assignment_prefix(&words.tokens[start].text) {
        if !is_harmless_assignment(&words.tokens[start].text) {
            return false;
        }
        start += 1;
    }
    let Some((head, rest)) = words.tokens[start..].split_first() else {
        return false;
    };
    if head.open || head.expands {
        return false;
    }
    let lower = head.text.to_ascii_lowercase();
    let name = match lower.as_str() {
        "npm.cmd" => "npm",
        "pnpm.cmd" => "pnpm",
        "yarn.cmd" => "yarn",
        _ => lower.strip_suffix(".exe").unwrap_or(&lower),
    };
    let args: Vec<String> = rest.iter().map(|tok| tok.text.clone()).collect();
    if args.iter().any(|arg| is_network_share(arg)) {
        return false;
    }
    let windows = is_windows(platform);
    if windows && name == "sort" && args.iter().any(|arg| arg.to_ascii_lowercase().starts_with("/o")) {
        return false;
    }
    if windows && FILLS_PATTERNS.contains(&name) && args.iter().any(|arg| fills_into_option(name, arg)) {
        return false;
    }
    let ver_args = if runs_on && !args.is_empty() { &args[..1] } else { &args[..] };
    if is_plain_version_query(name, ver_args) {
        return !piped;
    }
    let changes_folder = matches!(name, "cd" | "set-location");
    if runs_on && changes_folder {
        return true;
    }
    let unsettled = rest.iter().any(|tok| {
        tok.splits || (tok.open && !(name == "find" && is_file_ending(&tok.text)))
    });
    if let Some(via_sub) = subcommand_only_reads(name, &args) {
        if !via_sub {
            return false;
        }
        return if name == "gh" {
            rest.iter()
                .all(|tok| !tok.globs && (!tok.splits || is_lone_variable(&tok.text)))
        } else {
            !unsettled
        };
    }
    if READS_BY_ARGUMENT.contains(&name) && unsettled {
        return false;
    }
    if name == "sed" && rest.iter().any(|tok| tok.expands) {
        return false;
    }
    if COUNTS_ARGUMENTS.contains(&name) && rest.iter().any(|tok| tok.globs) {
        return false;
    }
    if changes_folder {
        return rest.iter().all(|tok| !tok.expands) && only_reads("cd", &args);
    }
    if POSIX_READ_ONLY.contains(&name) {
        return only_reads(name, &args);
    }
    POWERSHELL_READ_ONLY.contains(&name) || (windows && POWERSHELL_ALIASES.contains(&name))
}

fn words_only_read(words: &Words, piped: bool, platform: &str, runs_on: bool) -> bool {
    if !call_only_reads(words, piped, platform, runs_on) {
        return false;
    }
    if let Some(note) = words.tokens.iter().position(|tok| tok.notes)
        && note >= 1
    {
        let trimmed = Words {
            tokens: words.tokens[..note].to_vec(),
            odd: words.odd,
        };
        return call_only_reads(&trimmed, piped, platform, runs_on);
    }
    true
}

pub fn part_only_reads(part: &CommandPart, platform: &str) -> bool {
    if part.text == "#" || part.text.strip_prefix('#').is_some_and(|rest| rest.starts_with(is_js_space)) {
        return true;
    }
    readings(&part.text, platform)
        .iter()
        .all(|words| words_only_read(words, part.piped, platform, false))
}

pub fn joined_only_reads(part: &CommandPart, platform: &str) -> bool {
    words_only_read(&read_words(&part.text, CMD), part.piped, platform, true)
}

fn has_hidden_glob(text: &str) -> bool {
    for (idx, ch) in text.char_indices() {
        if ch != '.' {
            continue;
        }
        let prev = text[..idx].chars().next_back();
        if prev.is_none_or(|p| matches!(p, '\\' | '/' | ':' | '=')) {
            let seg = text[idx..]
                .split(['\\', '/'])
                .next()
                .unwrap_or("");
            if seg.contains(['*', '?', '[']) {
                return true;
            }
        }
    }
    false
}

fn has_secret_variable(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    for (idx, _) in lower.match_indices('$') {
        let rest = lower[idx + 1..].strip_prefix('{').unwrap_or(&lower[idx + 1..]);
        let rest = rest.strip_prefix("env:").unwrap_or(rest);
        let end = rest.find(|c: char| !is_word_char(c)).unwrap_or(rest.len());
        let var = &rest[..end];
        if ["token", "secret", "passw", "apikey", "api_key", "credential"]
            .iter()
            .any(|needle| var.contains(needle))
        {
            return true;
        }
    }
    false
}

pub fn part_is_sensitive(part: &CommandPart, platform: &str) -> bool {
    if is_high_risk(&part.text) {
        return true;
    }
    readings(&part.text, platform).iter().any(|words| {
        let joined = words
            .tokens
            .iter()
            .map(|t| t.text.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        is_high_risk(&joined)
            || words.tokens.iter().any(|tok| {
                (tok.globs && has_hidden_glob(&tok.text))
                    || (tok.expands && has_secret_variable(&tok.text))
                    || tok.text.to_ascii_lowercase().starts_with("env:")
            })
    })
}

pub fn is_read_only(command: &str, platform: &str) -> bool {
    if command.len() > MAX_READ_CHARS * 4 || command.chars().count() > MAX_READ_CHARS {
        return false;
    }
    let scan = scan_command(command, platform);
    !scan.unsafe_syntax
        && !scan.parts.is_empty()
        && scan.parts.iter().all(|part| part_only_reads(part, platform))
        && scan.joined.iter().all(|part| joined_only_reads(part, platform))
}

pub fn passes_quietly(command: &str, skip_read_only: bool, allow_prefixes: &[String], platform: &str) -> bool {
    if command.len() > MAX_READ_CHARS * 4 || command.chars().count() > MAX_READ_CHARS {
        return false;
    }
    let scan = scan_command(command, platform);
    if scan.unsafe_syntax || scan.parts.is_empty() {
        return false;
    }
    let part_ok = |part: &CommandPart| {
        (skip_read_only && part_only_reads(part, platform) && !part_is_sensitive(part, platform))
            || allow_prefixes
                .iter()
                .any(|prefix| starts_with_rule(&part.text, prefix))
    };
    let joined_ok = |part: &CommandPart| {
        (skip_read_only && joined_only_reads(part, platform) && !part_is_sensitive(part, platform))
            || allow_prefixes
                .iter()
                .any(|prefix| starts_with_rule(&part.text, prefix))
    };
    scan.parts.iter().all(part_ok) && scan.joined.iter().all(joined_ok)
}
