//! Where a TOML file can be cut line by line: at a table heading that is not part of a long string
//! or of a list written over several lines.

/// What is still open at the end of the lines passed so far.
#[derive(Debug, Default)]
pub struct Quote {
    long: Option<u8>,
    depth: usize,
}

impl Quote {
    /// Reads one more line.
    pub fn pass(&mut self, line: &str) {
        let bytes = line.as_bytes();
        let mut at = 0;
        while at < bytes.len() {
            if let Some(mark) = self.long {
                if mark == b'"' && bytes[at] == b'\\' {
                    at += 2;
                } else if bytes[at..].starts_with(&[mark; 3]) {
                    self.long = None;
                    at += bytes[at..].iter().take_while(|byte| **byte == mark).count();
                } else {
                    at += 1;
                }
                continue;
            }
            match bytes[at] {
                b'#' => break,
                mark @ (b'"' | b'\'') if bytes[at..].starts_with(&[mark; 3]) => {
                    self.long = Some(mark);
                    at += 3;
                    continue;
                }
                mark @ (b'"' | b'\'') => at += string_length(&bytes[at + 1..], mark),
                b'[' | b'{' => self.depth += 1,
                b']' | b'}' => self.depth = self.depth.saturating_sub(1),
                _ => {}
            }
            at += 1;
        }
    }

    /// The next line is still part of a string or a list.
    pub fn inside(&self) -> bool {
        self.long.is_some() || self.depth > 0
    }
}

fn string_length(rest: &[u8], mark: u8) -> usize {
    let mut at = 0;
    while at < rest.len() && rest[at] != mark {
        at += if mark == b'"' && rest[at] == b'\\' { 2 } else { 1 };
    }
    at + 1
}

fn closing<'a>(rest: &'a str, close: &str) -> Option<(&'a str, &'a str)> {
    let bytes = rest.as_bytes();
    let mut at = 0;
    while at < bytes.len() {
        match bytes[at] {
            mark @ (b'"' | b'\'') => at += string_length(&bytes[at + 1..], mark),
            b']' => return rest[at..].strip_prefix(close).map(|after| (&rest[..at], after)),
            _ => {}
        }
        at += 1;
    }
    None
}

/// The name of the table a trimmed line heads, and whether it heads one of a list (`[[…]]`).
pub fn heading(line: &str) -> Option<(&str, bool)> {
    let (rest, close, listed) = match line.strip_prefix("[[") {
        Some(rest) => (rest, "]]", true),
        None => (line.strip_prefix('[')?, "]", false),
    };
    let (name, after) = closing(rest, close)?;
    let after = after.trim_start();
    let named = name.trim_start().starts_with(|first: char| first.is_alphanumeric() || "_\"'".contains(first));
    (named && (after.is_empty() || after.starts_with('#'))).then(|| (name.trim(), listed))
}
