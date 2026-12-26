use app_kit::{
    Lang,
    form::{Control, Value},
};
use fuyu_api::SettingKind;
use serde_json::json;

use super::{entry, hanging, sample, setting};
use crate::{Word, spec};

#[test]
fn every_word_is_there_in_both_languages() {
    for word in Word::ALL {
        assert!(!word.text(Lang::Zh).is_ascii(), "{word:?}");
        assert!(word.text(Lang::En).is_ascii(), "{word:?}");
    }
}

#[test]
fn a_plugin_with_nothing_to_set_is_left_out() {
    let mut entries = sample();
    entries.push(entry("bare", Vec::new()));
    let made = spec::sections(&entries, Lang::Zh);
    let named: Vec<_> = made
        .iter()
        .map(|(id, section)| (id.as_str(), section.title.as_ref()))
        .collect();
    assert_eq!(named, [("first", "中first"), ("second", "中second")]);
}

#[test]
fn a_number_choice_is_stored_as_a_number() {
    let entries = sample();
    let count = &entries[1].settings[0];
    let made = spec::sections(&entries, Lang::En);
    let field = &made[1].1.fields[0];
    assert_eq!(field.control.value(), Some(Value::Text("10".into())));
    assert_eq!(field.default, Some(Value::Text("10".into())));
    assert_eq!(
        spec::stored(count, &Value::Text("20".into())),
        Some(json!(20))
    );
    assert_eq!(spec::stored(count, &Value::Text("30".into())), None);
}

#[test]
fn whole_numbers_stay_whole_and_lists_stay_lists() {
    let number = setting("n", SettingKind::Number, json!(1));
    assert_eq!(spec::stored(&number, &Value::Number(5.0)), Some(json!(5)));
    assert_eq!(spec::stored(&number, &Value::Number(0.5)), Some(json!(0.5)));
    assert_eq!(spec::stored(&number, &Value::Number(f64::NAN)), None);
    assert!(spec::same(&json!(5), &json!(5.0)));
    let list = setting("repos", SettingKind::List, json!([]));
    assert_eq!(
        spec::stored(&list, &Value::Many(vec!["a".into()])),
        Some(json!(["a"]))
    );
}

#[test]
fn a_password_is_never_put_on_the_screen() {
    let secret = setting("token", SettingKind::Password, json!("hunter2"));
    let made = spec::sections(&[entry("p", vec![secret])], Lang::En);
    let field = &made[0].1.fields[0];
    assert!(matches!(field.control, Control::Status { .. }));
    assert_eq!(field.control.value(), None);
    assert_eq!(field.default, None);
}

#[test]
fn a_setting_for_another_system_is_left_out() {
    let mut other = setting("only", SettingKind::Toggle, json!(false));
    other.systems = vec!["plan9".into()];
    let made = spec::sections(&[entry("p", vec![other])], Lang::En);
    assert!(made.is_empty());
}

#[test]
fn a_setting_that_is_not_ready_is_not_shown() {
    let mut early = setting("early", SettingKind::Toggle, json!(true));
    early.extra.insert("hidden".into(), json!(true));
    assert!(spec::sections(&[entry("p", vec![early])], Lang::En).is_empty());
}

#[test]
fn a_setting_is_there_only_while_the_one_it_hangs_on_says_so() {
    let titles = |entry: &crate::Entry| {
        let made = spec::sections(std::slice::from_ref(entry), Lang::En);
        let fields = made.iter().flat_map(|(_, section)| &section.fields);
        fields
            .map(|field| field.title.to_string())
            .collect::<Vec<_>>()
    };
    let mut entry = hanging();
    assert_eq!(titles(&entry), ["sound", "volume", "note"]);
    entry.values.insert("sound".into(), json!(false));
    assert_eq!(titles(&entry), ["sound", "note"]);
    entry.values.remove("sound");
    assert_eq!(titles(&entry), ["sound", "volume", "note"]);
}
