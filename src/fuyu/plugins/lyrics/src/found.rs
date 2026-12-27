use fuyu_contracts_media::lyrics::{Line, Word};
use serde::{Deserialize, Serialize};

use crate::matching::{clean_title, fold};

pub const PURE_MUSIC: &str = "纯音乐，请欣赏";

pub const MOST_BYTES: usize = 1 << 20;
pub const LINE_BYTES: usize = 96;
pub const WORD_BYTES: usize = 56;
const MOST_BENEATH: usize = 2_000;

const SAME_TIME_MS: u64 = 50;
const CREDIT_WORDS: [&str; 30] = [
    "作词",
    "作曲",
    "编曲",
    "词",
    "曲",
    "制作人",
    "制作",
    "监制",
    "和声",
    "混音",
    "母带",
    "录音",
    "吉他",
    "贝斯",
    "鼓",
    "键盘",
    "弦乐",
    "出品",
    "发行",
    "演唱",
    "原唱",
    "翻唱",
    "op",
    "sp",
    "lyrics",
    "lyricist",
    "composer",
    "arranger",
    "producer",
    "written by",
];
const CREDIT_PARTS: [&str; 22] = [
    "作词", "作曲", "编曲", "录音", "混音", "母带", "制作", "监制", "和声", "吉他", "贝斯", "键盘", "弦乐", "出品", "发行", "版权", "统筹",
    "策划", "企划", "鸣谢", "配唱", "人声",
];
const MAX_CREDIT_HEADING_CHARS: usize = 8;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Found {
    pub lines: Vec<Line>,
}

pub fn sent_bytes(text: &str) -> usize {
    let one = |byte: u8| match byte {
        b'"' | b'\\' => 2,
        0..=31 => 6,
        _ => 1,
    };
    text.bytes().map(one).sum()
}

pub fn line_bytes(line: &Line, words: bool) -> usize {
    let timed = || line.words.iter().map(|word| WORD_BYTES + sent_bytes(&word.text)).sum();
    LINE_BYTES + sent_bytes(&line.text) + sent_bytes(&line.translation) + if words { timed() } else { 0 }
}

impl Found {
    pub fn bytes(&self) -> usize {
        self.lines.iter().map(|line| line_bytes(line, true)).sum()
    }

    pub fn fitted(mut self) -> Option<Self> {
        let whole = self.bytes();
        if whole <= MOST_BYTES {
            return Some(self);
        }
        let bare: usize = self.lines.iter().map(|line| line_bytes(line, false)).sum();
        if bare > MOST_BYTES {
            eprintln!("the lyrics are left out: {bare} bytes without timed words, and {MOST_BYTES} is the most");
            return None;
        }
        eprintln!("the lyrics lose their timed words: {whole} bytes with them, and {MOST_BYTES} is the most");
        for line in &mut self.lines {
            line.words = Vec::new();
        }
        Some(self)
    }

    pub fn pure_music() -> Self {
        Self { lines: vec![Line::new().with_text(PURE_MUSIC.to_owned())] }
    }

    pub fn is_pure_music(&self) -> bool {
        matches!(&self.lines[..], [line] if line.text == PURE_MUSIC)
    }

    pub fn has_words(&self) -> bool {
        self.lines.iter().any(|line| !line.words.is_empty())
    }

    pub fn of(lines: Vec<Line>) -> Option<Self> {
        let lines = tidy(lines);
        lines.iter().any(|line| !line.text.is_empty()).then_some(Self { lines }).and_then(Self::fitted)
    }

    pub fn without_credits(mut lines: Vec<Line>, title: &str) -> Option<Self> {
        lines.retain(|line| !is_credit(&line.text, title));
        Self::of(lines)
    }
}

pub fn is_credit(text: &str, title: &str) -> bool {
    let text = fold(text);
    if let Some((head, _)) = text.split_once([':', '：']) {
        let head = head.trim();
        let short = head.chars().count() <= MAX_CREDIT_HEADING_CHARS;
        if CREDIT_WORDS.contains(&head) || (short && CREDIT_PARTS.iter().any(|part| head.contains(part))) {
            return true;
        }
    }
    let title = clean_title(title);
    !title.is_empty() && text.split_once(" - ").is_some_and(|(left, right)| clean_title(left) == title || clean_title(right) == title)
}

pub fn plain(from_ms: u64, text: &str) -> Line {
    Line::new().with_from_ms(from_ms).with_text(text.trim().to_owned())
}

pub fn worded(from_ms: u64, text: &str, mut words: Vec<Word>) -> Line {
    words.retain(|word| !word.text.is_empty());
    if words.iter().all(|word| word.text.trim().is_empty()) {
        return plain(from_ms, text);
    }
    while words.first().is_some_and(|word| word.text.trim().is_empty()) {
        words.remove(0);
    }
    while words.last().is_some_and(|word| word.text.trim().is_empty()) {
        words.pop();
    }
    if let Some(first) = words.first_mut() {
        first.text = first.text.trim_start().to_owned();
    }
    if let Some(last) = words.last_mut() {
        last.text = last.text.trim_end().to_owned();
    }
    let until = words.iter().map(|word| word.until_ms).max().filter(|until| *until > from_ms);
    Line::new().with_from_ms(from_ms).with_until_ms(until).with_text(words.iter().map(|word| word.text.as_str()).collect()).with_words(words).with_translation(String::new())
}

pub fn translate(lines: &mut [Line], translations: &[Line]) {
    let mut said: Vec<&Line> = translations.iter().filter(|other| !matches!(other.text.as_str(), "" | "//")).collect();
    said.sort_by_key(|other| other.from_ms);
    for line in lines.iter_mut().filter(|line| !line.text.is_empty()) {
        let first = said.partition_point(|other| other.from_ms + SAME_TIME_MS <= line.from_ms);
        let same = said.get(first).filter(|other| other.from_ms < line.from_ms.saturating_add(SAME_TIME_MS));
        if let Some(same) = same.filter(|same| same.text != line.text) {
            line.translation.clone_from(&same.text);
        }
    }
}

fn tidy(mut lines: Vec<Line>) -> Vec<Line> {
    lines.sort_by_key(|line| line.from_ms);
    let mut kept: Vec<Line> = Vec::with_capacity(lines.len());
    for line in lines {
        let Some(last) = kept.last_mut().filter(|last| last.from_ms == line.from_ms) else {
            kept.push(line);
            continue;
        };
        if last.text.is_empty() {
            *last = line;
        } else if !line.text.is_empty() && line.text != last.text && last.translation.len() <= MOST_BENEATH {
            let (main, other) = if last.words.is_empty() && !line.words.is_empty() { (line, last.clone()) } else { (last.clone(), line) };
            *last = beneath(main, other);
        }
    }
    kept
}

fn beneath(mut main: Line, other: Line) -> Line {
    let mut below: Vec<String> = Vec::new();
    for text in [main.translation, other.text, other.translation] {
        if !text.is_empty() && !below.contains(&text) {
            below.push(text);
        }
    }
    main.translation = below.join(" / ");
    main.until_ms = main.until_ms.max(other.until_ms);
    main
}
