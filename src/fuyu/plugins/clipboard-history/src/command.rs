fn without_prompt(line: &str) -> &str {
    let trimmed = line.trim_start();
    for prefix in ["$ ", "> "] {
        if let Some(rest) = trimmed.strip_prefix(prefix) {
            return rest.trim_start();
        }
    }
    let bytes = trimmed.as_bytes();
    let windows = trimmed.starts_with("PS ") || (bytes.len() > 2 && bytes[1] == b':' && bytes[2] == b'\\');
    match trimmed.find("> ") {
        Some(at) if windows => trimmed[at + 2..].trim_start(),
        _ => line,
    }
}

fn continuation(line: &str) -> (&str, bool) {
    let trimmed = line.trim_end();
    for mark in ['\\', '`', '^'] {
        if let Some(rest) = trimmed.strip_suffix(mark)
            && rest.ends_with(char::is_whitespace)
        {
            return (rest.trim_end(), true);
        }
    }
    (trimmed, false)
}

pub fn looks_like_split_command(text: &str) -> bool {
    let lines: Vec<&str> = text.trim().lines().collect();
    (2..=30).contains(&lines.len()) && lines[..lines.len() - 1].iter().any(|line| continuation(line).1)
}

pub fn flatten_command(text: &str) -> String {
    let mut out = String::new();
    let mut carry = true;
    for line in text.lines().map(without_prompt).filter(|line| !line.trim().is_empty()) {
        let (body, continued) = continuation(line);
        let joins = carry || line.starts_with(char::is_whitespace) || line.starts_with(['-', '|', '&']);
        if !out.is_empty() {
            out.push_str(if joins { " " } else { " && " });
        }
        out.push_str(body.trim());
        carry = continued;
    }
    out
}
