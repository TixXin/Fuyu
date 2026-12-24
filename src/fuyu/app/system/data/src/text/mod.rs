mod service;

use app_system_base::{Error, Result};
use fuyu_system_data::text::{MAX_CHARS, MAX_TEXTS, Spelling};
use pinyin::ToPinyin;

pub use service::TextService;

pub fn spell_all(texts: &[String]) -> Result<Vec<Spelling>> {
    if texts.len() > MAX_TEXTS {
        return Err(Error::invalid(format!(
            "one call spells at most {MAX_TEXTS} texts"
        )));
    }
    Ok(texts.iter().map(|text| spell(text)).collect())
}

fn spell(text: &str) -> Spelling {
    let mut spelling = Spelling::default();
    let read = text.chars().take(MAX_CHARS);
    for syllable in read.filter_map(|one| one.to_pinyin()) {
        let mut letters = syllable.plain().chars().map(plain_letter);
        let Some(first) = letters.next() else {
            continue;
        };
        spelling.initials.push(first);
        spelling.full.push(first);
        spelling.full.extend(letters);
    }
    spelling
}

fn plain_letter(letter: char) -> char {
    match letter {
        'ü' => 'v',
        other => other.to_ascii_lowercase(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spelled(text: &str) -> (String, String) {
        let spelling = spell(text);
        (spelling.full, spelling.initials)
    }

    fn pair(full: &str, initials: &str) -> (String, String) {
        (full.to_owned(), initials.to_owned())
    }

    #[test]
    fn only_chinese_characters_are_spelled() {
        assert_eq!(spelled("中文剪贴板"), pair("zhongwenjiantieban", "zwjtb"));
        assert_eq!(spelled("Fuyu 浮屿 v2！"), pair("fuyu", "fy"));
        assert_eq!(spelled("hello, 123"), pair("", ""));
        assert_eq!(spelled("繁體"), pair("fanti", "ft"));
        assert_eq!(spelled("银行"), pair("yinxing", "yx"));
    }

    #[test]
    fn u_with_dots_is_typed_as_v() {
        assert_eq!(spelled("女绿"), pair("nvlv", "nl"));
    }

    #[test]
    fn a_batch_keeps_its_order_and_has_limits() {
        let texts = vec!["一".to_owned(), "x".to_owned(), "二".to_owned()];
        let found = spell_all(&texts).expect("spelled");
        let full: Vec<&str> = found.iter().map(|one| one.full.as_str()).collect();
        assert_eq!(full, ["yi", "", "er"]);
        assert!(spell_all(&vec![String::new(); MAX_TEXTS + 1]).is_err());
        let long = "啊".repeat(MAX_CHARS + 10);
        assert_eq!(spell(&long).initials.len(), MAX_CHARS);
    }
}
