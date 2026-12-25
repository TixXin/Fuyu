//! A block between two marker lines.

use crate::{Broken, Edited};

fn newline(text: &str) -> &'static str {
    if text.contains("\r\n") { "\r\n" } else { "\n" }
}

fn blocks(lines: &[&str], begin: &str, end: &str) -> Result<Vec<(usize, usize)>, Broken> {
    let mut found = Vec::new();
    let mut open = None;
    for (at, line) in lines.iter().enumerate() {
        let line = line.trim();
        if line == begin.trim() {
            if open.replace(at).is_some() {
                return Err(Broken(format!("{begin} starts twice")));
            }
        } else if line == end.trim() {
            let start = open
                .take()
                .ok_or_else(|| Broken(format!("{end} has no start")))?;
            found.push((start, at));
        }
    }
    match open {
        Some(_) => Err(Broken(format!("{begin} has no end"))),
        None => Ok(found),
    }
}

fn marked(text: &str) -> (&str, &str) {
    text.split_at(text.len() - text.trim_start_matches('\u{feff}').len())
}

/// Take out every block between the two marker lines, markers included. A blank line that only set
/// the block apart goes too.
pub fn cut(text: &str, begin: &str, end: &str) -> Edited {
    let (mark, text) = marked(text);
    let mut lines: Vec<&str> = text.split_inclusive('\n').collect();
    for (start, last) in blocks(&lines, begin, end)?.into_iter().rev() {
        let blank = |line: Option<&&str>| line.is_none_or(|line| line.trim().is_empty());
        let apart = start > 0 && blank(lines.get(start - 1)) && blank(lines.get(last + 1));
        lines.drain(start - usize::from(apart)..=last);
    }
    Ok(format!("{mark}{}", lines.concat()))
}

/// Put a block between the two marker lines: where it already is, else at the end.
pub fn put(text: &str, begin: &str, end: &str, body: &str) -> Edited {
    let (mark, text) = marked(text);
    let newline = newline(text);
    let body = body.trim_end_matches(['\r', '\n']);
    let block: String = [begin]
        .into_iter()
        .chain(body.lines())
        .chain([end])
        .map(|line| format!("{line}{newline}"))
        .collect();
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    if let Some((start, last)) = blocks(&lines, begin, end)?.first().copied() {
        let after = cut(&lines[last + 1..].concat(), begin, end)?;
        return Ok(format!("{mark}{}{block}{after}", lines[..start].concat()));
    }
    let gap = match text {
        "" => String::new(),
        text if text.ends_with('\n') => newline.to_owned(),
        _ => newline.repeat(2),
    };
    Ok(format!("{mark}{text}{gap}{block}"))
}
