use hanconv::{TextDictionary, Trie};

const ZHU: [&str; 19] = [
    "显著",
    "卓著",
    "昭著",
    "著名",
    "著称",
    "著作",
    "著述",
    "著者",
    "著录",
    "著书立说",
    "名著",
    "巨著",
    "原著",
    "译著",
    "专著",
    "论著",
    "遗著",
    "拙著",
    "土著",
];

pub(super) struct Simplifier(Trie<&'static str>);

impl Simplifier {
    pub(super) fn new() -> Self {
        Self(
            TextDictionary::TSPhrases
                .iter()
                .chain(TextDictionary::TSCharacters.iter())
                .collect(),
        )
    }

    pub(super) fn simplify(&self, text: &str) -> String {
        text.split_inclusive('\n')
            .map(|line| self.line(line))
            .collect()
    }

    fn line(&self, line: &str) -> String {
        if line.chars().any(is_kana) {
            return line.to_owned();
        }
        let converted: Vec<char> = self.0.convert(line).chars().collect();
        converted
            .iter()
            .enumerate()
            .map(|(at, &one)| match one {
                '妳' => '你',
                '著' if !reads_zhu(&converted, at) => '着',
                other => other,
            })
            .collect()
    }
}

pub(super) fn is_kana(one: char) -> bool {
    matches!(one, '\u{3041}'..='\u{309f}' | '\u{30a1}'..='\u{30fa}' | '\u{ff66}'..='\u{ff9d}')
}

fn reads_zhu(chars: &[char], at: usize) -> bool {
    ZHU.iter().any(|word| {
        word.chars()
            .position(|one| one == '著')
            .and_then(|offset| at.checked_sub(offset))
            .is_some_and(|start| {
                let mut rest = chars[start..].iter().copied();
                word.chars().all(|one| rest.next() == Some(one))
            })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn simplified(text: &str) -> String {
        Simplifier::new().simplify(text)
    }

    #[test]
    fn traditional_characters_are_read_by_the_word_they_stand_in() {
        assert_eq!(
            simplified("[00:31.50] 劃一根火柴 將慵倦的夜點亮"),
            "[00:31.50] 划一根火柴 将慵倦的夜点亮"
        );
        assert_eq!(simplified("乾淨的杯子，乾隆的年間"), "干净的杯子，乾隆的年间");
        assert_eq!(simplified("頭髮白了才發現，瞭解"), "头发白了才发现，了解");
        assert_eq!(simplified("餘生憑藉回憶，甚麼藉口"), "余生凭借回忆，甚么借口");
    }

    #[test]
    fn mixed_and_simplified_text_keeps_what_needs_no_change() {
        assert_eq!(simplified("Love 愛情 2024！(Live)"), "Love 爱情 2024！(Live)");
        let plain = "我们一起走过那条旧街道，乾坤 宫商角徵羽 钱锺书 后台里只发面松";
        assert_eq!(simplified(plain), plain);
        assert_eq!(simplified("Yesterday 🎵 𠮷"), "Yesterday 🎵 𠮷");
        assert_eq!(simplified(""), "");
    }

    #[test]
    fn the_particle_becomes_zhe_and_the_words_read_zhu_stay() {
        assert_eq!(
            simplified("聽著看著愛著，妳跟著我"),
            "听着看着爱着，你跟着我"
        );
        assert_eq!(simplified("睜大著眼，合著雙手"), "睁大着眼，合着双手");
        assert_eq!(
            simplified("顯著的著名專著，看著名畫"),
            "显著的著名专著，看著名画"
        );
        assert_eq!(simplified("著"), "着");
    }

    #[test]
    fn a_line_with_kana_is_japanese_and_stays() {
        assert_eq!(
            simplified("愛してる 図書館\n愛情故事\r\n麥可・傑克森ー"),
            "愛してる 図書館\n爱情故事\r\n麦可・杰克森ー"
        );
    }

    #[test]
    fn no_entry_of_the_tables_changes_how_many_characters_there_are() {
        for (from, to) in TextDictionary::TSPhrases
            .iter()
            .chain(TextDictionary::TSCharacters.iter())
        {
            assert_eq!(from.chars().count(), to.chars().count(), "{from} {to}");
        }
    }
}
