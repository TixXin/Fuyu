use std::{ops::Range, rc::Rc};

use gpui::SharedString;

const LONG_GAP: u64 = 5_000;
const LAST_LINE: u64 = 12_000;

#[derive(Clone, Debug, PartialEq)]
pub struct TimedWord {
    pub text: SharedString,
    pub from: u64,
    pub until: u64,
}

impl TimedWord {
    pub fn new(text: impl Into<SharedString>, from: u64, until: u64) -> Self {
        Self { text: text.into(), from, until }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TimedLine {
    pub from: u64,
    pub until: Option<u64>,
    pub text: SharedString,
    pub words: Vec<TimedWord>,
    pub translation: SharedString,
}

impl TimedLine {
    pub fn new(from: u64, text: impl Into<SharedString>) -> Self {
        Self { from, text: text.into(), ..Self::default() }
    }

    pub fn of_words(words: impl IntoIterator<Item = TimedWord>) -> Self {
        let words: Vec<_> = words.into_iter().collect();
        let text: String = words.iter().map(|word| word.text.as_ref()).collect();
        Self { from: words.first().map_or(0, |word| word.from), until: words.last().map(|word| word.until), text: text.into(), words, ..Self::default() }
    }

    pub fn until(mut self, until: u64) -> Self {
        self.until = Some(until);
        self
    }

    pub fn translation(mut self, translation: impl Into<SharedString>) -> Self {
        self.translation = translation.into();
        self
    }

    fn silent(&self) -> bool {
        self.text.trim().is_empty()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimedNow {
    Before,
    Line(usize),
    Gap,
    Over,
}

impl TimedNow {
    pub fn has_words(self) -> bool {
        matches!(self, Self::Line(_))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sight {
    pub now: TimedNow,
    pub next: Option<u64>,
    pub(super) since: u64,
    pub(super) row: Option<usize>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TimedLines(Rc<[TimedLine]>);

impl TimedLines {
    pub fn new(lines: impl IntoIterator<Item = TimedLine>) -> Self {
        let mut lines: Vec<_> = lines.into_iter().collect();
        lines.sort_by_key(|line| line.from);
        for line in &mut lines {
            normalize(line);
        }
        Self(lines.into())
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn get(&self, at: usize) -> Option<&TimedLine> {
        self.0.get(at)
    }

    pub(super) fn translated(&self) -> bool {
        self.0.iter().any(|line| !line.translation.is_empty())
    }

    pub fn at(&self, position: f64) -> Sight {
        let place = position.max(0.0) as u64;
        let lines = &self.0;
        let Some(first) = lines.iter().position(|line| !line.silent()) else {
            return Sight { now: TimedNow::Before, next: None, since: 0, row: None };
        };
        if position < lines[first].from as f64 {
            return Sight { now: TimedNow::Before, next: Some(lines[first].from), since: 0, row: None };
        }
        let Some(at) = lines.partition_point(|line| line.from <= place).checked_sub(1) else {
            return Sight { now: TimedNow::Before, next: Some(lines[first].from), since: 0, row: None };
        };
        let line = &lines[at];
        let after = lines.get(at + 1).map(|next| next.from);
        if line.silent() {
            let worded = lines[at..].iter().find(|line| !line.silent()).map(|line| line.from);
            let begun = lines[..at].iter().rposition(|line| !line.silent()).map_or(line.from, |last| lines[last + 1].from);
            return Sight { now: if worded.is_some() { TimedNow::Gap } else { TimedNow::Over }, next: worded, since: begun, row: Some(at) };
        }
        let until = line.until.map(|until| until.max(line.from));
        let quiet = match (until, after) {
            (Some(until), Some(after)) => (after.saturating_sub(until) >= LONG_GAP).then_some(until),
            (Some(until), None) => Some(until),
            (None, Some(_)) => None,
            (None, None) => Some(line.from.saturating_add(LAST_LINE)),
        };
        match quiet {
            Some(until) if place >= until => Sight { now: if after.is_some() { TimedNow::Gap } else { TimedNow::Over }, next: after, since: until, row: Some(at) },
            _ => Sight { now: TimedNow::Line(at), next: quiet.or(after), since: line.from, row: Some(at) },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Sweep {
    pub started: bool,
    pub word: usize,
    pub share: f32,
    pub next: Option<u64>,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Sung {
    pub range: Range<usize>,
    pub from: u64,
    pub until: u64,
}

pub(super) fn normalize(line: &mut TimedLine) {
    let mut before = line.from;
    for word in &mut line.words {
        word.from = word.from.max(before);
        word.until = word.until.max(word.from);
        before = word.from;
    }
    let joined: String = line.words.iter().map(|word| word.text.as_ref()).collect();
    if !joined.is_empty() && joined != line.text.as_ref() {
        line.text = joined.into();
    }
}

fn length(text: &str) -> u64 {
    600 + text.chars().map(|letter| if letter.is_ascii() { 90 } else { 330 }).sum::<u64>()
}

pub(super) fn sung(line: &TimedLine, after: Option<u64>) -> Vec<Sung> {
    if line.words.is_empty() {
        if line.text.is_empty() {
            return Vec::new();
        }
        let until = line
            .until
            .unwrap_or_else(|| {
                let most = line.from.saturating_add(length(&line.text));
                after.map_or(most, |after| after.min(most))
            })
            .max(line.from.saturating_add(1));
        return vec![Sung { range: 0..line.text.len(), from: line.from, until }];
    }
    let mut start = 0;
    line.words
        .iter()
        .map(|word| {
            let range = start..start + word.text.len();
            start = range.end;
            Sung { range, from: word.from, until: word.until }
        })
        .collect()
}

pub(super) fn sweep(words: &[Sung], position: f64) -> Sweep {
    let begun = words.partition_point(|word| word.from as f64 <= position);
    let Some(word) = begun.checked_sub(1) else {
        return Sweep { started: false, word: 0, share: 0.0, next: words.first().map(|word| word.from) };
    };
    let Sung { from, until, .. } = words[word];
    let share = if position >= until as f64 { 1.0 } else { ((position - from as f64) / (until - from) as f64).clamp(0.0, 1.0) as f32 };
    Sweep { started: true, word, share, next: words.get(begun).map(|word| word.from) }
}
