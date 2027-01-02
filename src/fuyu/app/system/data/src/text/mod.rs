mod html;
mod service;
mod simplify;
mod traditional;

use app_system_base::{Error, Result};
use fuyu_system_data::text::{MAX_CHARS, MAX_TEXTS, Spelling};
use pinyin_pro::{
    options::{PinyinOptions, PinyinOutput, ToneType, TypeMode, VMode},
    pinyin,
};

pub use service::TextService;
use simplify::Simplifier;
use traditional::Traditionalizer;

pub fn spell_all(texts: &[String]) -> Result<Vec<Spelling>> {
    within_a_batch(texts)?;
    Ok(texts.iter().map(|text| spell(text)).collect())
}

pub fn simplify_all(texts: &[String]) -> Result<Vec<String>> {
    within_a_batch(texts)?;
    let simplifier = Simplifier::new();
    Ok(texts.iter().map(|text| simplifier.simplify(text)).collect())
}

pub fn to_traditional_all(texts: &[String]) -> Result<Vec<String>> {
    within_a_batch(texts)?;
    if texts.is_empty() {
        return Ok(Vec::new());
    }
    let converter = Traditionalizer::new();
    Ok(texts.iter().map(|text| converter.convert(text)).collect())
}

pub fn read_toml(document: &str) -> Option<serde_json::Value> {
    toml::from_str(document.trim_start_matches('\u{feff}')).ok()
}

fn within_a_batch(texts: &[String]) -> Result<()> {
    if texts.len() > MAX_TEXTS {
        return Err(Error::invalid(format!(
            "one call takes at most {MAX_TEXTS} texts"
        )));
    }
    Ok(())
}

fn spell(text: &str) -> Spelling {
    let read: String = text.chars().take(MAX_CHARS).collect();
    let mut spelling = Spelling::default();
    let PinyinOutput::Arr(syllables) = pinyin(&read, as_typed()) else {
        return spelling;
    };
    for syllable in syllables {
        let Some(first) = syllable.chars().next() else {
            continue;
        };
        spelling.initials.push(first);
        spelling.full.push_str(&syllable);
    }
    spelling
}

fn as_typed() -> PinyinOptions {
    PinyinOptions {
        tone_type: ToneType::None,
        type_mode: TypeMode::Array,
        remove_non_zh: true,
        v: VMode::V,
        ..PinyinOptions::default()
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
        assert_eq!(spelled("银行"), pair("yinhang", "yh"));
    }

    #[test]
    fn a_word_decides_how_its_characters_are_read() {
        assert_eq!(spelled("音乐"), pair("yinyue", "yy"));
        assert_eq!(spelled("银行"), pair("yinhang", "yh"));
        assert_eq!(spelled("重庆"), pair("chongqing", "cq"));
        assert_eq!(spelled("长大"), pair("zhangda", "zd"));
        assert_eq!(spelled("了解"), pair("liaojie", "lj"));
        assert_eq!(spelled("目的"), pair("mudi", "md"));
        assert_eq!(spelled("行李"), pair("xingli", "xl"));
    }

    #[test]
    fn a_word_is_found_inside_a_sentence_and_the_same_characters_read_differently_outside_it() {
        assert_eq!(spelled("QQ音乐 v2"), pair("yinyue", "yy"));
        assert_eq!(spelled("快乐长度"), pair("kuailechangdu", "klcd"));
        assert_eq!(spelled("我的行李好重"), pair("wodexinglihaozhong", "wdxlhz"));
    }

    #[test]
    fn a_song_is_simplified_line_by_line_in_one_call() {
        let lines: Vec<String> = (0..MAX_TEXTS)
            .map(|at| match at % 4 {
                0 => format!("{at} 聽風"),
                1 => format!("{at} wind"),
                2 => String::new(),
                _ => format!("{at} 听风"),
            })
            .collect();
        let found = simplify_all(&lines).expect("simplified");
        assert_eq!(found.len(), lines.len());
        for (at, (line, plain)) in lines.iter().zip(&found).enumerate() {
            assert_eq!(*plain, line.replace('聽', "听").replace('風', "风"), "{at}");
            assert_eq!(plain.chars().count(), line.chars().count(), "{at}");
        }
        assert!(simplify_all(&vec![String::new(); MAX_TEXTS + 1]).is_err());
        let long = "聽".repeat(MAX_CHARS + 10);
        let whole = simplify_all(&[long]).expect("simplified");
        assert_eq!(whole, ["听".repeat(MAX_CHARS + 10)]);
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
