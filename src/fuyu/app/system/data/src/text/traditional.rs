use hanconv::{TextDictionary, Trie};

use super::simplify::is_kana;

pub(super) struct Traditionalizer(Trie<&'static str>);

impl Traditionalizer {
    pub(super) fn new() -> Self {
        Self(
            TextDictionary::STPhrases
                .iter()
                .chain(TextDictionary::STCharacters.iter())
                .collect(),
        )
    }

    pub(super) fn convert(&self, text: &str) -> String {
        text.split_inclusive('\n')
            .map(|line| self.line(line))
            .collect()
    }

    fn line(&self, line: &str) -> String {
        if line.chars().any(is_kana) {
            return line.to_owned();
        }
        self.0.convert(line)
    }
}

#[cfg(test)]
mod tests {
    use std::{
        sync::Arc,
        task::{Context, Waker},
    };

    use app_system_base::oneshot::wait;
    use fuyu_system_base::{Caller, Contract, Failure};
    use fuyu_system_data::text::{MAX_CHARS, MAX_TEXTS, Text, TextV1, Texts};

    use super::*;
    use crate::text::{TextService, to_traditional_all};

    fn traditional(text: &str) -> String {
        Traditionalizer::new().convert(text)
    }

    #[test]
    fn simplified_characters_are_converted_by_phrase() {
        assert_eq!(traditional("头发白了才发现，了解"), "頭髮白了才發現，瞭解");
        assert_eq!(traditional("干净的杯子，干杯，干活"), "乾淨的杯子，乾杯，幹活");
        assert_eq!(
            traditional("皇后的后面是面条和里面的一公里"),
            "皇后的後面是麪條和裏面的一公里"
        );
        assert_eq!(
            traditional("手表表演，一只小狗只有两分钟"),
            "手錶表演，一隻小狗只有兩分鐘"
        );
        assert_eq!(traditional("后台台风，风云放松松树"), "後臺颱風，風雲放鬆松樹");
        assert_eq!(
            traditional("复杂复习，恢复重复，历史日历"),
            "複雜複習，恢復重複，歷史日曆"
        );
        assert_eq!(
            traditional("计划划算，关系联系系统，钟表钟爱"),
            "計劃划算，關係聯繫系統，鐘錶鍾愛"
        );
    }

    #[test]
    fn mixed_and_traditional_text_keeps_what_needs_no_change() {
        assert_eq!(traditional("Hello 简体 2024！"), "Hello 簡體 2024！");
        let already = "已經是繁體字，頭髮、乾淨、乾隆";
        assert_eq!(traditional(already), already);
        assert_eq!(traditional("Yesterday 🎵 𠮷"), "Yesterday 🎵 𠮷");
        assert_eq!(traditional(""), "");
    }

    #[test]
    fn a_line_with_kana_is_japanese_and_stays() {
        assert_eq!(
            traditional("東京の会社で元気よく学ぶ\n爱情故事\r\n麦克风"),
            "東京の会社で元気よく学ぶ\n愛情故事\r\n麥克風"
        );
    }

    #[test]
    fn no_entry_of_the_tables_changes_how_many_characters_there_are() {
        for (from, to) in TextDictionary::STPhrases
            .iter()
            .chain(TextDictionary::STCharacters.iter())
        {
            assert_eq!(from.chars().count(), to.chars().count(), "{from} {to}");
        }
    }

    #[test]
    fn service_handles_batch_limits_unsupported_provider_and_mid_call_drop() {
        let client = TextV1::proxy(TextV1::serve(Arc::new(TextService)));
        let batch = Texts::new(vec!["头发".into(), "发现".into(), String::new()]);
        let out = wait(client.to_traditional(Caller::of(&Arc::from("@a/test")), batch)).unwrap();
        assert_eq!(out, ["頭髮", "發現", ""]);

        assert_eq!(to_traditional_all(&[]).unwrap(), Vec::<String>::new());
        let too_many = Texts::new(vec![String::new(); MAX_TEXTS + 1]);
        let refused = wait(client.to_traditional(Caller::default(), too_many)).unwrap_err();
        assert!(refused.is(Failure::BAD_PARAMS));

        let long = "发".repeat(MAX_CHARS + 10);
        let whole = to_traditional_all(&[long]).unwrap();
        assert_eq!(whole, ["發".repeat(MAX_CHARS + 10)]);

        struct Previous;
        impl Text for Previous {}
        let older = TextV1::proxy(TextV1::serve(Arc::new(Previous)));
        let unsupported = wait(older.to_traditional(Caller::default(), Texts::new(vec!["头发".into()])))
            .unwrap_err();
        assert!(unsupported.is(Failure::UNSUPPORTED));

        let mut context = Context::from_waker(Waker::noop());
        let mut inflight = client.to_traditional(
            Caller::of(&Arc::from("@a/test")),
            Texts::new(vec!["头发白了才发现".into(); 16]),
        );
        let _ = inflight.as_mut().poll(&mut context);
        drop(inflight);
        let after = wait(client.to_traditional(
            Caller::of(&Arc::from("@a/test")),
            Texts::new(vec!["干净".into()]),
        ))
        .unwrap();
        assert_eq!(after, ["乾淨"]);
    }
}
