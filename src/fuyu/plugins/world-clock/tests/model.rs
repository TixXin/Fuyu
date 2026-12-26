use world_clock::model::{
    AddError, BarStyle, ClockClickAction, ClockDateMode, ClockFormat, ClockPeriodSize, DateMode,
    DiffMode, MAX_CITIES, TimeFormat, WIDGET_MAX_ROWS, WorldCity, add_city, city_label,
    default_cities, focus_city, move_city, place_city, primary_city, remove_city, rename_city,
    shift_city, tidy_cities, widget_row_limit,
};

fn city(id: &str, tz: &str) -> WorldCity {
    WorldCity {
        id: id.into(),
        time_zone: tz.into(),
        label_zh: id.into(),
        label_en: id.into(),
        short_code: "X".into(),
        pinned: false,
        name: None,
    }
}

#[test]
fn default_cities_have_tokyo_starred() {
    let defaults = default_cities();
    let zones: Vec<&str> = defaults.iter().map(|c| c.time_zone.as_str()).collect();
    assert_eq!(zones, ["Asia/Tokyo", "Europe/London", "America/New_York"]);
    assert_eq!(primary_city(&defaults).map(|c| c.id.as_str()), Some("preset-tyo"));
}

#[test]
fn add_city_enforces_validation_dedup_limit_and_auto_pin() {
    let mut list = Vec::new();
    let mut seq = 0;

    assert_eq!(
        add_city(&mut list, &mut seq, "Not/AZone", None, None, None),
        Err(AddError::InvalidZone("Not/AZone".into()))
    );
    assert_eq!(
        add_city(&mut list, &mut seq, "Asia/Shanghai", Some("上海"), Some("Shanghai"), Some("sha")),
        Ok(true)
    );
    assert!(list[0].pinned);
    assert_eq!(list[0].short_code, "SHA");

    assert_eq!(
        add_city(&mut list, &mut seq, "Asia/Shanghai", Some("上海"), Some("Shanghai"), Some("SHA")),
        Ok(false)
    );
    assert_eq!(
        add_city(&mut list, &mut seq, "Asia/Shanghai", Some("北京"), Some("Beijing"), Some("PEK")),
        Ok(true)
    );
    assert!(!list[1].pinned);
    assert_eq!(list.len(), 2);

    for idx in 0..30 {
        let name = format!("City{idx}");
        let res = add_city(&mut list, &mut seq, "UTC", Some(&name), Some(&name), Some("UTC"));
        if list.len() < MAX_CITIES {
            assert_eq!(res, Ok(true));
        } else if idx >= 22 {
            assert_eq!(res, Err(AddError::Full));
        }
    }
    assert_eq!(list.len(), MAX_CITIES);
}

#[test]
fn reorder_rename_star_and_remove_work() {
    let mut list = vec![
        city("a", "UTC"),
        city("b", "UTC"),
        city("c", "UTC"),
        city("d", "UTC"),
    ];

    move_city(&mut list, "a", 2);
    assert_eq!(list.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["b", "c", "a", "d"]);

    place_city(&mut list, "d", Some("b"));
    assert_eq!(list.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["d", "b", "c", "a"]);

    place_city(&mut list, "d", None);
    assert_eq!(list.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["b", "c", "a", "d"]);

    shift_city(&mut list, "a", true);
    assert_eq!(list.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["b", "a", "c", "d"]);
    shift_city(&mut list, "b", true);
    assert_eq!(list.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["b", "a", "c", "d"]);

    rename_city(&mut list, "b", "  我的城市名字特别长超过二十四个字会被截断掉测试一下  ");
    assert_eq!(list[0].name.as_deref().map(|s| s.chars().count()), Some(24));
    assert_eq!(city_label(&list[0], true).chars().count(), 24);

    rename_city(&mut list, "b", "   ");
    assert_eq!(list[0].name, None);

    assert!(focus_city(&mut list, "c"));
    assert_eq!(primary_city(&list).map(|c| c.id.as_str()), Some("c"));
    assert!(!focus_city(&mut list, "missing"));
    assert_eq!(primary_city(&list).map(|c| c.id.as_str()), Some("c"));

    assert!(remove_city(&mut list, "c"));
    assert_eq!(primary_city(&list).map(|c| c.id.as_str()), Some("b"));
}

#[test]
fn tidy_cities_drops_bad_zones_duplicates_and_extra_pins() {
    let mut raw = vec![
        WorldCity {
            id: "a".into(),
            time_zone: "Asia/Tokyo".into(),
            label_zh: "".into(),
            label_en: "".into(),
            short_code: "".into(),
            pinned: true,
            name: None,
        },
        city("bad", "Not/AZone"),
        WorldCity { pinned: true, ..city("a", "Europe/London") },
        WorldCity { pinned: true, ..city("c", "Europe/Berlin") },
    ];
    for idx in 0..30 {
        raw.push(city(&format!("x{idx}"), "UTC"));
    }
    let cleaned = tidy_cities(raw);
    assert_eq!(cleaned.len(), MAX_CITIES);
    assert_eq!(cleaned[0].id, "a");
    assert_eq!(cleaned[0].label_zh, "东京");
    assert_eq!(cleaned[0].short_code, "TYO");
    assert!(cleaned[0].pinned);
    assert_eq!(cleaned[1].id, "c");
    assert!(!cleaned[1].pinned);
}

#[test]
fn widget_row_limit_and_setting_parsers_fall_back_safely() {
    assert_eq!(widget_row_limit(10), 1);
    assert_eq!(widget_row_limit(120), 3);
    assert_eq!(widget_row_limit(2000), WIDGET_MAX_ROWS);

    assert_eq!(TimeFormat::parse("weird"), TimeFormat::System);
    assert_eq!(DateMode::parse("weird"), DateMode::Relative);
    assert_eq!(DiffMode::parse("weird"), DiffMode::Long);
    assert_eq!(BarStyle::parse("weird"), BarStyle::Name);
    assert_eq!(ClockFormat::parse("bogus"), ClockFormat::H24);
    assert_eq!(ClockDateMode::parse("bad"), ClockDateMode::None);
    assert_eq!(ClockClickAction::parse("nope"), ClockClickAction::Calendar);
    assert_eq!(ClockPeriodSize::parse("huge"), ClockPeriodSize::Same);
}
