use pinyin_pro::{
    data::{
        DICT1_ENTRIES, PATTERNS2, PATTERNS3, PATTERNS4, PATTERNS5,
        special::{NUMBER_WORD_MAP, NUMBERS},
    },
    pinyin_utils::strip_tone,
    segmentit::{DICT_BUILTIN, MatchPattern, PRIO_NORMAL, PROB_DICT, PROB_RULE, RawPattern, max_probability},
};

const LONGEST: usize = 5;

const COUNTS: [(&str, &str); 6] = [
    ("零一", "líng yī"),
    ("〇一", "líng yī"),
    ("十一", "shí yī"),
    ("一十", "yī shí"),
    ("第一", "dì yī"),
    ("一十一", "yī shí yī"),
];

pub(super) struct Readings {
    letters: Box<[u16]>,
    words: Box<[&'static RawPattern]>,
}

fn letter_at(at: u16) -> Option<char> {
    DICT1_ENTRIES[usize::from(at)].0.chars().next()
}

fn is(word: &str, letters: &[char]) -> bool {
    word.chars().eq(letters.iter().copied())
}

fn counted(letters: &[char]) -> Option<String> {
    if let Some((_, sound)) = COUNTS.iter().find(|(count, _)| is(count, letters)) {
        return Some((*sound).to_owned());
    }
    let (last, number) = letters.split_last()?;
    let (_, unit) = NUMBER_WORD_MAP.iter().find(|(unit, _)| is(unit, &[*last]))?;
    let (_, number) = NUMBERS.iter().find(|(one, _)| is(one, number))?;
    Some(format!("{number} {unit}"))
}

fn toneless(sound: &str) -> String {
    strip_tone(sound).replace('ü', "v")
}

impl Readings {
    pub(super) fn new() -> Self {
        let mut letters: Box<[u16]> = (0..).take(DICT1_ENTRIES.len()).collect();
        letters.sort_unstable_by_key(|at| letter_at(*at));
        let mut words: Box<[&'static RawPattern]> = [PATTERNS5, PATTERNS4, PATTERNS3, PATTERNS2].into_iter().flatten().collect();
        words.sort_unstable_by_key(|word| word.zh);
        Self { letters, words }
    }

    pub(super) fn syllables(&self, text: &str) -> Vec<String> {
        let letters: Vec<char> = text.chars().collect();
        let mut syllables: Vec<String> = Vec::with_capacity(letters.len());
        for word in max_probability(&self.words_in(&letters), letters.len()) {
            let read = syllables.len();
            syllables.extend((read..word.index).map(|at| self.alone(&letters, at)));
            syllables.extend(word.pinyin.split(' ').map(toneless));
        }
        let read = syllables.len();
        syllables.extend((read..letters.len()).map(|at| self.alone(&letters, at)));
        syllables
    }

    fn words_in(&self, letters: &[char]) -> Vec<MatchPattern> {
        let mut found = Vec::new();
        for end in 2..=letters.len() {
            for index in end.saturating_sub(LONGEST)..end - 1 {
                let Some((pinyin, prob)) = self.word(&letters[index..end]) else { continue };
                found.push(MatchPattern {
                    zh: String::new(),
                    pinyin,
                    prob,
                    len: end - index,
                    prio: PRIO_NORMAL,
                    dict: DICT_BUILTIN,
                    pos: String::new(),
                    index,
                });
            }
        }
        found
    }

    fn word(&self, letters: &[char]) -> Option<(String, f64)> {
        match self.words.binary_search_by(|word| word.zh.chars().cmp(letters.iter().copied())) {
            Ok(at) => Some((self.words[at].pinyin.to_owned(), PROB_DICT)),
            Err(_) => counted(letters).map(|sound| (sound, PROB_RULE)),
        }
    }

    fn letter(&self, letter: char) -> Option<&'static str> {
        let at = self.letters.binary_search_by_key(&Some(letter), |at| letter_at(*at)).ok()?;
        DICT1_ENTRIES[usize::from(self.letters[at])].1.split(' ').next()
    }

    fn alone(&self, letters: &[char], at: usize) -> String {
        let before = || at.checked_sub(1).and_then(|at| self.letter(letters[at]));
        let sound = match letters[at] {
            '々' => Some(before().unwrap_or("tóng")),
            '了' if before().is_none() => Some("liǎo"),
            letter => self.letter(letter),
        };
        sound.map_or_else(|| letters[at].to_string(), toneless)
    }
}

#[cfg(test)]
mod tests {
    use pinyin_pro::{
        options::{PinyinOptions, PinyinOutput, ToneType, TypeMode, VMode},
        pinyin,
    };

    use super::*;

    fn whole_dictionary(text: &str) -> Vec<String> {
        let options = PinyinOptions { tone_type: ToneType::None, type_mode: TypeMode::Array, v: VMode::V, ..PinyinOptions::default() };
        match pinyin(text, options) {
            PinyinOutput::Arr(syllables) => syllables,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_word_decides_how_its_letters_are_read() {
        let readings = Readings::new();
        for (text, expected) in [
            ("音乐", "yin yue"), ("快乐", "kuai le"), ("银行", "yin hang"), ("行李", "xing li"), ("重庆", "chong qing"),
            ("长大", "zhang da"), ("女绿", "nv lv"), ("了", "liao"), ("好了", "hao le"), ("人々", "ren ren"), ("々", "tong"),
            ("十一行", "shi yi hang"), ("qq音乐 é", "q q yin yue   é"), ("", ""),
        ] {
            assert_eq!(readings.syllables(text).join(" "), expected, "{text}");
        }
    }

    #[test]
    fn every_letter_and_word_reads_as_the_whole_dictionary_reads_it() {
        let readings = Readings::new();
        let same = |text: &str| assert_eq!(readings.syllables(text), whole_dictionary(text), "{text}");
        let words = || readings.words.iter().map(|word| word.zh);
        for text in words() {
            same(text);
        }
        same(&words().collect::<String>());
        same(&words().rev().collect::<Vec<_>>().join("了"));
        same(&DICT1_ENTRIES.iter().map(|(letter, _)| *letter).collect::<String>());
        for (count, _) in COUNTS.iter().chain(NUMBERS) {
            same(count);
            for (unit, _) in NUMBER_WORD_MAP {
                same(&format!("{count}{unit}"));
                same(&format!("第{count}{unit}了一{unit}"));
            }
        }
        for text in ["", " ", "了", "a了", "了了", "々", "a々", "人々々", "说一说", "不是一个", "GitHub 通知", "Wi‑Fi 已连接，é ü 😀了"] {
            same(text);
        }
    }
}
