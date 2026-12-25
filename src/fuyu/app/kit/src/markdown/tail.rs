use std::borrow::Cow;

const LONGEST_LINK: usize = 2000;

fn fence(line: &str) -> Option<&str> {
    let line = line.trim_start_matches(' ');
    let mark = line.chars().next().filter(|letter| matches!(letter, '`' | '~'))?;
    let long = line.len() - line.trim_start_matches(mark).len();
    (long >= 3).then(|| &line[..long])
}

fn starts_afresh(line: &str) -> bool {
    let Some(first) = line.chars().next() else {
        return false;
    };
    let digits = line.trim_start_matches(|letter: char| letter.is_ascii_digit());
    let counted = digits.len() < line.len() && digits.starts_with(['.', ')']);
    !(first.is_whitespace() || counted || matches!(first, '-' | '*' | '+' | '>' | '[' | '|') && !line.starts_with("**"))
}

pub(super) fn settled(source: &str) -> usize {
    let (mut at, mut end, mut blank) = (0, 0, false);
    let mut open: Option<&str> = None;
    for line in source.split_inclusive('\n') {
        let bare = line.trim_end();
        match (open, fence(bare)) {
            (Some(mark), Some(found)) if found.starts_with(mark) && bare.trim_start().len() == found.len() => open = None,
            (Some(_), _) => {}
            (None, found) => {
                if blank && starts_afresh(line) {
                    end = at;
                }
                open = found;
            }
        }
        blank = open.is_none() && bare.is_empty();
        at += line.len();
    }
    end
}

pub(super) fn mended(tail: &str) -> Cow<'_, str> {
    let mut open = None;
    for line in tail.lines() {
        match (open, fence(line)) {
            (Some(mark), Some(found)) if found.starts_with(mark) => open = None,
            (None, Some(found)) => open = Some(found),
            _ => {}
        }
    }
    if open.is_some() {
        return Cow::Borrowed(tail);
    }
    let from = tail.trim_end().rfind("\n\n").map_or(0, |at| at + 2);
    let (kept, last) = tail.split_at(from);
    let last = last.trim_end();
    let mut marks: Vec<&str> = Vec::new();
    let mut bracket = None;
    let mut at = 0;
    let mut before = ' ';
    let mut counted = 0;
    while let Some(letter) = last[at..].chars().next() {
        let rest = &last[at..];
        let coded = marks.last().is_some_and(|mark| mark.starts_with('`'));
        let long = match letter {
            '\\' if !coded => 1 + rest[1..].chars().next().map_or(0, char::len_utf8),
            '`' => {
                let long = rest.len() - rest.trim_start_matches('`').len();
                if marks.last() == Some(&&rest[..long]) {
                    marks.pop();
                } else if !coded {
                    marks.push(&rest[..long]);
                }
                long
            }
            '*' | '_' | '~' if !coded => {
                if counted <= at {
                    counted = last.len() - rest.trim_start_matches(letter).len();
                }
                let run = counted - at;
                let after = rest[run..].chars().next();
                let long = run.min(2);
                let mark = &rest[..long];
                let opens = after.is_some_and(|after| !after.is_whitespace()) && (letter != '_' || !before.is_alphanumeric());
                let closes = !before.is_whitespace();
                let halfway = after.is_none() && marks.last().is_some_and(|last| last.len() > long && last.starts_with(letter));
                if halfway {
                    return Cow::Owned(format!("{kept}{}", close(&last[..at], &marks)));
                }
                if letter == '~' && long < 2 {
                } else if closes && marks.last() == Some(&mark) {
                    marks.pop();
                } else if opens {
                    marks.push(mark);
                } else if after.is_none() {
                    return Cow::Owned(format!("{kept}{}", close(last[..at].trim_end(), &marks)));
                }
                long
            }
            '[' if !coded => {
                bracket = Some(at);
                1
            }
            ']' if !coded => {
                match (bracket, rest[1..].chars().next()) {
                    (Some(_), Some('(')) => {
                        if let Some(end) = rest.find(')') {
                            bracket = None;
                            end + 1
                        } else {
                            rest.len()
                        }
                    }
                    (_, None) => 1,
                    _ => {
                        bracket = None;
                        1
                    }
                }
            }
            _ => letter.len_utf8(),
        };
        before = last[at..at + long].chars().next_back().unwrap_or(' ');
        at += long;
    }
    let half = bracket.filter(|start| last.len() - start < LONGEST_LINK);
    if let Some(start) = half {
        let picture = last[..start].ends_with('!');
        let words = last[start + 1..].split(']').next().unwrap_or_default();
        let plain = if picture { last[..start - 1].to_owned() } else { format!("{}{words}", &last[..start]) };
        return Cow::Owned(format!("{kept}{}", close(plain.trim_end(), &marks)));
    }
    if marks.is_empty() { Cow::Borrowed(tail) } else { Cow::Owned(format!("{kept}{}", close(last, &marks))) }
}

fn close(words: &str, marks: &[&str]) -> String {
    let mut words = words.to_owned();
    for mark in marks.iter().rev() {
        if let Some(bare) = words.strip_suffix(mark) {
            words.truncate(bare.trim_end().len());
        } else {
            words.push_str(mark);
        }
    }
    words
}
