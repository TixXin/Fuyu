use fuyu_contracts_media::lyrics::Line;

use super::{sung, timing as closed};
use crate::found::worded;
use crate::markup::{Markup, Piece, attribute};

fn content(xml: &str) -> Option<String> {
    Markup::new(xml).find_map(|piece| match piece {
        Piece::Open { attributes, .. } => attribute(attributes, "LyricContent"),
        _ => None,
    })
}

fn pair(text: &str) -> Option<(u64, u64)> {
    let (from, lasts) = text.split_once(',')?;
    Some((from.trim().parse().ok()?, lasts.trim().parse().ok()?))
}

fn line_of(line: &str) -> Option<Line> {
    let (timing, mut rest) = line.trim().strip_prefix('[')?.split_once(']')?;
    let (from_ms, _) = pair(timing)?;
    let mut words = Vec::new();
    let mut pending = String::new();
    while let Some(open) = rest.find('(') {
        let timed = closed(&rest[open + 1..]).and_then(|(timing, after)| Some((pair(timing)?, after)));
        match timed {
            Some(((from, lasts), after)) => {
                pending.push_str(&rest[..open]);
                words.push(sung(from.max(from_ms), lasts, &pending));
                pending.clear();
                rest = after;
            }
            None => {
                pending.push_str(&rest[..=open]);
                rest = &rest[open + 1..];
            }
        }
    }
    pending.push_str(rest);
    if let Some(last) = words.last_mut() {
        last.text.push_str(&pending);
        pending = words.iter().map(|word| word.text.as_str()).collect();
    }
    Some(worded(from_ms, &pending, words))
}

pub fn lines(qrc: &str) -> Vec<Line> {
    let content = content(qrc);
    content.as_deref().unwrap_or(qrc).lines().filter_map(line_of).collect()
}
