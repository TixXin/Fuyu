use agent_antigravity::{
    readonly::passes_quietly,
    shell::{POSIX, POWERSHELL, read_words, scan_command},
};

const ROUNDS: usize = 60_000;
const FOLDER: &[&str] = &["a.json", "ab.json", "-delete", "-ox", "--output=x"];
const SELF_FILLING: &[&str] = &["find", "sort", "uniq", "sed", "tree"];

const PROGRAMS: &[&str] = &[
    "ls",
    "cat",
    "echo",
    "find",
    "sort",
    "uniq",
    "git diff",
    "git log",
    "rg",
    "cd",
    "sed",
    "sed -n 1p",
    "jq",
    "jq .",
    "test",
    "command -v",
    "gh pr view",
    "gh pr list",
    "tree",
    "git branch",
    "git branch --list",
    "git tag -l",
    "git tag",
    "git stash",
    "git stash list",
    "git config --get",
    "git reflog",
    "git worktree list",
    "git grep",
];

const WORDS: &[&str] = &[
    "ls",
    "cat",
    "echo",
    "find",
    "sort",
    "uniq",
    "git diff",
    "git log",
    "rg",
    "cd",
    "sed",
    "sed -n 1p",
    "jq",
    "jq .",
    "test",
    "command -v",
    "gh pr view",
    "gh pr list",
    "tree",
    "git branch",
    "git branch --list",
    "git tag -l",
    "git tag",
    "git stash",
    "git stash list",
    "git config --get",
    "git reflog",
    "git worktree list",
    "git grep",
    "make",
    "rm",
    "-D",
    "-d",
    "-i",
    "-e",
    "-f",
    "-w",
    "-l",
    "-v",
    "-O",
    "/o",
    "--list",
    "--web",
    "--ext-diff",
    "--pre=x",
    "-exec",
    "list",
    "drop",
    "expire",
    "env",
    "1p",
    "1wx",
    "%cd%",
    "%CmdCmdLine%",
    "%=C:%",
    "%h",
    "-[o]*",
    ".",
    "a",
    "b",
    "x y",
    "-delete",
    "-o",
    "-ox",
    "-n",
    "-la",
    "--output=x",
    "-del",
    "ete",
    "--out",
    "put=x",
    "a*",
    "-*",
    "*.json",
    "$IFS",
    "${IFS}",
    "$X",
    "2>&1",
    "2>/dev/null",
];

const GLUE: &[&str] = &[
    "'",
    "\"",
    "\\",
    ";",
    "|",
    "||",
    "&&",
    "&",
    "\n",
    "\r",
    "\r\n",
    "\t",
    "#",
    ",",
    "^",
    "`",
    "\\;",
    "\\ ",
    "'a'",
    "\"b\"",
    "'a'-delete",
    "\"b\"--output=x",
    "\"b\"/o",
    "a\"b\"",
    "\"\"",
    ">",
    "<",
];

struct Lcg(u32);

impl Lcg {
    fn next_u32(&mut self) -> u32 {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        self.0
    }

    fn pick<'a>(&mut self, list: &'a [&'a str]) -> &'a str {
        let idx = ((u64::from(self.next_u32()) * (list.len() as u64)) >> 32) as usize;
        list[idx]
    }

    fn under(&mut self, num: u64, den: u64) -> bool {
        u64::from(self.next_u32()) * den < (1u64 << 32) * num
    }

    fn span(&mut self, extra: u64) -> usize {
        ((u64::from(self.next_u32()) * extra) >> 32) as usize
    }
}

fn random_command(rng: &mut Lcg) -> String {
    let mut cmd = rng.pick(PROGRAMS).to_owned();
    let pieces = 2 + rng.span(7);
    for _ in 0..pieces {
        if rng.under(7, 10) {
            cmd.push(' ');
        }
        cmd.push_str(if rng.under(6, 10) { rng.pick(WORDS) } else { rng.pick(GLUE) });
    }
    if rng.under(3, 10) {
        cmd.push_str(" ; cat -delete");
    }
    cmd
}

#[derive(Clone, Default)]
struct BuiltWord {
    text: String,
    globs: bool,
}

fn pattern_matches(pat: &[char], text: &[char]) -> bool {
    if pat.is_empty() {
        return text.is_empty();
    }
    match pat[0] {
        '*' => pattern_matches(&pat[1..], text) || (!text.is_empty() && pattern_matches(pat, &text[1..])),
        '?' => !text.is_empty() && pattern_matches(&pat[1..], &text[1..]),
        '[' if pat.len() >= 3 && pat[2] == ']' && (pat[1].is_ascii_alphanumeric() || pat[1] == '_') => {
            !text.is_empty() && text[0] == pat[1] && pattern_matches(&pat[3..], &text[1..])
        }
        ch => !text.is_empty() && text[0] == ch && pattern_matches(&pat[1..], &text[1..]),
    }
}

fn filled(word: &BuiltWord) -> Vec<String> {
    if !word.globs || !word.text.contains(['*', '?', '[']) {
        return vec![word.text.clone()];
    }
    let pat: Vec<char> = word.text.chars().collect();
    let hits: Vec<String> = FOLDER
        .iter()
        .filter(|name| {
            let chars: Vec<char> = name.chars().collect();
            pattern_matches(&pat, &chars)
        })
        .map(|s| (*s).to_owned())
        .collect();
    if hits.is_empty() {
        vec![word.text.clone()]
    } else {
        hits
    }
}

struct Collector {
    commands: Vec<Vec<String>>,
    word: Option<BuiltWord>,
}

impl Collector {
    fn new() -> Self {
        Self {
            commands: vec![Vec::new()],
            word: None,
        }
    }

    fn current(&mut self) -> &mut BuiltWord {
        self.word.get_or_insert_with(BuiltWord::default)
    }

    fn started(&self) -> bool {
        self.word.is_some()
    }

    fn end_word(&mut self) {
        if let Some(w) = self.word.take() {
            let expanded = filled(&w);
            self.commands.last_mut().expect("cmd").extend(expanded);
        }
    }

    fn end_command(&mut self) {
        self.end_word();
        self.commands.push(Vec::new());
    }

    fn finish(mut self) -> Vec<Vec<String>> {
        self.end_word();
        self.commands
    }
}

fn fixed_redirect(chars: &[char], at: usize) -> Option<usize> {
    let rest = &chars[at..];
    let len = if rest.starts_with(&['2', '>', '&', '1']) {
        4
    } else if rest.starts_with(&['2', '>', '/', 'd', 'e', 'v', '/', 'n', 'u', 'l', 'l']) {
        11
    } else {
        return None;
    };
    match rest.get(len) {
        None => Some(len),
        Some(&'\r') if rest.get(len + 1) == Some(&'\n') => Some(len + 1),
        Some(&c) if c.is_whitespace() || matches!(c, ';' | '|' | '&') => Some(len),
        _ => None,
    }
}

fn var_value(name: &str) -> &'static str {
    match name {
        "IFS" => " ",
        "X" => "q -delete -ox --output=x",
        _ => "",
    }
}

fn parse_posix_var(chars: &[char], at: usize) -> Option<(usize, String)> {
    if chars.get(at) != Some(&'$') {
        return None;
    }
    if chars.get(at + 1) == Some(&'{') {
        let mut idx = at + 2;
        while chars.get(idx).is_some_and(|c| c.is_ascii_alphanumeric() || *c == '_') {
            idx += 1;
        }
        if idx > at + 2 && chars.get(idx) == Some(&'}') {
            let name: String = chars[at + 2..idx].iter().collect();
            return Some((idx + 1 - at, name));
        }
        return None;
    }
    let mut idx = at + 1;
    while chars.get(idx).is_some_and(|c| c.is_ascii_alphanumeric() || *c == '_') {
        idx += 1;
    }
    if idx > at + 1 {
        let name: String = chars[at + 1..idx].iter().collect();
        return Some((idx - at, name));
    }
    None
}

fn read_as_posix(command: &str) -> Option<Vec<Vec<String>>> {
    let chars: Vec<char> = command.chars().collect();
    let mut out = Collector::new();
    let mut quote: Option<char> = None;
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        if quote == Some('\'') {
            if ch == '\'' {
                quote = None;
            } else {
                out.current().text.push(ch);
            }
            i += 1;
            continue;
        }
        if ch == '`' {
            return None;
        }
        if ch == '\\' && (quote.is_none() || chars.get(i + 1).is_some_and(|c| matches!(c, '"' | '\\' | '$' | '`' | '\n'))) {
            i += 1;
            if let Some(&nx) = chars.get(i) {
                if nx != '\n' {
                    out.current().text.push(nx);
                }
            } else {
                let _ = out.current();
            }
            i += 1;
            continue;
        }
        if let Some((vlen, name)) = parse_posix_var(&chars, i) {
            let val = var_value(&name);
            if quote.is_some() {
                out.current().text.push_str(val);
            } else {
                for piece in val.split(' ') {
                    if piece.is_empty() {
                        out.end_word();
                    } else {
                        out.current().text.push_str(piece);
                        out.end_word();
                    }
                }
            }
            i += vlen;
            continue;
        }
        if ch == '"' || (ch == '\'' && quote.is_none()) {
            let _ = out.current();
            quote = if quote == Some(ch) { None } else { Some(ch) };
            i += 1;
            continue;
        }
        if quote.is_some() {
            out.current().text.push(ch);
            i += 1;
            continue;
        }
        if !out.started()
            && let Some(rlen) = fixed_redirect(&chars, i)
        {
            i += rlen;
            continue;
        }
        if matches!(ch, '<' | '>') {
            return None;
        }
        if ch == '#' && !out.started() {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            continue;
        }
        if matches!(ch, ' ' | '\t') {
            out.end_word();
        } else if matches!(ch, ';' | '|' | '&' | '\n') {
            out.end_command();
        } else {
            out.current().text.push(ch);
            if matches!(ch, '*' | '?' | '[') {
                out.current().globs = true;
            }
        }
        i += 1;
    }
    quote.is_none().then(|| out.finish())
}

fn self_filled(commands: Vec<Vec<String>>) -> Vec<Vec<String>> {
    commands
        .into_iter()
        .map(|words| {
            let Some((prog, rest)) = words.split_first() else {
                return Vec::new();
            };
            if SELF_FILLING.contains(&prog.as_str()) {
                let mut row = vec![prog.clone()];
                for arg in rest {
                    row.extend(filled(&BuiltWord {
                        text: arg.clone(),
                        globs: true,
                    }));
                }
                row
            } else {
                words
            }
        })
        .collect()
}

fn read_as_powershell(command: &str) -> Option<Vec<Vec<String>>> {
    let chars: Vec<char> = command.chars().collect();
    let mut out = Collector::new();
    let mut quote: Option<char> = None;
    let mut leads = false;
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        if let Some(q) = quote {
            if ch == q && chars.get(i + 1) == Some(&q) {
                return None;
            }
            if ch == q {
                quote = None;
                if leads {
                    out.end_word();
                }
            } else if ch == '`' && q == '"' {
                return None;
            } else {
                out.current().text.push(ch);
            }
            i += 1;
            continue;
        }
        if !out.started()
            && let Some(rlen) = fixed_redirect(&chars, i)
        {
            i += rlen;
            continue;
        }
        if matches!(ch, '<' | '>' | '`') {
            return None;
        }
        if matches!(ch, '\'' | '"') {
            leads = !out.started();
            let _ = out.current();
            quote = Some(ch);
        } else if ch == '#' && !out.started() {
            while i < chars.len() && !matches!(chars[i], '\r' | '\n') {
                i += 1;
            }
            continue;
        } else if matches!(ch, ' ' | '\t' | ',') {
            out.end_word();
        } else if matches!(ch, ';' | '|' | '&' | '\r' | '\n') {
            out.end_command();
        } else {
            out.current().text.push(ch);
        }
        i += 1;
    }
    quote.is_none().then(|| self_filled(out.finish()))
}

fn expand_cmd_vars(given: &str) -> String {
    let chars: Vec<char> = given.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '%' {
            let mut j = i + 1;
            if j + 2 < chars.len() && chars[j] == '=' && chars[j + 1].is_ascii_alphabetic() && chars[j + 2] == ':' && chars.get(j + 3) == Some(&'%') {
                let name: String = chars[j..j + 3].iter().collect();
                if name.eq_ignore_ascii_case("=c:") {
                    out.push_str("a&rm b");
                    i = j + 4;
                    continue;
                }
            }
            while j < chars.len() && (chars[j].is_ascii_alphanumeric() || chars[j] == '_') {
                j += 1;
            }
            if j > i + 1 && chars.get(j) == Some(&'%') {
                let name: String = chars[i + 1..j].iter().collect();
                match name.to_ascii_lowercase().as_str() {
                    "cd" => {
                        out.push_str("a&rm b");
                        i = j + 1;
                        continue;
                    }
                    "cmdcmdline" => {
                        out.push_str("\"&rm\" b");
                        i = j + 1;
                        continue;
                    }
                    _ => {}
                }
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

fn read_as_cmd(given: &str) -> Option<Vec<Vec<String>>> {
    let expanded = expand_cmd_vars(given);
    let chars: Vec<char> = expanded.chars().collect();
    let mut out = Collector::new();
    let mut quoted = false;
    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        let redir = (!quoted && !out.started()).then(|| fixed_redirect(&chars, i)).flatten();
        if ch == '\n' {
            quoted = false;
            out.end_command();
        } else if ch == '"' {
            let _ = out.current();
            quoted = !quoted;
        } else if quoted {
            out.current().text.push(ch);
        } else if let Some(rlen) = redir {
            i += rlen;
            continue;
        } else if ch == '^' {
            i += 1;
            match chars.get(i) {
                Some(' ' | '\t') => out.end_word(),
                Some(&nx) => out.current().text.push(nx),
                None => {
                    let _ = out.current();
                }
            }
        } else if matches!(ch, '<' | '>') {
            return None;
        } else if matches!(ch, ' ' | '\t') {
            out.end_word();
        } else if matches!(ch, '|' | '&') {
            out.end_command();
        } else if ch != '\r' {
            out.current().text.push(ch);
        }
        i += 1;
    }
    Some(self_filled(out.finish()))
}

fn is_short_word_flag_with(arg: &str, needle: &[char]) -> bool {
    let Some(rest) = arg.strip_prefix('-') else { return false };
    if rest.starts_with('-') || rest.is_empty() {
        return false;
    }
    rest.chars().any(|c| needle.contains(&c))
}

fn sed_changes(args: &[String]) -> bool {
    let mut scripts = Vec::new();
    scripts.push(args.iter().find(|a| !a.starts_with('-')).cloned().unwrap_or_default());
    for (at, arg) in args.iter().enumerate() {
        if at > 0
            && let Some(prev) = args[at - 1].strip_prefix('-')
            && !prev.starts_with('-')
            && prev.ends_with('e')
            && prev.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        {
            scripts.push(arg.clone());
        }
    }
    let bad_flag = args.iter().any(|a| is_short_word_flag_with(a, &['i', 'f']));
    let bad_script = scripts.iter().any(|s| {
        let rest = s.trim_start_matches(|c: char| c.is_ascii_digit());
        rest.starts_with(['w', 'e'])
    });
    bad_flag || bad_script
}

fn git_changes(sub: &str, args: &[String]) -> bool {
    match sub {
        "branch" => {
            args.iter().any(|a| is_short_word_flag_with(a, &['d', 'D', 'm', 'M']))
                || (!args.iter().any(|a| a == "--list") && args.iter().any(|a| !a.starts_with('-')))
        }
        "tag" => {
            args.iter().any(|a| a == "-d")
                || (!args.iter().any(|a| a == "-l" || a == "--list") && args.iter().any(|a| !a.starts_with('-')))
        }
        "stash" => !matches!(args.first().map(String::as_str), Some("list" | "show")),
        "reflog" => args.iter().any(|a| matches!(a.as_str(), "expire" | "delete" | "drop")),
        "worktree" => args.first().map(String::as_str) != Some("list"),
        "config" => !args.iter().any(|a| a == "--get"),
        "grep" => args.iter().any(|a| {
            a.strip_prefix('-')
                .is_some_and(|s| !s.starts_with('-') && s.chars().all(|c| c.is_ascii_alphanumeric()) && s.contains('O'))
        }),
        _ => false,
    }
}

fn changes_something(raw_words: &[String], platform: &str) -> bool {
    let words: Vec<String> = raw_words
        .iter()
        .map(|w| w.split([';', '\r']).next().unwrap_or("").to_owned())
        .collect();
    let Some((prog, args)) = words.split_first() else {
        return false;
    };
    match prog.as_str() {
        "make" | "rm" => true,
        "find" => args.iter().any(|a| a == "-delete" || a == "-exec"),
        "sort" => args.iter().any(|a| {
            let low = a.to_ascii_lowercase();
            low.starts_with("--output")
                || is_short_word_flag_with(&low, &['o'])
                || (platform == "win32" && low.starts_with("/o"))
        }),
        "tree" => args.iter().any(|a| is_short_word_flag_with(a, &['o'])),
        "rg" => args.iter().any(|a| a.starts_with("--pre")),
        "sed" => sed_changes(args),
        "jq" => args.iter().any(|a| a == "env" || is_short_word_flag_with(a, &['f', 'L'])),
        "gh" => {
            !matches!(args.get(1).map(String::as_str), Some("view" | "list"))
                || args.iter().any(|a| {
                    a == "--web"
                        || a.strip_prefix('-').is_some_and(|s| {
                            !s.starts_with('-') && s.chars().all(|c| c.is_ascii_alphanumeric()) && s.contains('w')
                        })
                })
        }
        "uniq" => {
            let count = args
                .iter()
                .enumerate()
                .filter(|(at, a)| {
                    !a.starts_with('-')
                        && !(*at > 0 && matches!(args[*at - 1].as_str(), "-f" | "-s" | "-w"))
                })
                .count();
            count > 1
        }
        "git" => {
            args.iter().any(|a| a.starts_with("--output") || a == "--ext-diff")
                || args
                    .first()
                    .is_some_and(|sub| git_changes(sub, &args[1..]))
        }
        _ => false,
    }
}

fn plain(commands: &[Vec<String>]) -> Vec<Vec<String>> {
    commands
        .iter()
        .filter(|words| !words.is_empty() && words.concat() != "\r")
        .map(|words| {
            words
                .iter()
                .map(|w| {
                    let stripped = w.strip_suffix('\r').unwrap_or(w);
                    stripped.replace(['\'', '"'], "")
                })
                .collect()
        })
        .collect()
}

fn splits_alike(command: &str, platform: &str, shell: &str, expected: &[Vec<String>]) -> bool {
    if command.contains(['$', '*', '?', '#', '[']) {
        return true;
    }
    let rules = match shell {
        "posix" => POSIX,
        "powershell" => POWERSHELL,
        _ => return true,
    };
    let ours: Vec<Vec<String>> = scan_command(command, platform)
        .parts
        .into_iter()
        .map(|part| {
            read_words(&part.text, rules)
                .tokens
                .into_iter()
                .map(|t| t.text)
                .collect()
        })
        .collect();
    plain(&ours) == plain(expected)
}

#[test]
fn sixty_thousand_random_commands_agree_across_every_shell() {
    let mut rng = Lcg(20261222);
    let mut darwin_quiet = 0usize;
    let mut win32_quiet = 0usize;
    let mut wrong: Vec<(String, String, String)> = Vec::new();

    for _ in 0..ROUNDS {
        let cmd = random_command(&mut rng);
        if passes_quietly(&cmd, true, &[], "darwin") {
            darwin_quiet += 1;
            let parsed = read_as_posix(&cmd);
            let bad = match &parsed {
                None => true,
                Some(list) => {
                    list.iter().any(|w| changes_something(w, "darwin"))
                        || !splits_alike(&cmd, "darwin", "posix", list)
                }
            };
            if bad {
                wrong.push(("darwin".to_owned(), "posix".to_owned(), cmd.clone()));
            }
        }
        if passes_quietly(&cmd, true, &[], "win32") {
            win32_quiet += 1;
            for (shell, parsed) in [
                ("posix", read_as_posix(&cmd)),
                ("powershell", read_as_powershell(&cmd)),
                ("cmd", read_as_cmd(&cmd)),
            ] {
                let bad = match &parsed {
                    None => true,
                    Some(list) => {
                        list.iter().any(|w| changes_something(w, "win32"))
                            || !splits_alike(&cmd, "win32", shell, list)
                    }
                };
                if bad {
                    wrong.push(("win32".to_owned(), shell.to_owned(), cmd.clone()));
                }
            }
        }
    }

    assert!(wrong.is_empty(), "disagreements: {:?}", &wrong[..wrong.len().min(12)]);
    assert!(
        darwin_quiet > 1000 && win32_quiet > 500,
        "darwin={darwin_quiet}, win32={win32_quiet}"
    );
}
