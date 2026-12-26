use clipboard_history::find::has;

#[test]
fn words_are_found_whatever_their_capitals() {
    let texts = ["Hello World", "HELLO", "复制 Café ÉCOLE", "Привет МИР", "ΟΔΟΣ οδός", "ǅ straße STRASSE", "", "aaab", "示例：Example 文字"];
    let words = ["hello", "world", "lo w", "é", "école", "мир", "привет", "οδος", "straße", "strasse", "aab", "例：ex", "文字", "x", "字b", ""];
    for text in texts {
        for word in words {
            assert_eq!(has(text, word), text.to_lowercase().contains(word), "{text} / {word}");
        }
    }
}
