use fuyu_contracts_media::lyrics::Line;

use super::{sung, timing as closed};
use crate::found::worded;

fn line_of(line: &str) -> Option<Line> {
    let (timing, mut rest) = line.trim().strip_prefix('[')?.split_once(']')?;
    let from_ms = timing.split_once(',')?.0.trim().parse().ok()?;
    let mut words = Vec::new();
    while let Some(tail) = rest.strip_prefix('(') {
        let (timing, tail) = closed(tail)?;
        let (from, lasts) = pair(timing)?;
        let end = next_mark(tail);
        words.push(sung(from, lasts, &tail[..end]));
        rest = &tail[end..];
    }
    let mut bare: String = words.iter().map(|word| word.text.as_str()).collect();
    bare.push_str(rest);
    Some(worded(from_ms, &bare, words))
}

fn pair(timing: &str) -> Option<(u64, u64)> {
    let mut numbers = timing.split(',').map(|number| number.trim().parse::<u64>());
    Some((numbers.next()?.ok()?, numbers.next()?.ok()?))
}

fn next_mark(text: &str) -> usize {
    let marks = text.match_indices('(').map(|(at, _)| at);
    let is_mark = |at: &usize| closed(&text[at + 1..]).is_some_and(|(timing, _)| pair(timing).is_some());
    marks.into_iter().find(is_mark).unwrap_or(text.len())
}

pub fn lines(yrc: &str) -> Vec<Line> {
    yrc.lines().filter_map(line_of).collect()
}
