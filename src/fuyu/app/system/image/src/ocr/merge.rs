use super::{ReadLine, Word};

const MIN_LATIN_LETTERS: usize = 2;
const SAME_ROW: f32 = 0.5;
const CJK: [&str; 3] = ["zh", "ja", "ko"];
const LATIN: [&str; 19] = [
    "en", "fr", "de", "es", "it", "pt", "nl", "sv", "da", "nb", "fi", "pl", "cs", "sk", "sl", "hr",
    "hu", "ro", "tr",
];

#[derive(Clone, Copy)]
struct Bounds {
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
}

fn primary(tag: &str) -> String {
    tag.split(['-', '_']).next().unwrap_or(tag).to_ascii_lowercase()
}

pub(crate) fn reads_cjk(tag: &str) -> bool {
    CJK.contains(&primary(tag).as_str())
}

pub(crate) fn latin_recognizer<'a>(installed: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
    installed
        .into_iter()
        .filter_map(|tag| {
            let primary = primary(tag);
            LATIN
                .iter()
                .position(|latin| *latin == primary)
                .map(|rank| (rank, tag))
        })
        .min_by_key(|(rank, _)| *rank)
        .map(|(_, tag)| tag)
}

fn is_cjk_letter(c: char) -> bool {
    matches!(c as u32, 0x1100..=0x11FF | 0x3040..=0x30FF | 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xAC00..=0xD7AF | 0xF900..=0xFAFF | 0x20000..=0x3FFFF)
}

fn is_latin_letter(c: char) -> bool {
    c.is_ascii_alphabetic() || (matches!(c as u32, 0x00C0..=0x024F) && c.is_alphabetic())
}

fn has_cjk(text: &str) -> bool {
    text.chars().any(is_cjk_letter)
}

pub(crate) fn is_latin_line(text: &str) -> bool {
    !has_cjk(text) && text.chars().filter(|c| is_latin_letter(*c)).count() >= MIN_LATIN_LETTERS
}

pub(crate) fn wants_latin(engine: &str, lines: &[ReadLine]) -> bool {
    reads_cjk(engine) && lines.iter().any(|line| is_latin_line(&line.text))
}

fn word_bounds(word: &Word) -> Bounds {
    Bounds {
        left: word.x,
        top: word.y,
        right: word.x + word.width,
        bottom: word.y + word.height,
    }
}

fn bounds(words: &[Word]) -> Option<Bounds> {
    words.iter().map(word_bounds).reduce(|all, word| Bounds {
        left: all.left.min(word.left),
        top: all.top.min(word.top),
        right: all.right.max(word.right),
        bottom: all.bottom.max(word.bottom),
    })
}

fn same_row(a: Bounds, b: Bounds) -> bool {
    let shared = a.bottom.min(b.bottom) - a.top.max(b.top);
    shared > SAME_ROW * (a.bottom - a.top).min(b.bottom - b.top)
}

fn overlaps(a: Bounds, b: Bounds) -> bool {
    same_row(a, b) && a.right.min(b.right) > a.left.max(b.left)
}

fn comes_first(a: Option<Bounds>, b: Option<Bounds>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) if same_row(a, b) => a.left <= b.left,
        (Some(a), Some(b)) => a.top <= b.top,
        _ => true,
    }
}

fn clear_of(line: ReadLine, taken: &[Bounds]) -> Option<ReadLine> {
    let total = line.words.len();
    let words: Vec<Word> = line
        .words
        .into_iter()
        .filter(|word| !taken.iter().any(|kept| overlaps(word_bounds(word), *kept)))
        .collect();
    if words.is_empty() {
        return None;
    }
    let text = if words.len() == total {
        line.text
    } else {
        words
            .iter()
            .map(|word| word.text.as_str())
            .collect::<Vec<_>>()
            .join(" ")
    };
    Some(ReadLine { text, words })
}

pub(crate) fn merge(first: Vec<ReadLine>, latin: Vec<ReadLine>) -> Vec<ReadLine> {
    let mixed = first.iter().any(|line| has_cjk(&line.text));
    let kept: Vec<Bounds> = first
        .iter()
        .filter(|line| has_cjk(&line.text))
        .filter_map(|line| bounds(&line.words))
        .collect();
    let open: Vec<Bounds> = first
        .iter()
        .filter(|line| !has_cjk(&line.text))
        .filter_map(|line| bounds(&line.words))
        .collect();
    let covers = |line: &ReadLine, others: &[Bounds]| {
        bounds(&line.words).is_some_and(|line| others.iter().any(|other| overlaps(line, *other)))
    };
    let latin: Vec<ReadLine> = latin
        .into_iter()
        .filter_map(|line| clear_of(line, &kept))
        .filter(|line| !mixed || covers(line, &open))
        .collect();
    let replaced: Vec<Bounds> = latin
        .iter()
        .filter_map(|line| bounds(&line.words))
        .collect();
    let first = first
        .into_iter()
        .filter(|line| has_cjk(&line.text) || !covers(line, &replaced));
    let mut merged = Vec::new();
    let mut latin = latin.into_iter().peekable();
    for line in first {
        let here = bounds(&line.words);
        while let Some(next) = latin.next_if(|next| !comes_first(here, bounds(&next.words))) {
            merged.push(next);
        }
        merged.push(line);
    }
    merged.extend(latin);
    merged
}
