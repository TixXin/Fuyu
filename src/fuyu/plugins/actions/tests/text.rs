mod support;

use actions::Actions;
use fuyu_plugin::Plugin;
use fuyu_plugin::fake::assert_texts;
use support::{Desk, ID, action, page};

#[test]
fn both_languages_have_the_same_keys() {
    assert_texts(Actions::TEXT);
}

#[test]
fn every_kind_of_step_has_its_sentence_and_no_key_shows_through() {
    let steps = r#""accepts":{"input":"text"},"steps":[
        {"type":"copy","text":"{{input}}"},{"type":"paste","text":"a"},{"type":"paste","text":"a","enter":true},
        {"type":"openUrl","url":"mailto:a@example.com"},{"type":"openUrl","url":"https://a.example/?q={{input|url}}"},{"type":"openUrl","url":"https://b.example/"},
        {"type":"todo","title":"a"},{"type":"note","append":"a"},
        {"type":"http","method":"POST","url":"https://c.example/","body":"{{input}}","headers":{"X-Key":"{{secret.k}}"}},{"type":"http","method":"GET","url":"https://d.example/"},
        {"type":"ai","task":"polish","text":"{{input}}"},{"type":"ai","task":"polish","text":"a"},
        {"type":"command","plugin":"todos","command":"open"},{"type":"run","program":"git","args":["a b"],"cwd":"~"}]"#;
    let mut desk = Desk::new();
    desk.import(&action(ID, steps));
    let texts = desk.fake.texts(&page());
    for key in ["does.", "risk.", "why.", "detail.", "schedule.", "list.", "unsupported.", "refused."] {
        assert!(!texts.iter().any(|text| text.starts_with(key)), "{key} shows through: {texts:?}");
    }
    assert!(texts.iter().any(|text| text == "会在你的电脑上运行：git \"a b\"  (~)"), "{texts:?}");
    assert!(texts.iter().any(|text| text == "会把你存的密钥「k」发给 c.example"), "{texts:?}");
}
