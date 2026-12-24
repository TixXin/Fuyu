use fuyu_system_data::text::Spelling;

use crate::readings::begins;

const WORD_BREAKS: &[char] = &['-', '_', '.', '·', '/', '\\', '(', ')', '[', ']'];

pub fn is_han(text: &str) -> bool {
    text.chars().any(|one| ('\u{3400}'..='\u{9fff}').contains(&one))
}

fn bit(one: char) -> u64 {
    let at = match one {
        'a'..='z' => u32::from(one) - u32::from('a'),
        '0'..='9' => 26 + u32::from(one) - u32::from('0'),
        _ => 36 + u32::from(one) % 28,
    };
    1 << at
}

fn letters_in(text: &str) -> u64 {
    text.chars().filter(|one| !one.is_whitespace()).fold(0, |all, one| all | bit(one))
}

fn heads(text: &str) -> String {
    let mut heads = String::new();
    let (mut fresh, mut small) = (true, false);
    for one in text.chars() {
        if one.is_whitespace() || WORD_BREAKS.contains(&one) {
            (fresh, small) = (true, false);
            continue;
        }
        if fresh || small && one.is_ascii_uppercase() {
            heads.extend(one.to_lowercase());
        }
        (fresh, small) = (false, one.is_ascii_lowercase());
    }
    heads
}

#[derive(Clone, Debug, Default)]
pub struct Word {
    lower: String,
    heads: String,
    full: String,
    initials: String,
    letters: u64,
}

impl Word {
    pub fn new(text: &str, spelling: &Spelling) -> Self {
        let lower = text.to_lowercase();
        let letters = letters_in(&lower) | letters_in(&spelling.full);
        Self {
            heads: heads(text),
            lower,
            full: spelling.full.clone(),
            initials: spelling.initials.clone(),
            letters,
        }
    }

    pub fn letters(&self) -> u64 {
        self.letters
    }

    pub fn is_spelled(&self) -> bool {
        !self.full.is_empty()
    }

    pub fn spelling(&self) -> Spelling {
        Spelling { full: self.full.clone(), initials: self.initials.clone() }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Wanted {
    lower: String,
    compact: String,
    words: Vec<String>,
    spells: bool,
    longer: bool,
    long: bool,
    letters: u64,
}

impl Wanted {
    pub fn new(text: &str) -> Self {
        let lower = text.trim().to_lowercase();
        let compact = lower.replace(' ', "");
        let words: Vec<String> = lower.split(' ').filter(|word| !word.is_empty()).map(str::to_owned).collect();
        Self {
            spells: !compact.is_empty()
                && lower.chars().all(|one| one.is_ascii_lowercase() || one.is_ascii_digit() || one == ' '),
            longer: lower.chars().nth(1).is_some(),
            long: compact.chars().nth(1).is_some(),
            letters: letters_in(&lower),
            words: if words.len() > 1 { words } else { Vec::new() },
            compact,
            lower,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.lower.is_empty()
    }

    pub fn may_be_in(&self, letters: u64) -> bool {
        self.letters & !letters == 0
    }

    pub fn score(&self, word: &Word) -> f64 {
        if self.is_empty() || !self.may_be_in(word.letters) {
            return 0.0;
        }
        if word.lower.starts_with(&self.lower) {
            return if word.lower.len() == self.lower.len() { 1.0 } else { 0.9 };
        }
        if self.longer && word.heads.starts_with(&self.lower) {
            return 0.8;
        }
        let spelled = self.spells && !word.full.is_empty();
        if spelled && begins(&word.initials, &self.compact) {
            return 0.8;
        }
        if spelled && begins(&word.full, &self.compact) {
            return 0.75;
        }
        if word.lower.contains(&self.lower) {
            return 0.6;
        }
        if spelled && self.long && (word.full.contains(&self.compact) || word.initials.contains(&self.compact)) {
            return 0.55;
        }
        if !self.words.is_empty() && self.words.iter().all(|part| word.lower.contains(part.as_str())) {
            return 0.5;
        }
        if self.longer && self.words.is_empty() && self.scattered_in(&word.lower) {
            return 0.4;
        }
        0.0
    }

    fn scattered_in(&self, text: &str) -> bool {
        let mut left = self.lower.chars();
        let mut next = left.next();
        for one in text.chars() {
            if Some(one) == next {
                next = left.next();
                if next.is_none() {
                    return true;
                }
            }
        }
        false
    }
}

pub fn score(wanted: &Wanted, title: &Word, words: &[Word]) -> f64 {
    let mut best = wanted.score(title);
    for word in words {
        if best >= 0.9 {
            break;
        }
        best = best.max(wanted.score(word) * 0.9);
    }
    best
}
