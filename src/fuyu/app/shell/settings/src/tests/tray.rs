use std::sync::Arc;

use app_kit::{
    Lang, form::{Field, Value}};
use app_shell_core::tray::{TraySettings, TrayStyle};
use gpui::{Modifiers, Role, TestAppContext, point, px};

use super::{
    lock,
    source::{Said, Told, facts, offer},
    screen::{changes, has, nodes, open_on, press, wait},
    words};
use crate::{
    Offer, Target,
    pages::TRAY,
    tray::{sections, store}};

fn fields(now: &TraySettings, cards: &[Offer], lang: Lang) -> Vec<Field> {
    sections(now, cards, lang)
        .into_iter()
        .flat_map(|section| section.fields)
        .collect()
}

fn text(value: &str) -> Value {
    Value::Text(value.to_owned().into())
}

#[test]
fn tray_words_appear_in_both_languages() {
    let cards = [offer("first"), offer("second")];
    let now = TraySettings::default();
    for field in fields(&now, &cards, Lang::Zh) {
        assert!(!field.title.is_ascii(), "{}", field.key);
        assert!(
            field.help.is_empty() || !field.help.is_ascii(),
            "{}",
            field.key
        );
    }
    for field in fields(&now, &cards, Lang::En) {
        assert!(field.title.is_ascii(), "{}", field.key);
        assert!(field.help.is_ascii(), "{}", field.key);
    }
    let unnamed = Offer {
        title: words("", ""),
        from: words("泡茶", "Tea"),
        ..offer("tea")
    };
    assert_eq!(unnamed.name(Lang::Zh), "泡茶");
}

#[test]
fn tray_rows_follow_opening_order_cap_at_four_and_reset_cleanly() {
    let cards = ["a", "b", "c", "d", "e"].map(offer);
    let mut tray = TraySettings::default();
    assert!(!fields(&tray, &cards, Lang::En).iter().any(Field::changed));
    assert!(store(
        &mut tray,
        &cards,
        "tray/visible",
        &Value::Flag(false)
    ));
    assert!(store(&mut tray, &cards, "tray/style", &text("status")));
    for id in ["c", "a", "d", "b"] {
        assert!(store(
            &mut tray,
            &cards,
            &format!("tray/card/{id}"),
            &Value::Flag(true)
        ));
    }
    assert_eq!(
        tray,
        TraySettings {
            visible: false,
            style: TrayStyle::Status,
            cards: ["c", "a", "d", "b"].map(str::to_owned).to_vec(),
        }
    );
    assert!(!store(&mut tray, &cards, "tray/card/e", &Value::Flag(true)));
    let fifth = fields(&tray, &cards, Lang::En)
        .into_iter()
        .find(|field| field.key == "tray/card/e")
        .expect("fifth card");
    assert!(!fifth.blocked.is_empty());

    assert!(store(&mut tray, &cards, "tray/card/a", &Value::Flag(false)));
    assert_eq!(tray.cards, ["c", "d", "b"]);
    assert!(store(&mut tray, &cards, "tray/card/e", &Value::Flag(true)));
    assert_eq!(tray.cards, ["c", "d", "b", "e"]);

    for (key, bad) in [
        ("tray/style", text("loud")),
        ("tray/visible", text("yes")),
        ("tray/card/nope", Value::Flag(true)),
        ("tray/other", Value::Flag(true)),
        ("look/visible", Value::Flag(false)),
    ] {
        assert!(!store(&mut tray, &cards, key, &bad), "{key}");
    }

    for field in fields(&TraySettings::default(), &cards, Lang::En) {
        let usual = field.control.value().expect("a value");
        assert!(store(&mut tray, &cards, &field.key, &usual));
    }
    assert_eq!(tray, TraySettings::default());
}

#[gpui::test]
fn tray_settings_can_be_found_and_changed_in_the_window(cx: &mut TestAppContext) {
    let told = Arc::new(Told::default());
    *lock(&told.facts) = facts();
    *lock(&told.tray_cards) = vec![offer("first"), offer("second")];
    let (shown, cx) = open_on(cx, Arc::clone(&told) as Arc<dyn crate::Source>, Target::Overview, 980.0);

    cx.simulate_keystrokes("secondary-f");
    cx.simulate_input("卡片样式");
    wait(cx);
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
    assert_eq!(shown.read_with(cx, |shown, _| shown.shown_page()), TRAY);

    press(cx, Role::RadioButton, "Compact");
    press(cx, Role::Switch, "second");
    press(cx, Role::Switch, "first");
    let expected = TraySettings {
        visible: true,
        style: TrayStyle::Compact,
        cards: vec!["second".into(), "first".into()],
    };
    assert_eq!(told.take().last(), Some(&Said::Tray(expected.clone())));
    assert_eq!(*lock(&told.tray), expected);

    let icon_switch = nodes(cx)
        .into_iter()
        .find(|node| {
            node.role() == Role::Switch
                && node
                    .label()
                    .is_some_and(|label| label.starts_with("Show icon in the "))
        })
        .expect("icon switch");
    let bounds = icon_switch.bounds().expect("drawn");
    let scale = cx.update(|window, _| f64::from(window.scale_factor()));
    cx.simulate_click(
        point(
            px(((bounds.x0 + bounds.x1) / 2.0 / scale) as f32),
            px(((bounds.y0 + bounds.y1) / 2.0 / scale) as f32),
        ),
        Modifiers::default(),
    );
    cx.run_until_parked();
    assert!(!lock(&told.tray).visible);
    assert!(!sections(&lock(&told.tray), &[offer("first")], Lang::Zh)[0].hint.is_empty());
    assert!(!sections(&lock(&told.tray), &[offer("first")], Lang::En)[0].hint.is_empty());

    changes(cx);
    assert!(has(cx, "first"));
    assert!(has(cx, "second"));
}
