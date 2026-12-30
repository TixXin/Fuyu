mod tea;

use std::sync::Arc;

use app_kernel::PluginRecord;
use app_kit::{
    Lang, form::{Field, Value}};
use app_shell_core::desktop::{frame::Frame, ground::Home, settings::Saved};
use fuyu_api::PluginRuntime;
use gpui::{Role, TestAppContext, VisualTestContext, accesskit::Toggled};
use tea::{ID, with_tea};

use super::{
    lock,
    source::{Said, Told, offer},
    screen::{nodes, open_on, press, wait}};
use crate::{
    Source, Target, Word,
    desktop::{sections, store},
    pages::DESKTOP};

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
    let multi = fields(&now, Lang::En);
    let card_row = multi.iter().find(|field| field.key == "desktop/card/tea#card").unwrap();
    assert!(card_row.help.contains("2 copies"));
    assert!(multi.iter().any(|field| field.key == "desktop/remove/1"));
    assert!(multi.iter().any(|field| field.key == "desktop/remove/2"));
    let residual = sections(&now, &[], 0, Lang::En).pop().unwrap().fields;
    let first_click = residual.iter().find(|field| field.key == "desktop/click_through/1").unwrap();
    assert!(!first_click.blocked.is_empty());
    assert!(residual.iter().any(|field| field.key == "desktop/remove/1"));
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

fn turn_on(cx: &mut TestAppContext, source: Arc<dyn Source>) -> &mut VisualTestContext {
    let (_, cx) = open_on(cx, source, Target::Page(DESKTOP), 980.0);
    wait(cx);
    press(cx, Role::Switch, "Show widgets on the desktop");
    cx
}

const PLACE: Frame = Frame::new(40.0, 56.0, 208.0, 144.0);
const CARD: &str = "Tea · Card";

fn press_card(cx: &mut VisualTestContext, expected: Toggled) {
    press(cx, Role::Switch, CARD);
    let all = nodes(cx);
    let not_saved = Word::NotSaved.text(Lang::En);
    let refused = all.iter().any(|node| {
        node.role() == Role::Alert && node.label().is_some_and(|text| text.starts_with(not_saved))
    });
    assert_eq!(refused, expected == Toggled::False);
    let card = all.iter().find(|node| {
        node.role() == Role::Switch && node.label() == Some(CARD)
    });
    assert_eq!(card.expect("card switch").toggled(), Some(expected));
}

fn check_drag(cx: &mut TestAppContext, kind: PluginRuntime) {
    with_tea(kind, |desk, preferences, writes| {
        let states = desk.plugin_states().expect("plugin states");
        let Some(PluginRecord::Installed(owner)) = states.get(ID) else {
            panic!("没有安装 {ID}");
        };
        assert_eq!(owner.runtime, kind);
        for widget in ["card", "pot"] {
            assert_eq!(owner.declares_widget(widget), Some(true));
        }
        let cx = turn_on(cx, desk.clone());
        let mut on = Saved::default();
        on.settings.on = true;
        assert_eq!(desk.desktop(), (on.clone(), None));

        let mut moved = on.clone();
        let pot = moved.cards.add(ID, "pot", Home::default(), PLACE).expect("added");
        preferences.set("desktop", &moved).unwrap();
        press_card(cx, Toggled::True);

        let (kept, trouble) = desk.desktop();
        assert_eq!(trouble, None);
        assert!(kept.settings.on && kept.cards.has(ID, "card"));
        assert_eq!(kept.cards.items.len(), 2);
        let pot = kept.cards.get(&pot).expect("still there");
        assert_eq!(pot.plugin, ID);
        assert_eq!(pot.widget, "pot");
        assert_eq!(pot.frame, PLACE);
        assert_eq!(writes.try_iter().collect::<Vec<_>>(), [on, moved, kept]);
    });
}

#[gpui::test]
fn a_switch_on_the_page_keeps_where_a_card_was_dragged_meanwhile(cx: &mut TestAppContext) {
    check_drag(cx, PluginRuntime::Rust);
}

#[gpui::test]
fn a_node_widget_switch_also_keeps_the_concurrent_drag(cx: &mut TestAppContext) {
    check_drag(cx, PluginRuntime::Node);
}

#[gpui::test]
fn visible_widgets_without_provider_identity_cannot_overwrite_a_drag(cx: &mut TestAppContext) {
    with_tea(PluginRuntime::Rust, |desk, _, _| {
        let told = Arc::new(Told::default());
        *lock(&told.facts) = desk.facts();
        let cx = turn_on(cx, told.clone());
        let mut moved = Saved::default();
        moved.settings.on = true;
        assert_eq!(told.take(), [Said::Desktop(moved.clone())]);
        moved.cards.add(ID, "pot", Home::default(), PLACE).unwrap();
        *lock(&told.desktop) = moved.clone();
        press_card(cx, Toggled::False);
        assert_eq!(told.desktop(), (moved, None));
        assert!(told.take().is_empty());
    });
}
