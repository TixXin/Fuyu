use app_kernel::Preferences;
use app_kit::{
    Lang,
    form::{Control, Field, Section, Value},
};
use app_shell_core::{
    pages::layout::Dock,
    settings::IslandSettings,
    wing::{Opens, WingEdge, WingSettings},
};

use super::{source::{facts, offer}, words};
use crate::{
    Desk, Facts, Source, island,
    wings::{PLACES, offered, sections, store},
};

fn keys(now: &WingSettings) -> Vec<String> {
    let made = sections(now, Lang::En).into_iter();
    made.flat_map(|section| section.fields)
        .map(|field| field.key.to_string())
        .collect()
}

#[test]
fn both_sides_are_off_and_only_the_switches_show_until_one_is_on() {
    let mut now = WingSettings::default();
    assert_eq!(
        keys(&now),
        [
            "wings/left.on",
            "wings/right.on",
            "wings/hides_in_fullscreen"
        ]
    );
    assert!(store(&mut now, "wings/right.on", &Value::Flag(true)));
    let shown = keys(&now);
    assert!(shown.contains(&"wings/hover_delay_ms".to_owned()));
    assert!(store(&mut now, "wings/opens", &Value::Text("click".into())));
    assert_eq!(now.opens, Opens::Click);
    assert!(!keys(&now).contains(&"wings/hover_delay_ms".to_owned()));
    assert!(!store(&mut now, "wings/right.along", &Value::Number(0.2)));
}

#[test]
fn every_row_says_something_in_both_languages_and_starts_unchanged() {
    let now = WingSettings {
        right: app_shell_core::wing::Side {
            on: true,
            ..WingSettings::default().right
        },
        ..WingSettings::default()
    };
    let fields = |lang| -> Vec<Field> {
        let made = sections(&now, lang).into_iter();
        made.flat_map(|section| section.fields).collect()
    };
    for field in fields(Lang::Zh) {
        assert!(!field.title.is_ascii(), "{}", field.key);
    }
    let english = fields(Lang::En);
    assert!(english.iter().all(|field| field.title.is_ascii()));
    let changed: Vec<_> = english.iter().filter(|field| field.changed()).collect();
    assert_eq!(changed.len(), 1);
    assert_eq!(changed[0].key, "wings/right.on");
}

#[test]
fn a_page_can_be_sent_to_a_side_and_back() {
    let facts = Facts {
        pages: vec![offer("one#main")],
        ..facts()
    };
    let mut now = IslandSettings::default();
    let field = &PLACES[0].fields(&now, &facts, Lang::En)[0];
    assert!(!field.changed());
    let to = |now: &mut IslandSettings, side: &'static str| {
        assert!(island::store(
            now,
            &facts,
            &field.key,
            &Value::Text(side.into())
        ));
    };
    to(&mut now, "right");
    assert_eq!(now.layout.docks.get("one#main"), Some(&Dock::Right));
    assert!(PLACES[0].fields(&now, &facts, Lang::En)[0].changed());
    to(&mut now, "top");
    assert!(now.layout.docks.is_empty());
}

#[test]
fn only_sides_that_are_on_or_in_use_are_offered() {
    let facts = Facts { pages: vec![offer("one#main"), offer("two#main")], ..facts() };
    let mut island = IslandSettings::default();
    island.layout.docks.insert("two#main".into(), Dock::Left);
    let mut now = WingSettings::default();
    now.right.on = true;
    let fields = PLACES[0].fields(&island, &facts, Lang::En);
    let section = offered(Section { fields, ..Section::default() }, &now);
    let sides = |at: usize| match &section.fields[at].control {
        Control::Choice { options, .. } => options.iter().map(|side| side.id.to_string()).collect::<Vec<_>>(),
        _ => panic!(),
    };
    assert_eq!(sides(0), ["top", "right"]);
    assert_eq!(sides(1), ["top", "left", "right"]);
}

#[test]
fn a_page_goes_by_its_plugin_unless_the_plugin_has_more() {
    let page = |key: &str, title: &str, from: &str| crate::Offer { key: key.into(), title: words("", title), from: words("", from) };
    let facts = Facts { pages: vec![page("a#main", "Notes", "Daily notes"), page("b#one", "One", "Two pages"), page("b#two", "Two", "Two pages")], ..facts() };
    let names: Vec<_> = facts.pages.iter().map(|page| facts.page_name(page, Lang::En).to_string()).collect();
    assert_eq!(names, ["Daily notes", "Two pages · One", "Two pages · Two"]);
}

#[test]
fn saving_a_setting_does_not_undo_a_drag_made_meanwhile() {
    let folder = std::env::temp_dir().join(format!("fuyu-wings-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let (kept, _) = Preferences::open(folder.join("settings.json"));
    let desk = Desk::new(kept.clone());
    let (mut open, _) = desk.wings();
    open.right.on = true;
    desk.set_wings(&open).unwrap();
    let (mut dragged, _) = desk.wings();
    dragged.side_mut(WingEdge::Right).along = 0.3;
    kept.set("wings", &dragged).unwrap();
    open.radius = 8.0;
    desk.set_wings(&open).unwrap();
    let (now, _) = desk.wings();
    assert_eq!(
        (now.right.along, now.right.on, now.radius),
        (0.3, true, 8.0)
    );
    std::fs::remove_dir_all(folder).unwrap();
}
