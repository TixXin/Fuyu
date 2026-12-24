use app_kernel::Allowed;
use app_kit::{
    Lang,
    form::{Control, Value},
};
use fuyu_api::SettingKind;
use serde_json::json;

use super::{entry, sample, setting};
use crate::{
    PAGE, Word, page_entry,
    permit::{self, Kind, Press},
    spec,
};

#[test]
fn every_word_is_there_in_both_languages() {
    for word in Word::ALL {
        assert!(!word.text(Lang::Zh).is_ascii(), "{word:?}");
        assert!(word.text(Lang::En).is_ascii(), "{word:?}");
    }
}

#[test]
fn the_page_goes_last_on_the_island() {
    let entry = page_entry(Lang::En);
    assert_eq!(entry.key, PAGE);
    assert_eq!(entry.title, "Plugin settings");
    assert_eq!(entry.rank, Some(i32::MAX));
}

#[test]
fn every_plugin_gets_a_section_and_the_asked_one_comes_first() {
    let entries = sample();
    let titles = |first| {
        spec::form(&entries, first, Lang::En)
            .sections
            .iter()
            .map(|section| section.title.to_string())
            .collect::<Vec<_>>()
    };
    assert_eq!(titles(None), ["first", "second"]);
    assert_eq!(titles(Some("second")), ["second", "first"]);
    assert_eq!(titles(Some("gone")), ["first", "second"]);
    assert_eq!(
        spec::form(&entries, None, Lang::Zh).sections[0].title,
        "中first"
    );
}

#[test]
fn a_number_choice_is_stored_as_a_number() {
    let entries = sample();
    let count = &entries[1].settings[0];
    let made = spec::form(&entries, None, Lang::En);
    let field = &made.sections[1].fields[0];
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
    let made = spec::form(&[entry("p", vec![secret])], None, Lang::En);
    let field = &made.sections[0].fields[0];
    assert!(matches!(field.control, Control::Status { .. }));
    assert_eq!(field.control.value(), None);
    assert_eq!(field.default, None);
}

#[test]
fn a_setting_for_another_system_is_left_out() {
    let mut other = setting("only", SettingKind::Toggle, json!(false));
    other.systems = vec!["plan9".into()];
    let made = spec::form(&[entry("p", vec![other])], None, Lang::En);
    assert!(made.sections.is_empty());
}

#[test]
fn a_plugin_that_asks_for_more_comes_up_even_without_settings() {
    let mut entries = sample();
    let mut quiet = entry("third", Vec::new());
    quiet.asks = Allowed {
        hosts: ["*".to_owned()].into(),
        folders: ["~/My Notes".to_owned()].into(),
        ..Allowed::default()
    };
    entries.push(quiet);
    let made = spec::form(&entries, None, Lang::En);
    assert_eq!(made.sections[0].title, "third");
    assert!(!made.sections[0].hint.is_empty());
    let titles: Vec<String> = made.sections[0]
        .fields
        .iter()
        .map(|field| field.title.to_string())
        .collect();
    assert_eq!(
        titles,
        [
            "Reach any public website",
            "Read and write the folder ~/My Notes",
            "The new access above",
        ]
    );
    assert_eq!(made.sections[0].fields[2].key, "allow third");
}

#[test]
fn what_can_be_taken_back_is_named_one_by_one() {
    let allowed = Allowed {
        folders: ["~/My Notes".to_owned()].into(),
        local_network: true,
        ..Allowed::default()
    };
    let keys: Vec<String> = permit::given("p", &allowed, Lang::En)
        .iter()
        .map(|field| field.key.to_string())
        .collect();
    assert_eq!(keys, ["forbid p local ", "forbid p folder ~/My Notes"]);
    let folder = Allowed {
        folders: ["~/My Notes".to_owned()].into(),
        ..Allowed::default()
    };
    assert_eq!(
        permit::pressed(&keys[1]),
        Some(Press::Forbid("p".into(), folder))
    );
    assert_eq!(permit::pressed("p sound"), None);
    assert_eq!(
        permit::what(Kind::Host, "a\u{202E}b\n", Lang::En),
        "Reach a\u{FFFD}b\u{FFFD}"
    );
}
