use std::collections::BTreeMap;
use std::sync::Arc;

use fuyu_contracts_island::{FakeIsland, IslandV1};
use fuyu_plugin::api::{Frame, Inbound, Point, UserAct};
use fuyu_plugin::fake::{Fake, LOCALES, assert_texts};
use fuyu_plugin::view::{Action, Node, check};
use fuyu_plugin::{Plugin, Surface};
use fuyu_system_base::timer::{Due, FakeTimer, Now, TimerV1};
use fuyu_system_data::fs::{FakeFs, FsV1};
use fuyu_system_legacy::{FakeLegacy, LegacyV1};
use serde_json::json;
use world_clock::civil::{DAY_MS, HOUR_MS, MINUTE_MS, SECOND_MS, days_from_civil};
use world_clock::{
    Act, BAR_TRAIL_ID, CALENDAR_PAGE, CITY_LIST, CLOCK_TRAIL_ID, HOVER_ID, MANAGE_ID, MANAGE_LIST,
    MANAGE_SEARCH, PAGE_ID, RENAME_INPUT, SEARCH_INPUT, SEARCH_RESULTS, TICK_TIMER_ID, WIDGET_ID,
    WorldClock,
};

const CARGO: &str = include_str!("../Cargo.toml");

fn utc_ms(year: i32, month: u32, day: u32, h: i64, m: i64, s: i64) -> u64 {
    (days_from_civil(year, month, day) * DAY_MS + h * HOUR_MS + m * MINUTE_MS + s * SECOND_MS)
        as u64
}

struct Harness {
    timer: Arc<FakeTimer>,
    island: Arc<FakeIsland>,
    legacy: Arc<FakeLegacy>,
    fs: Arc<FakeFs>,
}

impl Harness {
    fn new() -> Self {
        Self {
            timer: Arc::new(FakeTimer::default()),
            island: Arc::new(FakeIsland::default()),
            legacy: Arc::new(FakeLegacy::default()),
            fs: Arc::new(FakeFs::default()),
        }
    }

    fn builder(&self) -> Fake<WorldClock> {
        Fake::<WorldClock>::new()
            .manifest(CARGO)
            .at(utc_ms(2026, 11, 19, 23, 5, 9))
            .utc_offset(0)
            .serve::<TimerV1>(self.timer.clone())
            .serve::<IslandV1>(self.island.clone())
            .serve::<LegacyV1>(self.legacy.clone())
            .serve::<FsV1>(self.fs.clone())
    }
}

fn page() -> Surface {
    Surface::page(PAGE_ID)
}

fn widget() -> Surface {
    Surface::new(Point::Widget, WIDGET_ID)
}

fn manage() -> Surface {
    Surface::new(Point::Settings, MANAGE_ID)
}

#[test]
fn zh_and_en_text_keys_match() {
    assert_texts(WorldClock::TEXT);
}

#[test]
fn fresh_start_loads_three_default_cities_and_keeps_emptied_state_across_restart() {
    let h = Harness::new();
    let mut fake = h.builder().start();
    assert_eq!(fake.plugin().cities.len(), 3);
    assert_eq!(fake.trail(BAR_TRAIL_ID).expect("bar").text, "东京 08:05");
    assert_eq!(fake.trail(CLOCK_TRAIL_ID), None);
    assert_eq!(fake.hover(HOVER_ID), None);

    fake.show(&page());
    let texts = fake.texts(&page());
    assert!(texts.iter().any(|t| t == "东京"));
    assert!(texts.iter().any(|t| t == "伦敦"));
    assert!(texts.iter().any(|t| t == "纽约"));

    fake.click(&page(), "删除 东京");
    fake.click(&page(), "删除 伦敦");
    fake.click(&page(), "删除 纽约");
    assert!(fake.plugin().cities.is_empty());
    assert_eq!(fake.trail(BAR_TRAIL_ID), None);
    assert!(fake.texts(&page()).iter().any(|t| t == "还没有城市。"));

    let saved = fake.stop();
    let restarted = h.builder().state(saved).start();
    assert!(restarted.plugin().cities.is_empty());
}

#[test]
fn island_page_renders_zh_en_formats_dates_diffs_timezone_and_local_row() {
    let h = Harness::new();
    let mut zh_fake = h
        .builder()
        .setting("timeFormat", "24")
        .setting("showSeconds", true)
        .setting("dateMode", "always")
        .setting("diffMode", "long")
        .setting("showTimeZone", true)
        .setting("showLocal", true)
        .start();
    zh_fake.show(&page());
    let zh_texts = zh_fake.texts(&page());
    assert!(zh_texts.iter().any(|t| t == "本机"));
    assert!(zh_texts.iter().any(|t| t == "23:05:09"));
    assert!(zh_texts.iter().any(|t| t == "08:05:09"));
    assert!(zh_texts.iter().any(|t| t.contains("11月20日 周五")));
    assert!(zh_texts.iter().any(|t| t.contains("快 9 小时")));
    assert!(zh_texts.iter().any(|t| t.contains("Asia/Tokyo · UTC+9")));
    assert!(zh_texts.iter().any(|t| t == "11月19日 周四 · UTC+0"));

    let mut en_fake = h
        .builder()
        .locale("en")
        .setting("timeFormat", "12")
        .setting("dateMode", "always")
        .setting("diffMode", "short")
        .start();
    en_fake.show(&page());
    let en_texts = en_fake.texts(&page());
    assert!(en_texts.iter().any(|t| t == "Tokyo"));
    assert!(en_texts.iter().any(|t| t == "8:05 AM"));
    assert!(en_texts.iter().any(|t| t.contains("Fri, Nov 20")));
    assert!(en_texts.iter().any(|t| t.contains("+9")));
    assert!(en_texts.iter().any(|t| t.contains("Same as local")));
}

#[test]
fn inline_search_add_cancel_empty_match_and_limit_24() {
    let h = Harness::new();
    let mut fake = h.builder().start();
    fake.show(&page());

    fake.click(&page(), "添加城市");
    assert_eq!(fake.rows(&page(), SEARCH_RESULTS, 0, 20).len(), 8);

    fake.type_into(&page(), SEARCH_INPUT, "zzz_nothing");
    assert!(fake.texts(&page()).iter().any(|t| t == "没有找到匹配的城市或时区。"));

    fake.submit(&page(), SEARCH_INPUT, "sfo");
    assert!(fake.plugin().cities.iter().any(|c| c.label_en == "San Francisco"));
    assert!(!fake.plugin().screen.adding);

    fake.click(&page(), "添加城市");
    fake.click(&page(), "取消");
    assert!(!fake.plugin().screen.adding);

    for idx in 0..20 {
        let name = format!("Extra{idx}");
        fake.act(
            &page(),
            UserAct {
                action: Action::of(&Act::Add {
                    time_zone: "UTC".into(),
                    label_zh: name.clone(),
                    label_en: name,
                    short_code: "UTC".into(),
                }),
                ..UserAct::default()
            },
        );
    }
    assert_eq!(fake.plugin().cities.len(), 24);
    assert!(!fake.texts(&page()).iter().any(|t| t == "添加城市"));
    assert!(fake.texts(&manage()).iter().any(|t| t == "最多添加 24 个城市。"));

    fake.act(
        &page(),
        UserAct {
            action: Action::of(&Act::Add {
                time_zone: "Asia/Seoul".into(),
                label_zh: "首尔".into(),
                label_en: "Seoul".into(),
                short_code: "SEL".into(),
            }),
            ..UserAct::default()
        },
    );
    assert!(fake.texts(&page()).iter().any(|t| t == "最多添加 24 个城市。"));
}

#[test]
fn invalid_timezone_surfaces_error_and_leaves_state_unchanged() {
    let h = Harness::new();
    let mut fake = h.builder().start();
    fake.show(&page());
    let before = fake.plugin().cities.len();
    fake.act(
        &page(),
        UserAct {
            action: Action::of(&Act::Add {
                time_zone: "Bad/Zone".into(),
                label_zh: "Bad".into(),
                label_en: "Bad".into(),
                short_code: "BAD".into(),
            }),
            ..UserAct::default()
        },
    );
    assert_eq!(fake.plugin().cities.len(), before);
    assert!(fake.texts(&page()).iter().any(|t| t.contains("Bad/Zone")));
}

#[test]
fn focus_sort_shift_and_rename_update_cities_and_collapsed_bar() {
    let h = Harness::new();
    let mut fake = h.builder().start();
    fake.show(&page());

    fake.pick_row(&page(), CITY_LIST, &["preset-nyc"], "设为关注城市");
    assert_eq!(fake.trail(BAR_TRAIL_ID).expect("bar").text, "纽约 18:05");

    fake.rename(&page(), CITY_LIST, "preset-nyc", "总部");
    assert_eq!(fake.trail(BAR_TRAIL_ID).expect("bar").text, "总部 18:05");

    fake.act(
        &page(),
        UserAct {
            action: Action::of(&Act::Sort),
            row: Some("preset-nyc".into()),
            value: Some(json!("preset-tyo")),
            ..UserAct::default()
        },
    );
    assert_eq!(fake.plugin().cities[0].id, "preset-nyc");

    fake.click(&manage(), "重命名 总部");
    fake.submit(&manage(), RENAME_INPUT, "");
    assert_eq!(fake.trail(BAR_TRAIL_ID).expect("bar").text, "纽约 18:05");

    assert_eq!(fake.rows(&manage(), MANAGE_LIST, 0, 10).len(), 3);
    fake.submit(&manage(), MANAGE_SEARCH, "悉尼");
    assert!(fake.plugin().cities.iter().any(|c| c.label_en == "Sydney"));
}

#[test]
fn collapsed_bar_styles_local_fallback_and_clock_chip_actions() {
    let h = Harness::new();
    let mut fake = h
        .builder()
        .setting("barStyle", "code")
        .setting("clockShowInBar", true)
        .setting("clockDateMode", "short")
        .setting("showHover", true)
        .start();

    let bar = fake.trail(BAR_TRAIL_ID).expect("bar");
    assert_eq!(bar.text, "TYO 08:05");
    assert_eq!(bar.name, "东京 08:05");

    let clock = fake.trail(CLOCK_TRAIL_ID).expect("clock");
    assert_eq!(clock.text, "11/19 23:05");
    fake.act(
        &Surface::new(Point::Collapsed, CLOCK_TRAIL_ID),
        UserAct { action: clock.on, ..UserAct::default() },
    );
    assert_eq!(h.island.asked(), [Some(CALENDAR_PAGE.to_owned())]);

    let hover = fake.hover(HOVER_ID).expect("hover");
    assert_eq!(hover.title, "东京 08:05");
    assert_eq!(hover.badge, "TYO");
    assert!(hover.body.contains("伦敦"));

    fake.change_settings(BTreeMap::from([
        ("barStyle".into(), json!("time")),
        ("clockClickAction".into(), json!("none")),
        ("showLocal".into(), json!(true)),
    ]));
    assert_eq!(fake.trail(BAR_TRAIL_ID).expect("bar").text, "08:05");
    let clock_noop = fake.trail(CLOCK_TRAIL_ID).expect("clock");
    fake.act(
        &Surface::new(Point::Collapsed, CLOCK_TRAIL_ID),
        UserAct { action: clock_noop.on, ..UserAct::default() },
    );
    assert_eq!(h.island.asked().len(), 1);

    for id in ["preset-tyo", "preset-lon", "preset-nyc"] {
        fake.act(
            &page(),
            UserAct { action: Action::of(&Act::Remove(id.into())), ..UserAct::default() },
        );
    }
    fake.change_settings(BTreeMap::from([("barStyle".into(), json!("code"))]));
    let fallback = fake.trail(BAR_TRAIL_ID).expect("local fallback");
    assert_eq!(fallback.text, "LOC 23:05");
    assert_eq!(fallback.name, "本机 23:05");
}

#[test]
fn idle_timer_stops_when_inactive_and_updates_on_due_and_clock_jump() {
    let h = Harness::new();
    let mut fake = h
        .builder()
        .setting("showInBar", false)
        .setting("clockShowInBar", false)
        .setting("showHover", false)
        .start();
    assert!(h.timer.set_ids().is_empty());

    fake.show(&page());
    assert!(h.timer.set_ids().contains(&TICK_TIMER_ID.to_owned()));
    assert!(h.timer.set_for(TICK_TIMER_ID).unwrap_or(0) > 1_000);

    fake.change_settings(BTreeMap::from([("showSeconds".into(), json!(true))]));
    assert!(h.timer.set_for(TICK_TIMER_ID).unwrap_or(99_999) <= 2_000);

    fake.hide(&page());
    assert!(!h.timer.set_ids().contains(&TICK_TIMER_ID.to_owned()));

    fake.change_settings(BTreeMap::from([("showInBar".into(), json!(true))]));
    assert!(h.timer.set_ids().contains(&TICK_TIMER_ID.to_owned()));

    fake.pass(60_000);
    let due = Due { id: TICK_TIMER_ID.into(), seq: 1, due_ms: 0, fired_ms: 0, missed: false };
    assert_eq!(fake.emit(TimerV1::due(), &due), 1);
    assert_eq!(fake.trail(BAR_TRAIL_ID).expect("bar").text, "东京 08:06:09");

    let jumped = Now { unix_ms: fake.now() as i64, utc_offset_minutes: 480 };
    assert_eq!(fake.emit(TimerV1::clock(), &jumped), 1);
    assert_eq!(fake.plugin().screen.local_offset_min, Some(480));
}

#[test]
fn show_page_false_renders_hidden_notice_and_opens_settings() {
    let h = Harness::new();
    let mut fake = h.builder().setting("showPage", false).start();
    fake.show(&page());
    assert!(fake.texts(&page()).iter().any(|t| t == "世界时钟页面已在设置中隐藏。"));
    fake.click(&page(), "打开设置");
    assert_eq!(h.island.settings_asked(), [""]);
}

#[test]
fn widget_narrow_window_and_near_full_manage_page_pass_view_checks() {
    let h = Harness::new();
    let mut fake = h.builder().setting("showLocal", true).start();

    let w_texts = fake.texts(&widget());
    assert!(w_texts.iter().any(|t| t == "本机"));
    assert!(w_texts.iter().any(|t| t == "东京"));

    for (idx, (surface, frame)) in [
        (page(), Frame { width: 180, height: 320, dark: true }),
        (widget(), Frame { width: 96, height: 98, dark: true }),
        (widget(), Frame { width: 220, height: 260, dark: true }),
    ]
    .into_iter()
    .enumerate()
    {
        fake.send(Inbound::Render { id: 900 + idx as u64, surface, frame });
    }

    for idx in 0..20 {
        let name = format!("Near{idx}");
        fake.act(
            &page(),
            UserAct {
                action: Action::of(&Act::Add {
                    time_zone: "UTC".into(),
                    label_zh: name.clone(),
                    label_en: name,
                    short_code: "UTC".into(),
                }),
                ..UserAct::default()
            },
        );
    }
    let tree: Node = fake.render(&manage());
    assert!(check(&tree).is_ok());

    let mut empty_fake = h.builder().start();
    for id in ["preset-tyo", "preset-lon", "preset-nyc"] {
        empty_fake.act(
            &page(),
            UserAct { action: Action::of(&Act::Remove(id.into())), ..UserAct::default() },
        );
    }
    assert!(empty_fake.texts(&widget()).iter().any(|t| t == "还没有城市。"));
    assert!(empty_fake.texts(&manage()).iter().any(|t| t.contains("还没有添加任何城市")));
}

#[test]
fn calendar_open_failure_surfaces_error() {
    let h = Harness::new();
    let mut fake = Fake::<WorldClock>::new()
        .manifest(CARGO)
        .at(utc_ms(2026, 11, 19, 23, 5, 9))
        .utc_offset(0)
        .setting("clockShowInBar", true)
        .serve::<TimerV1>(h.timer.clone())
        .serve::<LegacyV1>(h.legacy.clone())
        .serve::<FsV1>(h.fs.clone())
        .start();
    let clock = fake.trail(CLOCK_TRAIL_ID).expect("clock");
    fake.act(
        &Surface::new(Point::Collapsed, CLOCK_TRAIL_ID),
        UserAct { action: clock.on, ..UserAct::default() },
    );
    let call_id = fake
        .calls()
        .iter()
        .find(|c| c.service == "island/v1" && c.method == "open")
        .expect("island open call")
        .id;
    fake.fail(call_id, "not-found", "calendar plugin is off");
    assert!(fake.texts(&page()).iter().any(|t| t.contains("calendar plugin is off")));
}

#[test]
fn clock_chip_and_dates_are_worded_in_the_language_of_the_page() {
    let chip = |locale: &str, date_mode: &str, format: &str| {
        let h = Harness::new();
        let fake = h
            .builder()
            .locale(locale)
            .setting("clockShowInBar", true)
            .setting("clockShowSeconds", true)
            .setting("clockFormat", format)
            .setting("clockDateMode", date_mode)
            .start();
        let trail = fake.trail(CLOCK_TRAIL_ID).expect("clock");
        assert_eq!(trail.text, trail.name);
        trail.text
    };
    assert_eq!(chip("zh", "none", "24h"), "23:05:09");
    assert_eq!(chip("zh", "short", "12h"), "11/19 下午11:05:09");
    assert_eq!(chip("zh", "weekday", "system"), "周四 23:05:09");
    assert_eq!(chip("en", "dateWeekday", "12h"), "11/19 Thu 11:05:09 PM");
    assert_eq!(chip("en", "none", "system"), "11:05:09 PM");

    let h = Harness::new();
    let mut fake = h.builder().setting("timeFormat", "12").start();
    assert_eq!(fake.trail(BAR_TRAIL_ID).expect("bar").text, "东京 上午 8:05");
    fake.show(&page());
    assert!(fake.texts(&page()).iter().any(|t| t == "上午 8:05"));
    assert!(fake.texts(&page()).iter().any(|t| t == "下午 11:05"));
}

#[test]
fn every_surface_passes_the_shared_checks() {
    for locale in LOCALES {
        let h = Harness::new();
        let mut fake = h
            .builder()
            .locale(locale)
            .setting("showHover", true)
            .setting("clockShowInBar", true)
            .setting("showLocal", true)
            .setting("showTimeZone", true)
            .setting("dateMode", "always")
            .setting("timeFormat", "12")
            .start();
        let bar = Surface::new(Point::Collapsed, BAR_TRAIL_ID);
        let clock = Surface::new(Point::Collapsed, CLOCK_TRAIL_ID);
        let hover = Surface::new(Point::Hover, HOVER_ID);
        for surface in [page(), widget(), manage(), bar, clock, hover] {
            fake.audit(&surface);
        }
        fake.act(&page(), UserAct { action: Action::of(&Act::StartAdd), ..UserAct::default() });
        fake.audit(&page());
        fake.type_into(&page(), SEARCH_INPUT, "zzz_nothing");
        fake.audit(&page());
        fake.act(&manage(), UserAct { action: Action::of(&Act::StartRename("preset-tyo".into())), ..UserAct::default() });
        fake.audit(&manage());
        for id in ["preset-tyo", "preset-lon", "preset-nyc"] {
            fake.act(&page(), UserAct { action: Action::of(&Act::Remove(id.into())), ..UserAct::default() });
        }
        for surface in [page(), widget(), manage()] {
            fake.audit(&surface);
        }

        let h = Harness::new();
        let mut hidden = h.builder().locale(locale).setting("showPage", false).start();
        hidden.audit(&page());
    }
}
