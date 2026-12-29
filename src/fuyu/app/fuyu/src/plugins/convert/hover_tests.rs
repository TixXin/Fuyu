use fuyu_api::raw;
use serde_json::{Value, json};

use super::{Assets, ButtonStyle, HoverEntry, IconSource, Tone, hover, unpacked, view};
use crate::plugins::placed::decode;

fn converted(card: &view::Hover) -> HoverEntry {
    let assets = Assets { svg: &|_| None, picture: &|_| None };
    hover("@one/editor", "draft", card, None, assets)
}

fn from_both(rust: &view::Hover, node: &Value) -> [HoverEntry; 2] {
    [raw(rust).unwrap(), raw(node).unwrap()].map(|payload| {
        let card = decode::<view::Hover>(payload.get().as_bytes()).unwrap();
        converted(&card)
    })
}

#[test]
fn rust_and_node_keep_the_recipient_and_negation_on_the_right_button() {
    for (label, first, second) in [
        ("Send", "Send the selected draft to Alice?", "Send the selected draft to Bob?"),
        (
            "发送",
            "将本次选中的全部草稿和附件发给上海杂志社编辑部后，保留本地副本吗？",
            "将本次选中的全部草稿和附件发给上海杂志社编辑部后，不保留本地副本吗？",
        ),
    ] {
        let rust = view::Hover::new().with_title("Draft".into()).with_buttons(vec![
            view::button(label).on(1).confirm(first),
            view::button(label).on(2).confirm(second),
        ]);
        let node = json!({"title":"Draft","buttons":[
            {"label":label,"on":"1","confirm":first},
            {"label":label,"on":"2","confirm":second}
        ]});
        for card in from_both(&rust, &node) {
            let [a, b] = card.buttons.as_slice() else { panic!("expected two buttons") };
            assert_eq!((a.label.as_ref(), b.label.as_ref()), (label, label));
            assert_eq!((a.name.as_ref(), b.name.as_ref()), (label, label));
            assert_eq!((a.confirm.as_deref(), b.confirm.as_deref()), (Some(first), Some(second)));
            assert_eq!((a.action.as_str(), b.action.as_str()), ("1", "2"));
        }
    }
}

#[test]
fn changing_only_the_recipient_changes_the_entry_without_changing_the_action() {
    let entry = |recipient: &str| {
        let send = view::button("Send").on(1).confirm(format!("Send the selected draft to {recipient}?"));
        converted(&view::Hover::new().with_title("Draft".into()).with_buttons(vec![send]))
    };
    let before = entry("Alice");
    let after = entry("Bob");
    assert_eq!(before.key, after.key);
    assert_eq!(before.buttons[0].action, after.buttons[0].action);
    assert_ne!(before, after);
}

#[test]
fn cleaning_a_question_preserves_combining_marks_icons_and_button_state() {
    let question = " \tSave\u{200b} this\r\n draft\0to \u{202e}Cafe\u{301}  👩\u{200d}💻?\u{2069} ";
    let label = "Save the selected draft to the archive";
    let icon = view::Button::icon_only("save", "保存草稿").on(7).seals("draft-7")
        .danger().shortcut("Ctrl+S").with_delay_ms(100).confirm(question);
    let other = view::button(label).on(8).primary().busy(true).disabled(true).with_delay_ms(850).confirm("Save?");
    let rust = view::Hover::new().with_title("Draft".into()).with_buttons(vec![icon, other]);
    let node = json!({"title":"Draft","buttons":[
        {"icon":{"name":"save"},"name":"保存草稿","style":"ghost","on":"7","seal":"draft-7",
         "tone":"danger","shortcut":"Ctrl+S","delay_ms":100,"confirm":question},
        {"label":label,"on":"8","style":"primary","busy":true,"disabled":true,"delay_ms":850,"confirm":"Save?"}
    ]});
    for card in from_both(&rust, &node) {
        let [save, other] = card.buttons.as_slice() else { panic!("expected two buttons") };
        assert_eq!(save.confirm.as_deref(), Some("Save this draft to Cafe\u{301} 👩\u{200d}💻?"));
        assert_eq!(save.icon, Some(IconSource::Name("save".into())));
        assert!(save.label.is_empty() && !save.busy && !save.disabled);
        assert_eq!((save.name.as_ref(), save.shortcut.as_ref()), ("保存草稿", "Ctrl+S"));
        assert_eq!((save.style, save.tone, save.delay_ms), (ButtonStyle::Ghost, Tone::Danger, 500));
        assert_eq!(unpacked(save.action.clone()), (view::Action::of(&7), "draft-7".to_owned()));
        assert_eq!(other.label.as_ref(), "Save the selected draft…");
        assert_eq!(other.name.as_ref(), label);
        assert_eq!(other.confirm.as_deref(), Some("Save?"));
        assert!(other.busy && other.disabled);
        assert_eq!((other.action.as_str(), other.style, other.delay_ms), ("8", ButtonStyle::Primary, 850));
    }
}

#[test]
fn only_an_absent_or_empty_question_skips_confirmation() {
    for blank in [" \t\r\n ", "\0\u{200b}\u{200c}\u{200d}\u{2066}\u{fe0f}\u{feff}"] {
        let plain = view::button("Later").on(1);
        let guarded = view::Button::icon_only("save", "\u{200b}").on(2).seals("draft-2").confirm(blank);
        let rust = view::Hover::new().with_body("Private".into()).with_buttons(vec![plain, guarded]);
        let node = json!({"title":"","body":"Private","buttons":[
            {"label":"Later","on":"1","confirm":""},
            {"icon":{"name":"save"},"name":"\u{200b}","style":"ghost","on":"2","seal":"draft-2","confirm":blank}
        ]});
        for card in from_both(&rust, &node) {
            let [plain, guarded] = card.buttons.as_slice() else { panic!("expected two buttons") };
            assert_eq!(plain.confirm, None);
            assert_eq!(guarded.confirm.as_deref(), Some(""));
            assert!(guarded.name.is_empty() && guarded.label.is_empty());
        }
    }
}

#[test]
fn the_view_byte_limit_bounds_questions_without_turning_confirmation_off() {
    let mut card = view::Hover::new().with_buttons(vec![view::button("Save").on(1).confirm("?")]);
    let room = view::BYTE_LIMIT - raw(&card).unwrap().get().len();
    card.buttons[0].confirm = format!("{}?", "x".repeat(room));
    let payload = raw(&card).unwrap();
    let decoded = decode::<view::Hover>(payload.get().as_bytes()).unwrap();
    assert_eq!(converted(&decoded).buttons[0].confirm.as_deref(), Some(card.buttons[0].confirm.as_str()));

    card.buttons[0].confirm = "字".repeat(view::BYTE_LIMIT / "字".len() + 1);
    let payload = raw(&card).unwrap();
    assert!(decode::<view::Hover>(payload.get().as_bytes()).is_err());
    assert_eq!(converted(&card).buttons[0].confirm.as_deref(), Some(""));
}
