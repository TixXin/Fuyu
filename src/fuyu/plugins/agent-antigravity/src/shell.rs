#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandPart {
    pub text: String,
    pub piped: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CommandScan {
    pub parts: Vec<CommandPart>,
    pub joined: Vec<CommandPart>,
    pub unsafe_syntax: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Token {
    pub text: String,
    pub open: bool,
    pub expands: bool,
    pub splits: bool,
    pub globs: bool,
    pub notes: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Words {
    pub tokens: Vec<Token>,
    pub odd: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShellRules {
    pub backslash_escapes: bool,
    pub single_quotes: bool,
    pub comma_splits: bool,
    pub expands: bool,
    pub caret_escapes: bool,
}

pub const POSIX: ShellRules = ShellRules {
    backslash_escapes: true,
    single_quotes: true,
    comma_splits: false,
    expands: true,
    caret_escapes: false,
};

pub const POWERSHELL: ShellRules = ShellRules {
    backslash_escapes: false,
    comma_splits: true,
    ..POSIX
};

pub const CMD: ShellRules = ShellRules {
    backslash_escapes: false,
    single_quotes: false,
    comma_splits: false,
    expands: false,
    caret_escapes: true,
};

pub const PLAIN_BACKSLASH: ShellRules = ShellRules {
    backslash_escapes: false,
    ..POSIX
};

pub fn is_windows(platform: &str) -> bool {
    matches!(platform, "windows" | "win32")
}

pub fn is_js_space(ch: char) -> bool {
    ch.is_whitespace() || ch == '\u{feff}'
}

pub fn is_word_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '_'
}

pub fn starts_with_rule(segment: &str, prefix: &str) -> bool {
    segment == prefix
        || (segment.len() > prefix.len()
            && segment.starts_with(prefix)
            && segment.as_bytes().get(prefix.len()) == Some(&b' '))
}

fn has_control_char(chars: &[char]) -> bool {
    chars.iter().any(|&ch| {
        let code = u32::from(ch);
        (code < 32 && ch != '\t' && ch != '\n' && ch != '\r') || code == 127
    })
}

fn has_lookalike_quotes(chars: &[char]) -> bool {
    chars.iter().any(|&ch| matches!(ch, '\u{2018}'..='\u{201f}'))
}

fn has_long_dash(chars: &[char]) -> bool {
    chars.iter().enumerate().any(|(at, &ch)| {
        matches!(ch, '\u{2010}'..='\u{2015}' | '\u{2212}') && (at == 0 || is_js_space(chars[at - 1]))
    })
}

fn cmd_var_at(chars: &[char], start: usize) -> bool {
    if chars.get(start) != Some(&'%') {
        return false;
    }
    let rest = &chars[start + 1..];
    let Some(&first) = rest.first() else { return false };
    if first == '=' {
        let mut idx = 1;
        while let Some(&ch) = rest.get(idx) {
            if ch == '%' {
                return true;
            }
            if is_js_space(ch) {
                return false;
            }
            idx += 1;
        }
        return false;
    }
    if !(first.is_ascii_alphabetic() || first == '_') {
        return false;
    }
    let mut idx = 1;
    while let Some(&ch) = rest.get(idx) {
        if is_word_char(ch) || matches!(ch, '(' | ')' | ' ') {
            idx += 1;
        } else {
            break;
        }
    }
    if rest.get(idx) == Some(&':') {
        return rest[idx + 1..].contains(&'%');
    }
    let mut idx2 = 1;
    while let Some(&ch) = rest.get(idx2) {
        if ch == '%' {
            return idx2 >= 2;
        }
        if is_js_space(ch) || matches!(ch, ':' | '"' | '\'' | '&' | '|' | '<' | '>') {
            return false;
        }
        idx2 += 1;
    }
    false
}

fn has_cmd_variable(chars: &[char]) -> bool {
    (0..chars.len()).any(|at| cmd_var_at(chars, at))
}

fn opens_find_group(chars: &[char], at: usize) -> bool {
    if at == 0 || chars[at - 1] != '\\' || (at >= 2 && chars[at - 2] == '\\') {
        return false;
    }
    let mut idx = at + 1;
    while chars.get(idx).is_some_and(|&ch| is_js_space(ch)) {
        idx += 1;
    }
    idx > at + 1 && chars.get(idx) == Some(&'-')
}

fn starts_word(chars: &[char], at: usize) -> bool {
    at == 0 || is_js_space(chars[at - 1]) || matches!(chars[at - 1], ';' | '&' | '|')
}

fn matches_slice(chars: &[char], at: usize, needle: &str) -> bool {
    needle.chars().enumerate().all(|(step, expected)| chars.get(at + step) == Some(&expected))
}

fn redirect_boundary(ch: Option<&char>) -> bool {
    match ch {
        None => true,
        Some(&c) => is_js_space(c) || matches!(c, ';' | '|' | '&'),
    }
}

fn harmless_redirect(chars: &[char], at: usize, windows: bool) -> Option<usize> {
    if at == 0 || !matches!(chars[at - 1], ' ' | '\t') {
        return None;
    }
    if at >= 2 && (chars[at - 2] == '\\' || (windows && chars[at - 2] == '^')) {
        return None;
    }
    if matches_slice(chars, at, "2>&1") && redirect_boundary(chars.get(at + 4)) {
        return Some(4);
    }
    if !windows && matches_slice(chars, at, "2>/dev/null") && redirect_boundary(chars.get(at + 11)) {
        return Some(11);
    }
    None
}

fn is_cmd_caret(chars: &[char], at: usize) -> bool {
    chars.get(at) == Some(&'^')
        && chars
            .get(at + 1)
            .is_some_and(|&ch| matches!(ch, '&' | '|' | '<' | '>' | '"' | '\r' | '\n'))
}

fn ends_with_escaped_spaces(text: &str) -> bool {
    let trimmed = text.trim_end_matches(is_js_space);
    trimmed.len() < text.len() && trimmed.ends_with('\\')
}

fn trim_part(current: &str) -> String {
    if ends_with_escaped_spaces(current) {
        current.trim_start_matches(is_js_space).to_owned()
    } else {
        current.trim_matches(is_js_space).to_owned()
    }
}

pub fn scan_command(command: &str, platform: &str) -> CommandScan {
    let windows = is_windows(platform);
    let chars: Vec<char> = command.chars().collect();
    let mut parts: Vec<CommandPart> = Vec::new();
    let mut joined: Vec<CommandPart> = Vec::new();
    let mut run: Option<(String, bool, bool)> = None;
    let mut current = String::new();
    let mut quote: Option<char> = None;
    let mut piped = false;
    let mut unsafe_syntax = has_control_char(&chars)
        || (windows && (has_lookalike_quotes(&chars) || has_long_dash(&chars) || has_cmd_variable(&chars)))
        || (!windows && chars.contains(&'\r'));

    let mut flush = |separator: char, current: &mut String, piped: &mut bool| {
        let text = trim_part(current);
        current.clear();
        if !text.is_empty() {
            parts.push(CommandPart { text: text.clone(), piped: *piped });
        }
        if windows && (!text.is_empty() || run.is_some()) {
            let entry = run.get_or_insert_with(|| (String::new(), *piped, false));
            if separator == ';' {
                entry.0.push_str(&text);
                entry.0.push_str(" ; ");
                entry.2 = true;
            } else {
                entry.0.push_str(&text);
                if entry.2 {
                    joined.push(CommandPart { text: entry.0.clone(), piped: entry.1 });
                }
                run = None;
            }
        }
        if separator == '|' {
            *piped = true;
        } else if !text.is_empty() && !text.starts_with('#') {
            *piped = false;
        }
    };

    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        let next = chars.get(i + 1).copied();
        if quote.is_some() && windows && matches!(ch, '\r' | '\n') {
            unsafe_syntax = true;
        }
        if quote == Some('\'') {
            if ch == '\\' && next == Some('\'') {
                unsafe_syntax = true;
            }
            if windows && (matches!(ch, '&' | '|' | '<' | '>' | '"') || is_cmd_caret(&chars, i)) {
                unsafe_syntax = true;
            }
            if ch == '\'' {
                quote = None;
                if windows && next.is_some_and(|c| !is_js_space(c) && !matches!(c, ';' | '|' | '&')) {
                    unsafe_syntax = true;
                }
            }
            current.push(ch);
            i += 1;
            continue;
        }
        if ch == '!'
            && !windows
            && (i == 0 || chars[i - 1] != '\\' || (i >= 2 && chars[i - 2] == '\\'))
            && next.is_some_and(|c| !is_js_space(c) && !matches!(c, '=' | '(' | '"'))
        {
            unsafe_syntax = true;
        }
        if quote == Some('"') {
            if ch == '`' || (ch == '$' && next == Some('(')) {
                unsafe_syntax = true;
            }
            if ch == '\\'
                && let Some(nx) = next
                && matches!(nx, '"' | '\\' | '$' | '`' | '\r' | '\n')
            {
                if matches!(nx, '"' | '`' | '\r' | '\n') || (nx == '$' && chars.get(i + 2) == Some(&'(')) {
                    unsafe_syntax = true;
                }
                current.push(ch);
                current.push(nx);
                i += 2;
                continue;
            }
            if ch == '"' {
                quote = None;
                if windows && next.is_some_and(|c| !is_js_space(c) && !matches!(c, ';' | '|' | '&')) {
                    unsafe_syntax = true;
                }
            }
            current.push(ch);
            i += 1;
            continue;
        }
        if matches!(ch, '\'' | '"') {
            if i > 0 && matches!(chars[i - 1], '\\' | '$' | '@') {
                unsafe_syntax = true;
            }
            quote = Some(ch);
            current.push(ch);
            i += 1;
            continue;
        }
        if ch == '2'
            && let Some(len) = harmless_redirect(&chars, i, windows)
        {
            i += len;
            continue;
        }
        if (is_js_space(ch) && !matches!(ch, ' ' | '\t' | '\r' | '\n'))
            || (ch == '\r'
                && (next != Some('\n') || (i > 0 && matches!(chars[i - 1], ' ' | '\t'))))
        {
            unsafe_syntax = true;
        }
        if ch == '#' && starts_word(&chars, i) {
            let line_end = chars[i..].iter().position(|&c| matches!(c, '\r' | '\n')).map_or(chars.len(), |off| i + off);
            if chars[i..line_end]
                .iter()
                .any(|&c| matches!(c, '\'' | '"' | '`' | '$' | ';' | '&' | '|' | '<' | '>' | '(' | ')' | '\\' | '{' | '}'))
            {
                unsafe_syntax = true;
            }
        }
        if ch == '\\'
            && next.is_none_or(|nx| matches!(nx, '\r' | '\n' | ';' | '|' | '&' | '<' | '>'))
        {
            unsafe_syntax = true;
        }
        if windows && is_cmd_caret(&chars, i) {
            unsafe_syntax = true;
        }
        if ch == '-' && starts_word(&chars, i) && matches_slice(&chars, i, "--%") {
            unsafe_syntax = true;
        }
        if ch == '(' && !opens_find_group(&chars, i) {
            unsafe_syntax = true;
        }
        if matches!(ch, '<' | '>' | '`') || (ch == '$' && next == Some('(')) {
            unsafe_syntax = true;
        }
        if matches!(ch, '\r' | '\n' | ';') {
            flush(if ch == ';' { ';' } else { '\0' }, &mut current, &mut piped);
            i += 1;
            continue;
        }
        if (ch == '&' && next == Some('&')) || (ch == '|' && next == Some('|')) {
            flush('\0', &mut current, &mut piped);
            i += 2;
            continue;
        }
        if ch == '|' {
            flush('|', &mut current, &mut piped);
            i += 1;
            continue;
        }
        if ch == '&' {
            unsafe_syntax = true;
        }
        current.push(ch);
        i += 1;
    }
    flush('\0', &mut current, &mut piped);
    if quote.is_some() {
        unsafe_syntax = true;
    }
    CommandScan { parts, joined, unsafe_syntax }
}

fn reflog_braces(chars: &[char], at: usize) -> Option<usize> {
    if chars.get(at) != Some(&'@') || chars.get(at + 1) != Some(&'{') {
        return None;
    }
    let mut idx = at + 2;
    while let Some(&ch) = chars.get(idx) {
        if ch == '}' {
            return (idx > at + 2).then_some(idx + 1 - at);
        }
        if !(is_word_char(ch) || matches!(ch, '.' | '-')) {
            return None;
        }
        idx += 1;
    }
    None
}

fn plain_variable(chars: &[char], at: usize) -> Option<usize> {
    if chars.get(at) != Some(&'$') || chars.get(at + 1) != Some(&'{') {
        return None;
    }
    let first = *chars.get(at + 2)?;
    if !(first.is_ascii_alphabetic() || first == '_') {
        return None;
    }
    let mut idx = at + 3;
    while let Some(&ch) = chars.get(idx) {
        if ch == '}' {
            return Some(idx + 1 - at);
        }
        if !is_word_char(ch) {
            return None;
        }
        idx += 1;
    }
    None
}

fn is_odd_variable(chars: &[char], at: usize) -> bool {
    if chars.get(at) != Some(&'$') {
        return false;
    }
    match chars.get(at + 1) {
        Some('{') | Some('[') => true,
        Some(&first) if first.is_ascii_alphabetic() || first == '_' => {
            let mut idx = at + 2;
            while chars.get(idx).is_some_and(|&ch| is_word_char(ch)) {
                idx += 1;
            }
            chars.get(idx) == Some(&'[')
        }
        _ => false,
    }
}

fn is_variable(chars: &[char], at: usize) -> bool {
    chars.get(at) == Some(&'$')
        && chars.get(at + 1).is_some_and(|&ch| {
            is_word_char(ch) || matches!(ch, '@' | '*' | '#' | '?' | '!' | '$' | '=' | '~' | '^' | '+' | '-')
        })
}

fn is_folder_variable(chars: &[char], at: usize) -> bool {
    for prefix in ["$HOME", "$PWD", "${HOME}", "${PWD}"] {
        let len = prefix.chars().count();
        if matches_slice(chars, at, prefix) && chars.get(at + len).is_some_and(|&c| matches!(c, '/' | '"')) {
            return true;
        }
    }
    false
}

pub fn read_words(part: &str, rules: ShellRules) -> Words {
    let chars: Vec<char> = part.chars().collect();
    let mut tokens: Vec<Token> = Vec::new();
    let mut quote: Option<char> = None;
    let mut token: Option<Token> = None;
    let mut odd = false;

    let apply_expansion = |at: usize, current: &mut Token, quote: Option<char>, odd: &mut bool| {
        if !rules.expands {
            return;
        }
        let odd_var = is_odd_variable(&chars, at);
        if odd_var && plain_variable(&chars, at).is_none() {
            *odd = true;
        }
        if !is_variable(&chars, at) && !odd_var {
            return;
        }
        current.expands = true;
        if quote.is_none() {
            current.splits = true;
        } else if is_folder_variable(&chars, at) {
            return;
        }
        if current.text.is_empty() || current.text.starts_with('-') {
            current.open = true;
        }
    };

    let mut i = 0;
    while i < chars.len() {
        let ch = chars[i];
        let next = chars.get(i + 1).copied();
        if quote == Some('\'') {
            if ch == '\'' {
                quote = None;
            } else {
                token.get_or_insert_with(Token::default).text.push(ch);
            }
            i += 1;
            continue;
        }
        if quote == Some('"') {
            if rules.backslash_escapes
                && ch == '\\'
                && let Some(nx) = next
                && matches!(nx, '"' | '\\' | '$' | '`')
            {
                token.get_or_insert_with(Token::default).text.push(nx);
                i += 2;
            } else if ch == '"' {
                quote = None;
                i += 1;
            } else {
                let cur = token.get_or_insert_with(Token::default);
                if ch == '$' {
                    apply_expansion(i, cur, quote, &mut odd);
                }
                cur.text.push(ch);
                i += 1;
            }
            continue;
        }
        if is_js_space(ch) || (ch == ',' && rules.comma_splits) {
            if let Some(done) = token.take() {
                tokens.push(done);
            }
            i += 1;
            continue;
        }
        if ch == '^' && rules.caret_escapes {
            if next != Some('^') {
                i += 1;
                continue;
            }
            i += 1;
        }
        let starts = token.is_none();
        let current = token.get_or_insert_with(Token::default);
        if ch == '#' && starts {
            current.notes = true;
        }
        if (ch == '\'' && rules.single_quotes) || ch == '"' {
            quote = Some(ch);
            i += 1;
        } else if ch == '\\' && rules.backslash_escapes {
            if let Some(nx) = next {
                current.text.push(nx);
                i += 2;
            } else {
                i += 1;
            }
        } else {
            let allowed_len = reflog_braces(&chars, i).or_else(|| plain_variable(&chars, i));
            if ch == '$' {
                apply_expansion(i, current, quote, &mut odd);
            } else if matches!(ch, '{' | '}') && rules.expands {
                odd = true;
            } else if matches!(ch, '*' | '?') || (ch == '[' && next.is_some_and(|nx| !is_js_space(nx))) {
                current.globs = rules.expands;
                if rules.expands && (current.text.is_empty() || current.text.starts_with('-')) {
                    current.open = true;
                }
            }
            if let Some(len) = allowed_len {
                for &c in &chars[i..i + len] {
                    current.text.push(c);
                }
                i += len;
            } else {
                current.text.push(ch);
                i += 1;
            }
        }
    }
    if let Some(done) = token {
        tokens.push(done);
    }
    Words { tokens, odd }
}

pub fn readings(part: &str, platform: &str) -> Vec<Words> {
    if is_windows(platform) {
        vec![read_words(part, POSIX), read_words(part, POWERSHELL), read_words(part, CMD)]
    } else if part.contains('\\') {
        vec![read_words(part, POSIX), read_words(part, PLAIN_BACKSLASH)]
    } else {
        vec![read_words(part, POSIX)]
    }
}

pub fn segments(command: &str, platform: &str) -> Vec<String> {
    scan_command(command, platform).parts.into_iter().map(|part| part.text).collect()
}
