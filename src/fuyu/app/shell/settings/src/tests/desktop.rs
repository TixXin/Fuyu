use std::sync::Arc;

use app_kit::{
    Lang, Spec, Theme,
    form::{Field, Value},
    install,
};
use app_shell_core::desktop::{frame::Frame, ground::Home, settings::Saved};
use gpui::{Role, TestAppContext, px, size};

use super::{
    lock,
    source::{Said, Told, facts, offer},
    window::{press, wait},
};
use crate::{
    Facts, SettingsWindow, Target,
    desktop::{sections, store},
    pages::DESKTOP,
};

fn fields(now: &Saved, lang: Lang) -> Vec<Field> {
    let offers = [offer("tea#card"), offer("tea#pot")];
    let all = sections(now, &offers, 0, lang).into_iter();
    all.flat_map(|section| section.fields).collect()
}

#[test]
fn a_widget_is_put_on_the_desktop_without_a_place_and_taken_off_with_all_its_cards() {
    let mut now = Saved::default();
    assert!(!fields(&now, Lang::En).iter().any(Field::changed));
    for lang in [Lang::Zh, Lang::En] {
        let plain = |text: &str| text.is_ascii() == (lang == Lang::En) || text.is_empty();
        let rows = fields(&now, lang);
        assert!(rows.iter().take(2).all(|row| plain(&row.title) && plain(&row.help)));
    }
    for key in ["desktop/on", "desktop/locked", "desktop/card/tea#card"] {
        assert!(store(&mut now, key, &Value::Flag(true)), "{key}");
    }
    assert!(now.settings.on && now.settings.locked);
    assert!(now.cards.has("tea", "card") && !now.cards.items[0].frame.is_good());
    assert!(store(&mut now, "desktop/card/tea#card", &Value::Flag(true)));
    assert_eq!(now.cards.items.len(), 1);
    now.cards.add("tea", "card", Home::default(), Frame::default());
    now.cards.add("tea", "pot", Home::default(), Frame::default());
    assert!(store(&mut now, "desktop/card/tea#card", &Value::Flag(false)));
    assert_eq!(now.cards.items.len(), 1);
    while now.cards.add("many", "card", Home::default(), Frame::default()).is_some() {}
    assert!(!store(&mut now, "desktop/card/tea#card", &Value::Flag(true)));
    let rows = fields(&now, Lang::En);
    assert!(!rows[2].blocked.is_empty() && rows[3].blocked.is_empty());
    for (key, bad) in [
        ("desktop/other", Value::Flag(true)),
        ("desktop/on", Value::Text("yes".into())),
        ("tray/on", Value::Flag(true)),
    ] {
        assert!(!store(&mut now, key, &bad), "{key}");
    }
}

#[test]
fn the_page_says_how_many_old_cards_wait() {
    let hint = |count, lang| sections(&Saved::default(), &[], count, lang)[0].hint.clone();
    assert!(hint(0, Lang::Zh).is_empty() && hint(0, Lang::En).is_empty());
    assert!(hint(3, Lang::Zh).contains('3') && hint(3, Lang::En).starts_with("3 old widgets"));
    assert!(hint(1, Lang::En).is_ascii());
}

#[gpui::test]
fn a_switch_on_the_page_keeps_where_a_card_was_dragged_meanwhile(cx: &mut TestAppContext) {
    let told = Arc::new(Told::default());
    *lock(&told.facts) = Facts {
        widgets: vec![offer("tea#card"), offer("tea#pot")],
        ..facts()
    };
    let spec = Spec {
        lang: Lang::En,
        ..Spec::default()
    };
    cx.update(|cx| install(Theme::new(&spec), cx));
    let given = Arc::clone(&told);
    let (_, cx) = cx.add_window_view(|window, cx| {
        SettingsWindow::new(given, Target::Page(DESKTOP), window, cx)
    });
    cx.simulate_resize(size(px(980.0), px(900.0)));
    cx.simulate_accessibility_activation();
    wait(cx);
    press(cx, Role::Switch, "Show widgets on the desktop");
    let place = Frame { left: 40.0, top: 56.0, width: 208.0, height: 144.0 };
    let pot = lock(&told.desktop).cards.add("tea", "pot", Home::default(), place);
    press(cx, Role::Switch, "tea#card");
    let kept = lock(&told.desktop).clone();
    assert!(kept.settings.on && kept.cards.has("tea", "card"));
    let pot = kept.cards.get(&pot.expect("added")).expect("still there");
    assert_eq!(pot.frame, place);
    assert_eq!(told.take().last(), Some(&Said::Desktop(kept.clone())));
}
