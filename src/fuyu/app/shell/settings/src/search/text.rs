use std::{
    collections::HashMap,
    sync::{Arc, Mutex, PoisonError},
};

use pinyin_pro::{
    options::{PinyinOptions, PinyinOutput, ToneType, TypeMode, VMode},
    pinyin,
};

const KEPT: usize = 8192;
const NEAR: u8 = 3;

struct Unit {
    letter: char,
    sound: String,
    starts: bool,
}

struct Spelling {
    initials: String,
    mixed: String,
    units: Vec<Unit>,
}

#[derive(Clone, Default)]
pub(crate) struct Spells(Arc<Mutex<HashMap<String, Arc<Spelling>>>>);

fn syllables(title: &str) -> Option<Vec<String>> {
    let options = PinyinOptions { tone_type: ToneType::None, type_mode: TypeMode::Array, v: VMode::V, ..PinyinOptions::default() };
    match pinyin(title, options) {
        PinyinOutput::Arr(syllables) => Some(syllables),
        _ => None,
    }
}

pub(crate) fn sound(title: &str) -> String {
    syllables(title).map_or_else(|| title.to_lowercase(), |syllables| syllables.concat().to_lowercase())
}

fn reads(units: &[Unit], word: &str) -> bool {
    if word.is_empty() {
        return true;
    }
    let Some((unit, next)) = units.split_first() else { return false };
    if word.strip_prefix(unit.letter).is_some_and(|rest| reads(next, rest)) {
        return true;
    }
    !unit.sound.is_empty()
        && (unit.sound.starts_with(word) || word.strip_prefix(unit.sound.as_str()).is_some_and(|rest| reads(next, rest)))
}

fn is_one_off(one: &[char], other: &[char]) -> bool {
    let same = one.iter().zip(other).take_while(|(one, other)| one == other).count();
    if same == 0 {
        return false;
    }
    let (one, other) = (&one[same..], &other[same..]);
    match (one.len(), other.len()) {
        (0, 0) => true,
        (long, short) if long == short => {
            one[1..] == other[1..] || long > 1 && one[0] == other[1] && one[1] == other[0] && one[2..] == other[2..]
        }
        (long, short) if long == short + 1 => one[1..] == *other,
        (short, long) if long == short + 1 => *one == other[1..],
        _ => false,
    }
}

fn starts_nearly(text: &[char], word: &[char]) -> bool {
    (word.len() - 1..=word.len() + 1).any(|end| text.get(..end).is_some_and(|start| is_one_off(start, word)))
}

impl Spelling {
    fn of(title: &str) -> Self {
        let letters: Vec<char> = title.chars().collect();
        let sounds = syllables(title).filter(|sounds| sounds.len() == letters.len()).unwrap_or_else(|| letters.iter().map(char::to_string).collect());
        let mut units = Vec::with_capacity(letters.len());
        let mut in_word = false;
        for (letter, sound) in letters.into_iter().zip(sounds) {
            if !letter.is_alphanumeric() {
                in_word = false;
                continue;
            }
            let sound = if !letter.is_ascii() && !sound.is_empty() && sound.is_ascii() { sound.to_lowercase() } else { String::new() };
            let is_latin = sound.is_empty();
            units.push(Unit { letter, sound, starts: !(is_latin && in_word) });
            in_word = is_latin;
        }
        let initials = units.iter().filter_map(|unit| unit.sound.chars().next()).collect();
        let mixed = units.iter().map(|unit| unit.sound.chars().next().unwrap_or(unit.letter)).collect();
        Self { initials, mixed, units }
    }

    fn starts(&self) -> impl Iterator<Item = &[Unit]> {
        self.units.iter().enumerate().filter(|(_, unit)| unit.starts).map(|(at, _)| &self.units[at..])
    }

    fn is_short_for(&self, word: &str) -> bool {
        word.len() >= 2 && word.bytes().all(|byte| byte.is_ascii_lowercase()) && (self.initials.contains(word) || self.mixed.contains(word))
    }

    fn reads(&self, word: &str) -> bool {
        let least = if word.is_ascii() { 3 } else { 2 };
        word.chars().count() >= least && self.starts().any(|units| reads(units, word))
    }

    fn nearly_reads(&self, word: &[char]) -> bool {
        self.starts().filter(|units| !units[0].sound.is_empty()).any(|units| {
            let sound: Vec<char> = units.iter().flat_map(|unit| {
                let letter = unit.sound.is_empty().then_some(unit.letter);
                unit.sound.chars().chain(letter)
            }).take(word.len() + 1).collect();
            starts_nearly(&sound, word)
        })
    }

    fn sounds_as(&self, said: &Self) -> bool {
        said.units.len() >= 2
            && self.units.windows(said.units.len()).any(|units| {
                units.iter().zip(&said.units).all(|(unit, said)| unit.letter == said.letter || !said.sound.is_empty() && unit.sound == said.sound)
            })
    }
}

impl Spells {
    fn of(&self, title: &str) -> Option<Arc<Spelling>> {
        if title.is_ascii() {
            return None;
        }
        let all = || self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let kept = all().get(title).cloned();
        Some(kept.unwrap_or_else(|| {
            let made = Arc::new(Spelling::of(title));
            let mut all = all();
            if all.len() >= KEPT {
                all.clear();
            }
            all.insert(title.to_owned(), Arc::clone(&made));
            made
        }))
    }
}

pub(crate) fn sounds_like(title: &str, word: &str) -> bool {
    thread_local! {
        static SPELLED: Spells = Spells::default();
    }
    word.bytes().all(|byte| byte.is_ascii_lowercase())
        && SPELLED.with(|spells| spells.of(&title.to_lowercase())).is_some_and(|spelling| spelling.is_short_for(word) || spelling.reads(word))
}

pub(crate) struct Text {
    names: [String; 2],
    spelled: Option<Arc<Spelling>>,
    other: Vec<String>,
    old_ids: Vec<String>,
}

fn is_old_id(text: &str) -> bool {
    text.is_ascii() && !text.contains(' ') && text.starts_with(|first: char| first.is_ascii_lowercase()) && text.contains(|one: char| one.is_ascii_uppercase())
}

impl Text {
    pub(crate) fn new(zh: &str, en: &str, other: &[&str], spells: &Spells) -> Self {
        let names = [zh, en].map(str::to_lowercase);
        let (old_ids, other): (Vec<&str>, Vec<&str>) = other.iter().copied().filter(|text| !text.is_empty()).partition(|text| is_old_id(text));
        let lowered = |texts: Vec<&str>| texts.into_iter().map(str::to_lowercase).collect();
        Self { spelled: spells.of(&names[0]), names, other: lowered(other), old_ids: lowered(old_ids) }
    }

    fn weigh(&self, word: &str) -> Option<u8> {
        if self.names.iter().any(|name| name.contains(word)) || self.spelled.as_ref().is_some_and(|spelled| spelled.is_short_for(word)) {
            return Some(1);
        }
        let is_there = self.spelled.as_ref().is_some_and(|spelled| spelled.reads(word))
            || self.old_ids.iter().any(|id| id == word)
            || self.other.iter().any(|text| text.contains(word));
        is_there.then_some(2)
    }

    fn is_near(&self, word: &str, spells: &Spells) -> bool {
        let letters: Vec<char> = word.chars().collect();
        if word.is_ascii() {
            return letters.len() >= 4 && word.bytes().all(|byte| byte.is_ascii_lowercase()) && self.is_near_latin(&letters);
        }
        let is_said = || self.spelled.as_ref().zip(spells.of(word)).is_some_and(|(spelled, said)| spelled.sounds_as(&said));
        let is_written = || {
            let name: Vec<char> = self.names[0].chars().collect();
            letters.len() >= 3 && name.windows(letters.len()).any(|part| is_one_off(part, &letters))
        };
        is_said() || is_written()
    }

    fn is_near_latin(&self, word: &[char]) -> bool {
        let mut parts = self.names.iter().flat_map(|name| name.split(|letter: char| !letter.is_ascii_alphanumeric())).filter(|part| !part.is_empty());
        let is_long = word.len() >= 5;
        parts.any(|part| {
            let part: Vec<char> = part.chars().collect();
            is_one_off(&part, word) || is_long && starts_nearly(&part, word)
        }) || is_long && self.spelled.as_ref().is_some_and(|spelled| spelled.nearly_reads(word))
    }
}

pub(crate) struct Query {
    words: Vec<String>,
    exact: String,
    joined: String,
    spells: Spells,
}

impl Query {
    pub(crate) fn new(text: &str, spells: &Spells) -> Option<Self> {
        let exact = text.trim().to_lowercase();
        let words: Vec<_> = exact.split_whitespace().map(str::to_owned).collect();
        (!words.is_empty()).then(|| Self { joined: words.concat(), words, exact, spells: spells.clone() })
    }

    pub(super) fn is(&self, text: &str) -> bool {
        self.exact == text
    }

    pub(crate) fn weigh(&self, text: &Text) -> Option<u8> {
        if text.names.contains(&self.exact) {
            return Some(0);
        }
        let by_word = self.words.iter().try_fold(1, |rank, word| Some(text.weigh(word)?.max(rank)));
        by_word.or_else(|| (self.words.len() > 1 && text.spelled.as_ref().is_some_and(|spelled| spelled.reads(&self.joined))).then_some(2))
    }

    pub(crate) fn weigh_loosely(&self, text: &Text) -> Option<u8> {
        self.weigh(text).or_else(|| {
            let is_near = |word: &String| text.weigh(word).is_some() || text.is_near(word, &self.spells);
            (self.words.iter().all(is_near) || self.words.len() > 1 && text.is_near(&self.joined, &self.spells)).then_some(NEAR)
        })
    }

    pub(crate) fn text(&self, zh: &str, en: &str, other: &[&str]) -> Text {
        Text::new(zh, en, other, &self.spells)
    }
}

pub(crate) fn narrow<T>(query: Option<&Query>, items: Vec<T>, text: impl Fn(&Query, &T) -> Text) -> Vec<T> {
    let Some(query) = query else { return items };
    let texts: Vec<_> = items.iter().map(|item| text(query, item)).collect();
    let is_there = texts.iter().any(|text| query.weigh(text).is_some());
    let fits = |text: &Text| if is_there { query.weigh(text).is_some() } else { query.weigh_loosely(text).is_some() };
    items.into_iter().zip(texts).filter(|(_, text)| fits(text)).map(|(item, _)| item).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rank(text: &str, zh: &str, en: &str) -> Option<u8> {
        let query = Query::new(text, &Spells::default()).unwrap();
        query.weigh(&query.text(zh, en, &[]))
    }

    fn is_near(text: &str, zh: &str, en: &str) -> bool {
        let query = Query::new(text, &Spells::default()).unwrap();
        let name = query.text(zh, en, &[]);
        query.weigh(&name).is_none() && query.weigh_loosely(&name).is_some()
    }

    #[test]
    fn a_name_is_found_by_its_first_letters_or_by_whole_syllables() {
        for (text, expected) in [
            ("计算器", Some(0)), ("jsq", Some(1)), ("jisuan", Some(2)), ("suanqi", Some(2)), ("jisuanq", Some(2)),
            ("ji suan", Some(2)), ("ji suan qi", Some(2)), ("计suan", Some(2)),
            ("uan", None), ("ji", None), ("suan ji", None),
        ] {
            assert_eq!(rank(text, "计算器", "Calculator"), expected, "{text}");
        }
        assert!(sounds_like("过滤", "guolv"));
        assert!(sounds_like("计算器", "jsq") && sounds_like("计算器", "jisuan"));
        assert!(!sounds_like("计算器", "ji") && !sounds_like("Calculator", "cal"));
    }

    #[test]
    fn chinese_and_latin_in_one_name_are_read_together() {
        for text in ["githubtongzhi", "github tong zhi", "GitHub tz", "tongzhi github", "hubtz"] {
            assert!(rank(text, "GitHub 通知", "GitHub inbox").is_some(), "{text}");
        }
        assert_eq!(rank("ubtong", "GitHub 通知", "GitHub inbox"), None);
        assert!(rank("aizhushou", "AI 助手", "Assistant").is_some());
    }

    #[test]
    fn one_wrong_letter_still_finds_a_name_but_two_do_not() {
        for text in ["calculatr", "claculator", "calculatorr", "calcalator", "jisaunqi", "jisuamqi", "ji saun qi", "计蒜器", "计算机"] {
            assert!(is_near(text, "计算器", "Calculator"), "{text}");
        }
        for text in ["cxlcxlator", "xalculator", "cal", "calender", "jsuq", "日历", "记", "机器"] {
            assert!(!is_near(text, "计算器", "Calculator"), "{text}");
        }
    }

    #[test]
    fn near_names_are_offered_only_when_nothing_matches() {
        let narrowed = |text: &str| {
            let query = Query::new(text, &Spells::default());
            narrow(query.as_ref(), vec!["clock", "clocks", "block"], |query, name| query.text(name, name, &[]))
        };
        assert_eq!(narrowed("clock"), ["clock", "clocks"]);
        assert_eq!(narrowed("clokc"), ["clock", "clocks"]);
        assert_eq!(narrowed("calendar"), Vec::<&str>::new());
        assert_eq!(narrowed(" ").len(), 3);
    }

    #[test]
    fn spellings_are_kept_up_to_a_limit() {
        let spells = Spells::default();
        let first = spells.of("计算器").unwrap();
        assert!(Arc::ptr_eq(&first, &spells.of("计算器").unwrap()));
        spells.0.lock().unwrap().extend((0..KEPT).map(|at| (at.to_string(), Arc::clone(&first))));
        spells.of("时钟");
        assert!(spells.0.lock().unwrap().len() <= KEPT);
    }
}
