pub struct EntryBlock {
    pub text: String,
    pub id: Option<String>,
    pub disabled: Option<String>,
    pub sound: bool,
}

fn starts_entry(row: &str) -> bool {
    row.strip_prefix('-').is_some_and(|rest| rest.is_empty() || rest.starts_with([' ', '\t']))
}

fn ignorable(row: &str) -> bool {
    let row = row.trim();
    row.is_empty() || row.starts_with('#')
}

fn top_level<'a>(row: &'a str, key: &str) -> Option<&'a str> {
    let inner = row.strip_prefix("- ").or_else(|| row.strip_prefix("  "))?;
    let value = inner.strip_prefix(key)?.strip_prefix(':')?;
    (value.is_empty() || value.starts_with(' ')).then(|| without_comment(value).trim())
}

fn without_comment(text: &str) -> &str {
    if text.trim_start().starts_with('#') {
        return "";
    }
    text.find(" #").map_or(text, |at| &text[..at])
}

fn unquoted(value: &str) -> &str {
    ['\'', '"'].into_iter().find_map(|quote| value.strip_prefix(quote)?.strip_suffix(quote)).unwrap_or(value)
}

fn name_of(value: &str) -> Option<String> {
    let name = unquoted(value);
    (!name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || "@/._-".contains(c))).then(|| name.to_owned())
}

pub fn blocks(text: &str) -> Option<Vec<EntryBlock>> {
    let mut groups: Vec<Vec<&str>> = Vec::new();
    for row in text.lines() {
        match groups.last_mut() {
            _ if starts_entry(row) => groups.push(vec![row]),
            Some(group) => group.push(row),
            None if ignorable(row) => {}
            None => return None,
        }
    }
    let block = |rows: Vec<&str>| {
        let last = |key: &str| rows.iter().filter_map(|row| top_level(row, key)).next_back();
        EntryBlock { id: last("id").and_then(name_of), disabled: last("disabled").map(str::to_owned), sound: sound(&rows), text: rows.join("\n") }
    };
    (!groups.is_empty()).then(|| groups.into_iter().map(block).collect())
}

enum Open {
    Nothing,
    Nested,
    Scalar { indent: usize },
    Flow(Flow),
}

#[derive(Default)]
struct Flow {
    closers: Vec<char>,
    quote: Option<char>,
    escaped: bool,
}

impl Flow {
    fn feed(&mut self, text: &str) -> Option<bool> {
        let mut before = ' ';
        for (at, c) in text.char_indices() {
            if let Some(quote) = self.quote {
                if self.escaped {
                    self.escaped = false;
                } else if c == '\\' && quote == '"' {
                    self.escaped = true;
                } else if c == quote {
                    self.quote = None;
                }
            } else {
                match c {
                    '"' | '\'' if before.is_whitespace() || "[{,:".contains(before) => self.quote = Some(c),
                    '[' => self.closers.push(']'),
                    '{' => self.closers.push('}'),
                    ']' | '}' if self.closers.pop() != Some(c) => return None,
                    '#' if before.is_whitespace() => break,
                    _ => {}
                }
            }
            if self.closers.is_empty() && self.quote.is_none() {
                return ignorable(&text[at + c.len_utf8()..]).then_some(true);
            }
            before = c;
        }
        Some(false)
    }
}

fn opened(value: &str, indent: usize) -> Option<Open> {
    let value = value.trim();
    let Some(first) = value.chars().next().filter(|first| *first != '#') else { return Some(Open::Nested) };
    match first {
        '[' | '{' | '"' | '\'' => {
            let mut flow = Flow::default();
            Some(if flow.feed(value)? { Open::Nothing } else { Open::Flow(flow) })
        }
        '|' | '>' => Some(Open::Scalar { indent }),
        '&' | '*' | '!' | '%' | '@' | '`' | ']' | '}' | ',' => None,
        _ => {
            let plain = without_comment(value).trim_end();
            let broken = plain.contains(": ") || plain.ends_with(':') || plain.starts_with("- ") || plain.starts_with("? ");
            (!broken).then_some(Open::Nothing)
        }
    }
}

fn pair(text: &str) -> Option<(&str, &str)> {
    let (key, value) = text.split_once(':')?;
    let named = !key.is_empty() && key.chars().all(|c| c.is_ascii_alphanumeric() || "_-.$@/".contains(c));
    (named && (value.is_empty() || value.starts_with(' '))).then_some((key, value))
}

fn nested(text: &str, indent: usize) -> Option<Open> {
    let (mut text, mut indent) = (text, indent);
    while let Some(rest) = text.strip_prefix("- ") {
        indent += 2;
        text = rest.trim_start();
    }
    if text == "-" {
        return Some(Open::Nested);
    }
    let value = match pair(text) {
        Some((_, value)) => value,
        None if text.starts_with(['"', '\'']) && text.contains(':') => return None,
        None => text,
    };
    opened(value, indent)
}

fn sound(rows: &[&str]) -> bool {
    let mut open = Open::Nothing;
    let mut keys: Vec<&str> = Vec::new();
    let mut floor: Option<usize> = None;
    for (at, row) in rows.iter().enumerate() {
        if let Open::Flow(flow) = &mut open {
            match flow.feed(row) {
                Some(true) => open = Open::Nothing,
                Some(false) => {}
                None => return false,
            }
            continue;
        }
        if ignorable(row) {
            continue;
        }
        let spaces = row.len() - row.trim_start_matches(' ').len();
        if matches!(open, Open::Scalar { indent } if spaces > indent) {
            continue;
        }
        let text = if at == 0 { row.strip_prefix("- ").unwrap_or_default() } else { &row[spaces..] };
        if text.starts_with('\t') {
            return false;
        }
        let top = at == 0 || spaces == 2;
        let next = if top {
            let Some((key, value)) = pair(text) else { return false };
            if keys.contains(&key) {
                return false;
            }
            keys.push(key);
            let next = opened(value, 2);
            floor = matches!(next, Some(Open::Nested)).then_some(3);
            next
        } else {
            let Some(least) = floor else { return false };
            if spaces < least {
                return false;
            }
            if least == 3 {
                floor = Some(spaces);
            }
            nested(text, spaces)
        };
        match next {
            Some(next) => open = next,
            None => return false,
        }
    }
    !matches!(open, Open::Flow(_))
}

#[cfg(test)]
#[path = "soundness_tests.rs"]
mod tests;
