use crate::shell::is_js_space;

const DELIMITERS: &str = "/|#,:@!%+~_=";
const QUIET_FLAGS: [&str; 6] = [
    "--quiet",
    "--silent",
    "--regexp-extended",
    "--null-data",
    "--unbuffered",
    "--posix",
];

fn skip_spaces(chars: &[char], mut idx: usize) -> usize {
    while chars.get(idx).is_some_and(|&ch| is_js_space(ch)) {
        idx += 1;
    }
    idx
}

fn parse_digits(chars: &[char], mut idx: usize) -> Option<usize> {
    let start = idx;
    while chars.get(idx).is_some_and(char::is_ascii_digit) {
        idx += 1;
    }
    (idx > start).then_some(idx)
}

fn parse_number_or_last(chars: &[char], idx: usize) -> Option<usize> {
    if chars.get(idx) == Some(&'$') {
        return Some(idx + 1);
    }
    let mut next = parse_digits(chars, idx)?;
    if chars.get(next) == Some(&'~') {
        next = parse_digits(chars, next + 1)?;
    }
    Some(next)
}

fn parse_posix_class(chars: &[char], idx: usize) -> Option<usize> {
    if chars.get(idx) != Some(&'[') || chars.get(idx + 1) != Some(&':') {
        return None;
    }
    let mut cur = idx + 2;
    while chars.get(cur).is_some_and(char::is_ascii_lowercase) {
        cur += 1;
    }
    if cur > idx + 2 && chars.get(cur) == Some(&':') && chars.get(cur + 1) == Some(&']') {
        Some(cur + 2)
    } else {
        None
    }
}

fn parse_bracket(chars: &[char], idx: usize, end: char) -> Option<usize> {
    if chars.get(idx) != Some(&'[') {
        return None;
    }
    let mut cur = idx + 1;
    if chars.get(cur) == Some(&'^') {
        cur += 1;
    }
    if chars.get(cur) == Some(&']') {
        cur += 1;
    }
    while let Some(&ch) = chars.get(cur) {
        if ch == ']' {
            return Some(cur + 1);
        }
        if let Some(after_class) = parse_posix_class(chars, cur) {
            cur = after_class;
            continue;
        }
        if ch == '\n' || ch == '[' || ch == end {
            return None;
        }
        cur += 1;
    }
    None
}

fn parse_pattern(chars: &[char], mut idx: usize, end: char) -> Option<usize> {
    while let Some(&ch) = chars.get(idx) {
        if ch == end {
            return Some(idx);
        }
        if ch == '\n' {
            return None;
        }
        if ch == '\\' {
            let nx = *chars.get(idx + 1)?;
            if nx == '\n' {
                return None;
            }
            idx += 2;
            continue;
        }
        if ch == '[' {
            idx = parse_bracket(chars, idx, end)?;
            continue;
        }
        idx += 1;
    }
    None
}

fn parse_replacement(chars: &[char], mut idx: usize, end: char) -> Option<usize> {
    while let Some(&ch) = chars.get(idx) {
        if ch == end {
            return Some(idx);
        }
        if ch == '\n' {
            return None;
        }
        if ch == '\\' {
            let nx = *chars.get(idx + 1)?;
            if nx == '\n' {
                return None;
            }
            idx += 2;
            continue;
        }
        idx += 1;
    }
    None
}

fn parse_match(chars: &[char], idx: usize) -> Option<usize> {
    if chars.get(idx) != Some(&'/') {
        return None;
    }
    let close = parse_pattern(chars, idx + 1, '/')?;
    let mut after = close + 1;
    if chars.get(after) == Some(&'I') {
        after += 1;
    }
    Some(after)
}

fn parse_address(chars: &[char], idx: usize) -> usize {
    let Some(mut cur) = parse_number_or_last(chars, idx).or_else(|| parse_match(chars, idx)) else {
        return idx;
    };
    let after_first_ws = skip_spaces(chars, cur);
    if chars.get(after_first_ws) == Some(&',') {
        let rhs_start = skip_spaces(chars, after_first_ws + 1);
        let second = parse_number_or_last(chars, rhs_start)
            .or_else(|| {
                matches!(chars.get(rhs_start), Some('+' | '~'))
                    .then(|| parse_digits(chars, rhs_start + 1))
                    .flatten()
            })
            .or_else(|| parse_match(chars, rhs_start));
        if let Some(after_second) = second {
            cur = after_second;
        } else {
            return idx;
        }
    }
    let after_ws = skip_spaces(chars, cur);
    if chars.get(after_ws) == Some(&'!') {
        skip_spaces(chars, after_ws + 1)
    } else {
        after_ws
    }
}

fn parse_substitute(chars: &[char], idx: usize) -> Option<usize> {
    if chars.get(idx) != Some(&'s') {
        return None;
    }
    let delim = *chars.get(idx + 1)?;
    if !DELIMITERS.contains(delim) {
        return None;
    }
    let mid = parse_pattern(chars, idx + 2, delim)?;
    let close = parse_replacement(chars, mid + 1, delim)?;
    let mut after = close + 1;
    while let Some(&flag) = chars.get(after) {
        if matches!(flag, 'g' | 'p' | 'i' | 'I' | 'm') || flag.is_ascii_digit() {
            after += 1;
        } else {
            break;
        }
    }
    Some(after)
}

fn parse_print_cmd(chars: &[char], idx: usize) -> Option<usize> {
    let ch = *chars.get(idx)?;
    if matches!(ch, 'p' | 'd' | 'P' | 'D' | 'n' | 'N' | 'g' | 'G' | 'h' | 'H' | 'x' | 'l' | '=') {
        return Some(idx + 1);
    }
    if matches!(ch, 'q' | 'Q') {
        let mut after = idx + 1;
        while chars.get(after).is_some_and(char::is_ascii_digit) {
            after += 1;
        }
        return Some(after);
    }
    None
}

fn parse_step(chars: &[char], idx: usize) -> Option<usize> {
    let cur = skip_spaces(chars, idx);
    let after_addr = parse_address(chars, cur);
    let mut after_cmd = parse_substitute(chars, after_addr).or_else(|| parse_print_cmd(chars, after_addr))?;
    while matches!(chars.get(after_cmd), Some(' ' | '\t')) {
        after_cmd += 1;
    }
    match chars.get(after_cmd) {
        None => Some(after_cmd),
        Some(';' | '\n') => Some(after_cmd + 1),
        _ => None,
    }
}

fn script_only_prints(script: &str) -> bool {
    if script.starts_with('\'') {
        return true;
    }
    if script.trim_matches(is_js_space).is_empty() {
        return false;
    }
    let chars: Vec<char> = script.chars().collect();
    let mut idx = 0;
    while !chars[idx..].iter().all(|&c| is_js_space(c)) {
        let Some(next) = parse_step(&chars, idx) else {
            return false;
        };
        if next <= idx {
            return false;
        }
        idx = next;
    }
    true
}

fn is_short_sed_flags(arg: &str, ends_with_e: bool) -> bool {
    let Some(rest) = arg.strip_prefix('-') else { return false };
    if rest.is_empty() {
        return false;
    }
    if ends_with_e {
        let Some(before_e) = rest.strip_suffix('e') else { return false };
        before_e.chars().all(|c| matches!(c, 'n' | 'E' | 'r' | 'z' | 'u'))
    } else {
        rest.chars().all(|c| matches!(c, 'n' | 'E' | 'r' | 'z' | 'u'))
    }
}

pub fn sed_only_prints(args: &[String]) -> bool {
    let mut scripts: Vec<String> = Vec::new();
    let mut operands: Vec<String> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        if arg == "--" {
            operands.extend(args[i + 1..].iter().cloned());
            break;
        }
        if let Some(expr) = arg.strip_prefix("--expression=") {
            scripts.push(expr.to_owned());
        } else if is_short_sed_flags(arg, true) || arg == "--expression" {
            i += 1;
            scripts.push(args.get(i).cloned().unwrap_or_default());
        } else if arg.starts_with('-') && arg != "-" {
            if !is_short_sed_flags(arg, false) && !QUIET_FLAGS.contains(&arg) {
                return false;
            }
        } else {
            operands.push(arg.to_owned());
        }
        i += 1;
    }
    if scripts.is_empty() {
        scripts.push(if operands.is_empty() { String::new() } else { operands.remove(0) });
    }
    scripts.iter().all(|script| script_only_prints(script))
}
