use super::{Frame, frame};
use crate::{
    board::layout::Setting,
    desktop::{
        MOST, cards::Cards, edit::merge, ground::Home, settings::{DesktopSettings, Saved},
    },
};

#[test]
fn cards_come_back_from_the_file_as_they_were() {
    let mut cards = Cards::default();
    let home = Home {
        id: "main".into(),
        key: "0,0:1x1".into(),
    };
    cards.add("p", "w", home, frame(16.0, 32.0, 208.0, 144.0));
    let text = serde_json::to_string(&cards).unwrap();
    assert_eq!(
        serde_json::from_str::<Cards>(&text).unwrap().cleaned(),
        cards
    );
}

#[test]
fn broken_cards_are_left_out_and_every_card_has_its_own_number() {
    let text = r#"{"items":[
        {"id":"3","plugin":"p","widget":"w","left":16,"top":16,"width":208,"height":144},
        {"id":"3","plugin":"p","widget":"w","left":300,"top":16,"width":20,"height":9000},
        {"id":"4","plugin":"","widget":"w","left":0,"top":0,"width":208,"height":144},
        {"id":"5","plugin":"p","widget":"w","left":0,"top":0,"width":0,"height":144},
        {"plugin":"p"}, 7]}"#;
    let cards = serde_json::from_str::<Cards>(text).unwrap().cleaned();
    let ids: Vec<_> = cards.items.iter().map(|card| card.id.as_str()).collect();
    assert_eq!(ids, ["3", "6", "5"]);
    assert_eq!(cards.items[2].frame, Frame::default());
    assert_eq!(
        (cards.items[1].frame.width, cards.items[1].frame.height),
        (128.0, 720.0)
    );
}

#[test]
fn there_is_a_most() {
    let mut cards = Cards::default();
    let spot = frame(16.0, 16.0, 208.0, 144.0);
    for _ in 0..MOST {
        assert!(cards.add("p", "w", Home::default(), spot).is_some());
    }
    assert!(cards.is_full() && cards.add("p", "w", Home::default(), spot).is_none());
    assert!(cards.remove("1").is_some() && cards.remove("1").is_none());
    assert!(cards.put("2", Home::default(), spot.at(32.0, 16.0)));
    assert!(!cards.put("2", Home::default(), spot.at(32.0, 16.0)));
}

#[test]
fn the_desktop_is_empty_until_the_user_asks() {
    assert_eq!(
        serde_json::from_str::<DesktopSettings>("{}").unwrap(),
        DesktopSettings::default()
    );
    assert!(!DesktopSettings::default().on);
}

#[test]
fn switches_and_cards_are_kept_together() {
    let text = r#"{"on":true,"items":[{"plugin":"p","widget":"w"}],"made":2}"#;
    let saved = serde_json::from_str::<Saved>(text).unwrap().cleaned();
    assert!(saved.settings.on && !saved.settings.locked && saved.cards.has("p", "w"));
    assert!(!saved.is_untouched() && Saved::default().is_untouched());
    let again = serde_json::to_string(&saved).unwrap();
    assert_eq!(serde_json::from_str::<Saved>(&again).unwrap(), saved);
}

#[test]
fn dirty_settings_and_blank_identities_are_cleaned_so_edits_can_still_merge() {
    let mut saved = serde_json::from_str::<Saved>(
        r#"{"on":true,"items":[
            {"id":"1","plugin":" ","widget":"w"},
            {"id":"2","plugin":"p","widget":" "},
            {"id":"3","plugin":"p","widget":"w","settings":{"":"bad","ok":1}}
        ]}"#,
    )
    .unwrap();
    let settings = &mut saved.cards.items[2].settings;
    settings.insert("nan".into(), Setting::Number(f64::NAN));
    for n in 0..70 {
        settings.insert(format!("k{n:02}"), Setting::Number(f64::from(n)));
    }
    let cleaned = saved.cleaned();
    assert_eq!(cleaned.cards.items.len(), 1);
    let card = &cleaned.cards.items[0];
    assert_eq!(card.id, "3");
    assert_eq!(card.settings.len(), 64);
    assert!(!card.settings.contains_key(""));
    assert!(!card.settings.contains_key("nan"));
    let mut proposed = cleaned.clone();
    proposed.settings.locked = true;
    let merged = merge(&cleaned, &cleaned, &proposed).expect("cleaned snapshot merges");
    assert!(merged.desktop.settings.locked && !merged.conflict);

    let mut cards = Cards::default();
    let spot = frame(16.0, 16.0, 208.0, 144.0);
    assert_eq!(cards.add(" ", "w", Home::default(), spot), None);
    assert_eq!(cards.add("p", "  ", Home::default(), spot), None);
}
