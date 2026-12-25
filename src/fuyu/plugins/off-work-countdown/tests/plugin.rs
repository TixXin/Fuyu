use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use fuyu_contracts_island::{FakeIsland, IslandV1};
use fuyu_contracts_planner::holidays::{Between, Changed, Day, Days, FakeHolidays, Holidays, HolidaysV1};
use fuyu_plugin::api::{BoxFuture, Caller, Frame, Inbound, Outbound, PROTOCOL, Start, UserAct};
use fuyu_plugin::fake::{Fake, LOCALES, assert_texts};
use fuyu_plugin::view::{Action, Clock, Figure, IconSource, Node, check};
use fuyu_plugin::{Closed, Failure, Plugin, Point, Runtime, Surface};
use fuyu_system_base::timer::{Due, FakeTimer, Now, TimerV1};
use fuyu_system_data::fs::{FakeFs, FsV1};
use fuyu_system_legacy::{FakeLegacy, Home, Legacy, LegacyV1, Settings, Wanted};
use off_work_countdown::schedule::{DAY_MS, civil_from_days, days_from_civil, format_date_key};
use off_work_countdown::{Act, BANNER, BAR, HOLIDAY_RETRY_TIMER, OffWork, PAGE};
use serde_json::{Value, json};

const CARGO: &str = include_str!("../Cargo.toml");
const OFFSET_CN: i32 = 480;

fn utc_for_local(year: i32, month: u8, day: u8, hour: u32, minute: u32, offset_min: i32) -> u64 {
    let day_num = days_from_civil(year, month, day);
    let local_ms = day_num * DAY_MS + i64::from(hour) * 3_600_000 + i64::from(minute) * 60_000;
    (local_ms - i64::from(offset_min) * 60_000) as u64
}

struct FailingHolidays {
    code: Mutex<String>,
    message: Mutex<String>,
    days: Mutex<Option<Days>>,
}

impl FailingHolidays {
    fn fail(code: &str, message: &str) -> Self {
        Self { code: Mutex::new(code.to_owned()), message: Mutex::new(message.to_owned()), days: Mutex::new(None) }
    }

    fn succeed(&self, days: Days) {
        *self.days.lock().unwrap() = Some(days);
    }
}

impl Holidays for FailingHolidays {
    fn days(&self, _: Caller, _: Between) -> BoxFuture<'_, Result<Days, Failure>> {
        let ready = self.days.lock().unwrap().clone();
        let code = self.code.lock().unwrap().clone();
        let message = self.message.lock().unwrap().clone();
        Box::pin(async move {
            match ready {
                Some(days) => Ok(days),
                None => Err(Failure::new(&code, message)),
            }
        })
    }
}

fn base_fake(at_ms: u64) -> (Fake<OffWork>, Arc<FakeTimer>, Arc<FakeHolidays>, Arc<FakeIsland>) {
    let timer = Arc::new(FakeTimer::default());
    let holidays = Arc::new(FakeHolidays::default());
    let island = Arc::new(FakeIsland::default());
    let fake = Fake::<OffWork>::new()
        .manifest(CARGO)
        .at(at_ms)
        .utc_offset(OFFSET_CN)
        .serve::<TimerV1>(timer.clone())
        .serve::<HolidaysV1>(holidays.clone())
        .serve::<IslandV1>(island.clone())
        .serve::<LegacyV1>(Arc::new(FakeLegacy::default()))
        .serve::<FsV1>(Arc::new(FakeFs::default()));
    (fake, timer, holidays, island)
}

fn render_with_runtime(at_ms: u64, locale: &str, settings: BTreeMap<String, Value>, frame: Frame) -> Node {
    let mut runtime = Runtime::<OffWork>::default();
    runtime.set_clock(at_ms);
    let _ = runtime.turn(vec![Ok(Inbound::Start(Box::new(Start {
        id: 1,
        protocol: PROTOCOL,
        settings,
        state: None,
        memory: None,
        locale: locale.to_owned(),
        utc_offset_min: OFFSET_CN,
        data_dir: String::new(),
        system: "windows".to_owned(),
    })))]);
    let out = runtime.turn(vec![Ok(Inbound::Render { id: 2, surface: Surface::page(PAGE), frame })]);
    let body = out
        .into_iter()
        .find_map(|msg| match msg {
            Outbound::Done { id: 2, body } => Some(body),
            _ => None,
        })
        .expect("render response");
    let node: Node = serde_json::from_str(body.get()).expect("valid node");
    check(&node).expect("valid tree");
    node
}

#[test]
fn texts_match_and_page_renders_in_zh_en_and_narrow_width() {
    assert_texts(OffWork::TEXT);

    let at = utc_for_local(2026, 11, 19, 10, 30, OFFSET_CN);
    let (fake, _, holidays, _) = base_fake(at);
    holidays.set(vec![Day { date: "2026-10-01".into(), name: "国庆节".into(), off: true }]);
    let mut fake = fake.setting("showEarnings", true).setting("monthlySalary", 21_000.0).start();

    let page = Surface::page(PAGE);
    let zh_texts = fake.texts(&page);
    assert!(zh_texts.contains(&"距午休".to_owned()));
    assert!(zh_texts.contains(&"01:30".to_owned()));
    assert!(zh_texts.iter().any(|t| t.contains("距下班 07:30")));
    assert!(zh_texts.contains(&"发薪日".to_owned()));
    assert!(zh_texts.contains(&"今日已赚".to_owned()));
    assert!(zh_texts.iter().any(|t| t.contains("已缓存 2026 年节假日")));

    let wide = fake.render(&page);
    let Node::Stack(root_wide) = wide else { panic!("expected column") };
    assert!(root_wide.children.iter().any(|node| matches!(node, Node::Stack(s) if s.across && s.narrow == 380)));

    let settings = BTreeMap::from([
        ("paydayEnabled".into(), json!(true)),
        ("showEarnings".into(), json!(true)),
        ("monthlySalary".into(), json!(21_000.0)),
    ]);
    let narrow = render_with_runtime(at, "zh-CN", settings, Frame { width: 320, height: 340, dark: true });
    let Node::Stack(root_narrow) = narrow else { panic!("expected column") };
    assert!(!root_narrow.children.iter().any(|node| matches!(node, Node::Stack(s) if s.across && s.narrow == 380)));

    let (fake_en, _, _, _) = base_fake(at);
    let mut fake_en = fake_en.locale("en").setting("showEarnings", true).start();
    let en_texts = fake_en.texts(&page);
    assert!(en_texts.contains(&"Until lunch".to_owned()));
    assert!(en_texts.contains(&"Payday".to_owned()));
    assert!(en_texts.contains(&"Earned today".to_owned()));
    assert!(en_texts.contains(&"Holiday data not fetched yet".to_owned()));
}

#[test]
fn show_seconds_uses_live_countdown_clock_on_page() {
    let at = utc_for_local(2026, 11, 19, 10, 30, OFFSET_CN);
    let (fake, _, _, _) = base_fake(at);
    let mut fake = fake.setting("showSeconds", true).start();
    let tree = fake.render(&Surface::page(PAGE));
    let expected = Clock::Countdown(utc_for_local(2026, 11, 19, 12, 0, OFFSET_CN));
    let Node::Stack(root) = tree else { panic!("expected column") };
    let Node::Stack(hero) = &root.children[0] else { panic!("expected hero card") };
    let has_live = hero.children.iter().any(|node| matches!(node, Node::Metric(m) if m.value == Figure::Time(expected.clone())));
    assert!(has_live);
}

#[test]
fn collapsed_bar_styles_and_after_work_prefix_and_hide_toggle() {
    let at_morning = utc_for_local(2026, 11, 19, 10, 30, OFFSET_CN);
    let (fake, _, _, _) = base_fake(at_morning);
    let mut fake = fake.start();
    let trail = fake.trail(BAR).expect("bar trail");
    assert_eq!(trail.icon, None);
    assert!(trail.text.is_empty());
    assert_eq!(trail.time, Some(Clock::Countdown(utc_for_local(2026, 11, 19, 12, 0, OFFSET_CN))));
    assert!(trail.name.contains("距午休"));

    fake.change_settings(BTreeMap::from([("barStyle".into(), json!("icon"))]));
    let icon_trail = fake.trail(BAR).expect("icon trail");
    assert_eq!(icon_trail.icon, Some(IconSource::Name("sunset".into())));

    fake.change_settings(BTreeMap::from([("barStyle".into(), json!("label"))]));
    let label_trail = fake.trail(BAR).expect("label trail");
    assert_eq!(label_trail.text, "午休");

    fake.change_settings(BTreeMap::from([("showInBar".into(), json!(false))]));
    assert!(fake.trail(BAR).is_none());

    let at_evening = utc_for_local(2026, 11, 19, 19, 0, OFFSET_CN);
    let (fake_after, _, _, _) = base_fake(at_evening);
    let fake_after = fake_after.setting("barStyle", "label").start();
    assert_eq!(fake_after.trail(BAR).expect("after trail").text, "下次");

    let (fake_after_en, _, _, _) = base_fake(at_evening);
    let fake_after_en = fake_after_en.locale("en").setting("barStyle", "label").start();
    assert_eq!(fake_after_en.trail(BAR).expect("after en trail").text, "Next");
}

#[test]
fn off_work_banner_fires_at_clock_out_and_persists_dismissal_across_restart() {
    let before = utc_for_local(2026, 11, 19, 17, 59, OFFSET_CN);
    let (fake, timer, _, _) = base_fake(before);
    let mut fake = fake.setting("offWorkBubble", true).start();
    assert!(fake.banner(BANNER).is_none());
    assert!(timer.set_ids().contains(&"off-work".to_owned()));

    fake.pass(60_000);
    let due = Due { id: "off-work".into(), seq: 1, due_ms: fake.now() as i64, fired_ms: fake.now() as i64, missed: false };
    fake.emit(TimerV1::due(), &due);
    let banner = fake.banner(BANNER).expect("clock-out banner");
    assert_eq!(banner.title, "下班啦");
    assert_eq!(banner.ttl_ms, 180_000);

    fake.close_banner(BANNER, Closed::Dismissed);
    assert!(fake.banner(BANNER).is_none());
    assert_eq!(fake.plugin().bubble_dismissed_shift.as_deref(), Some("2026-11-19"));

    let saved = fake.stop();
    let (restarted, _, _, _) = base_fake(utc_for_local(2026, 11, 19, 18, 1, OFFSET_CN));
    let restarted = restarted.setting("offWorkBubble", true).state(saved).start();
    assert!(restarted.banner(BANNER).is_none());
}

#[test]
fn off_work_banner_button_dismisses_and_expired_window_does_not_show() {
    let clock_out = utc_for_local(2026, 11, 19, 18, 0, OFFSET_CN);
    let (fake, _, _, _) = base_fake(clock_out);
    let mut fake = fake.setting("offWorkBubble", true).start();
    let banner = fake.banner(BANNER).expect("banner at 18:00");
    let pressed = UserAct { action: banner.buttons[0].on.clone(), ..UserAct::default() };
    fake.act(&Surface::new(Point::Banner, BANNER), pressed);
    assert!(fake.banner(BANNER).is_none());

    let late = utc_for_local(2026, 11, 19, 18, 5, OFFSET_CN);
    let (fake_late, _, _, _) = base_fake(late);
    let fake_late = fake_late.setting("offWorkBubble", true).start();
    assert!(fake_late.banner(BANNER).is_none());
}

#[test]
fn overnight_shift_displays_badge_and_triggers_banner_saturday_morning() {
    let sat_02 = utc_for_local(2026, 11, 21, 2, 0, OFFSET_CN);
    let (fake, _, _, _) = base_fake(sat_02);
    let mut fake = fake
        .setting("workStart", "22:00")
        .setting("workEnd", "06:00")
        .setting("lunchEnabled", false)
        .setting("offWorkBubble", true)
        .start();

    let page = Surface::page(PAGE);
    let texts = fake.texts(&page);
    assert!(texts.contains(&"距下班".to_owned()));
    assert!(texts.contains(&"夜班".to_owned()));
    assert!(fake.banner(BANNER).is_none());

    fake.pass(4 * 3_600_000);
    let due = Due { id: "off-work".into(), seq: 1, due_ms: fake.now() as i64, fired_ms: fake.now() as i64, missed: false };
    fake.emit(TimerV1::due(), &due);
    assert!(fake.banner(BANNER).is_some());
}

#[test]
fn holiday_errors_preserve_cache_retry_and_recover_on_change_or_refresh() {
    let at = utc_for_local(2026, 10, 1, 10, 0, OFFSET_CN);
    let holidays = Arc::new(FailingHolidays::fail("network", "mirror timeout"));
    let timer = Arc::new(FakeTimer::default());
    let mut fake = Fake::<OffWork>::new()
        .manifest(CARGO)
        .at(at)
        .utc_offset(OFFSET_CN)
        .state(json!({
            "holidays": {
                "2026-10-01": { "date": "2026-10-01", "name": "国庆节", "off": true }
            },
            "holiday_years": [2026],
            "imported": true
        }))
        .serve::<TimerV1>(timer.clone())
        .serve::<HolidaysV1>(holidays.clone())
        .serve::<IslandV1>(Arc::new(FakeIsland::default()))
        .serve::<LegacyV1>(Arc::new(FakeLegacy::default()))
        .serve::<FsV1>(Arc::new(FakeFs::default()))
        .start();

    let page = Surface::page(PAGE);
    let texts = fake.texts(&page);
    assert!(texts.iter().any(|t| t.contains("国庆节假期剩余")));
    assert!(texts.iter().any(|t| t.contains("拉取失败（仍保留已有缓存）：mirror timeout")));
    assert!(timer.set_ids().contains(&HOLIDAY_RETRY_TIMER.to_owned()));

    holidays.succeed(Days {
        days: vec![
            Day { date: "2026-10-01".into(), name: "国庆节".into(), off: true },
            Day { date: "2026-10-10".into(), name: "国庆节".into(), off: false },
        ],
        unknown_years: vec![2027],
    });
    fake.emit(HolidaysV1::changed(), &Changed { years: vec![2026] });
    let recovered = fake.texts(&page);
    assert!(recovered.iter().any(|t| t.contains("已缓存 2026 年节假日（2027 年尚未公布）")));
    assert!(!timer.set_ids().contains(&HOLIDAY_RETRY_TIMER.to_owned()));

    fake.change_settings(BTreeMap::from([("useHolidays".into(), json!(false))]));
    assert!(fake.texts(&page).contains(&"距午休".to_owned()));

    fake.command("refresh-holidays");
    assert!(!fake.plugin().holiday_loading);
}

#[test]
fn calendar_not_installed_falls_back_gracefully_without_retry() {
    let at = utc_for_local(2026, 11, 19, 10, 30, OFFSET_CN);
    let holidays = Arc::new(FailingHolidays::fail(Failure::NOT_READY, "calendar not installed"));
    let timer = Arc::new(FakeTimer::default());
    let mut fake = Fake::<OffWork>::new()
        .manifest(CARGO)
        .at(at)
        .utc_offset(OFFSET_CN)
        .serve::<TimerV1>(timer.clone())
        .serve::<HolidaysV1>(holidays)
        .serve::<IslandV1>(Arc::new(FakeIsland::default()))
        .serve::<LegacyV1>(Arc::new(FakeLegacy::default()))
        .serve::<FsV1>(Arc::new(FakeFs::default()))
        .start();

    let page = Surface::page(PAGE);
    assert!(fake.texts(&page).iter().any(|t| t.contains("未启用日历插件")));
    assert!(!timer.set_ids().contains(&HOLIDAY_RETRY_TIMER.to_owned()));
}

#[test]
fn timezone_change_event_recalculates_schedule_and_rearms_timers() {
    let at = utc_for_local(2026, 11, 19, 10, 30, OFFSET_CN);
    let (fake, _, _, _) = base_fake(at);
    let mut fake = fake.start();
    let page = Surface::page(PAGE);
    assert!(fake.texts(&page).contains(&"距午休".to_owned()));

    fake.emit(TimerV1::clock(), &Now { unix_ms: at as i64, utc_offset_minutes: 0 });
    assert!(fake.texts(&page).contains(&"距今日上班".to_owned()));
}

#[test]
fn background_polling_is_off_when_hidden_and_runs_only_while_visible() {
    let at = utc_for_local(2026, 11, 19, 10, 30, OFFSET_CN);
    let (fake, timer, _, _) = base_fake(at);
    let mut fake = fake.setting("showEarnings", true).start();
    assert!(!timer.set_ids().contains(&"tick".to_owned()));

    let page = Surface::page(PAGE);
    fake.show(&page);
    assert!(timer.set_ids().contains(&"tick".to_owned()));
    assert_eq!(timer.set_for("tick"), Some(1_000));

    fake.hide(&page);
    assert!(!timer.set_ids().contains(&"tick".to_owned()));
}

#[test]
fn invalid_shift_and_no_workday_and_settings_failure_render_clear_states() {
    let at = utc_for_local(2026, 11, 19, 10, 30, OFFSET_CN);
    let (fake, _, _, island) = base_fake(at);
    let mut fake = fake.setting("workStart", "09:00").setting("workEnd", "09:00").start();
    let page = Surface::page(PAGE);
    let texts = fake.texts(&page);
    assert!(texts.contains(&"上下班时间设置无效".to_owned()));
    assert!(fake.trail(BAR).is_none());

    fake.click(&page, "打开设置");
    assert_eq!(island.settings_asked(), vec![String::new()]);

    let start_day = days_from_civil(2026, 1, 1);
    let all_off: Vec<Day> = (0..70)
        .map(|offset| {
            let (y, m, d) = civil_from_days(start_day + offset);
            Day { date: format_date_key(y, m, d), name: "长假".into(), off: true }
        })
        .collect();
    let (fake_empty, _, holidays, _) = base_fake(utc_for_local(2026, 1, 1, 10, 0, OFFSET_CN));
    holidays.set(all_off);
    let mut fake_empty = fake_empty.setting("paydayEnabled", false).start();
    let empty_texts = fake_empty.texts(&page);
    assert!(empty_texts.contains(&"未来 60 天均为休息日".to_owned()));
    assert!(fake_empty.trail(BAR).is_none());

    let mut broken = Fake::<OffWork>::new()
        .manifest(CARGO)
        .at(at)
        .utc_offset(OFFSET_CN)
        .serve::<TimerV1>(Arc::new(FakeTimer::default()))
        .serve::<HolidaysV1>(Arc::new(FakeHolidays::default()))
        .serve::<LegacyV1>(Arc::new(FakeLegacy::default()))
        .serve::<FsV1>(Arc::new(FakeFs::default()))
        .start();
    broken.click(&page, "打开设置");
    let call_id = broken
        .calls()
        .iter()
        .find(|call| call.service == "island/v1" && call.method == "settings")
        .expect("settings call")
        .id;
    broken.fail(call_id, "unsupported", "settings unavailable");
    assert!(broken.texts(&page).iter().any(|t| t.contains("打开设置失败：settings unavailable")));
}

#[test]
fn legacy_migration_imports_config_bak_and_holiday_cache_without_overwriting_choices() {
    let at = utc_for_local(2026, 11, 19, 10, 30, OFFSET_CN);
    let legacy = Arc::new(FakeLegacy::default());
    legacy.set_home("C:/old/.fuyu");
    legacy.choose("workStart");
    let fs = Arc::new(FakeFs::default());
    fs.put("C:/old/.fuyu/plugins-v3/data/@fuyu/off-work-countdown/config.json", b"{corrupt json");
    fs.put(
        "C:/old/.fuyu/plugins-v3/data/@fuyu/off-work-countdown/config.json.bak",
        br#"{"workStart":"08:30","workEnd":"17:30","restMode":"alternate","paydayDay":25,"monthlySalary":18500.5,"offWorkBubble":true}"#,
    );
    fs.put(
        "C:/old/.fuyu/plugins-v3/data/@fuyu/off-work-countdown/holidays-cache.json",
        r#"{"2026":{"year":2026,"days":[{"date":"2026-10-01","name":"国庆节","isOffDay":true}]}}"#.as_bytes(),
    );

    let fake = Fake::<OffWork>::new()
        .manifest(CARGO)
        .at(at)
        .utc_offset(OFFSET_CN)
        .serve::<TimerV1>(Arc::new(FakeTimer::default()))
        .serve::<HolidaysV1>(Arc::new(FailingHolidays::fail(Failure::NOT_READY, "no calendar")))
        .serve::<IslandV1>(Arc::new(FakeIsland::default()))
        .serve::<LegacyV1>(legacy.clone())
        .serve::<FsV1>(fs)
        .start();

    assert!(fake.plugin().imported);
    let carried = legacy.carried();
    assert!(!carried.contains_key("workStart"));
    assert_eq!(carried.get("workEnd"), Some(&json!("17:30")));
    assert_eq!(carried.get("restMode"), Some(&json!("alternate")));
    assert_eq!(carried.get("paydayDay"), Some(&json!(25)));
    assert_eq!(carried.get("monthlySalary"), Some(&json!(18500.5)));
    assert_eq!(carried.get("offWorkBubble"), Some(&json!(true)));
    assert_eq!(fake.plugin().holidays.get("2026-10-01").map(|d| d.name.as_str()), Some("国庆节"));
}

#[test]
fn corrupt_legacy_config_without_backup_does_not_mark_imported() {
    let at = utc_for_local(2026, 11, 19, 10, 30, OFFSET_CN);
    let legacy = Arc::new(FakeLegacy::default());
    legacy.set_home("C:/old/.fuyu");
    let fs = Arc::new(FakeFs::default());
    fs.put("C:/old/.fuyu/plugins-v3/data/@fuyu/off-work-countdown/config.json", b"not json");

    let fake = Fake::<OffWork>::new()
        .manifest(CARGO)
        .at(at)
        .utc_offset(OFFSET_CN)
        .serve::<TimerV1>(Arc::new(FakeTimer::default()))
        .serve::<HolidaysV1>(Arc::new(FakeHolidays::default()))
        .serve::<IslandV1>(Arc::new(FakeIsland::default()))
        .serve::<LegacyV1>(legacy)
        .serve::<FsV1>(fs)
        .start();

    assert!(!fake.plugin().imported);
}

#[test]
fn manual_refresh_button_command_toggle_and_stop_work_cleanly() {
    let at = utc_for_local(2026, 11, 19, 10, 30, OFFSET_CN);
    let (fake, _, holidays, _) = base_fake(at);
    let mut fake = fake.start();
    holidays.set(vec![Day { date: "2027-01-01".into(), name: "元旦".into(), off: true }]);
    let page = Surface::page(PAGE);
    fake.click(&page, "刷新节假日");
    assert_eq!(fake.plugin().holidays.get("2027-01-01").map(|d| d.name.as_str()), Some("元旦"));

    holidays.set(vec![Day { date: "2027-05-01".into(), name: "劳动节".into(), off: true }]);
    fake.act(&page, UserAct { action: Action::of(&Act::RefreshHolidays), ..UserAct::default() });
    assert_eq!(fake.plugin().holidays.get("2027-05-01").map(|d| d.name.as_str()), Some("劳动节"));

    fake.change_settings(BTreeMap::from([("useHolidays".into(), json!(false))]));
    holidays.set(vec![Day { date: "2026-11-19".into(), name: "临时假".into(), off: true }]);
    fake.change_settings(BTreeMap::from([("useHolidays".into(), json!(true))]));
    assert!(fake.texts(&page).iter().any(|t| t.contains("临时假假期剩余")));

    let _ = fake.stop();
    assert!(!fake.plugin().holiday_loading);
}

#[test]
fn alternate_week_and_makeup_workday_badges_render_on_page() {
    let makeup_sat = utc_for_local(2026, 10, 10, 10, 30, OFFSET_CN);
    let (fake, _, holidays, _) = base_fake(makeup_sat);
    holidays.set(vec![Day { date: "2026-10-10".into(), name: "国庆节".into(), off: false }]);
    let mut fake = fake.start();
    let page = Surface::page(PAGE);
    let texts = fake.texts(&page);
    assert!(texts.contains(&"距午休".to_owned()));
    assert!(texts.contains(&"调休补班 · 国庆节".to_owned()));

    let alt_day = utc_for_local(2026, 1, 9, 10, 30, OFFSET_CN);
    let (fake_alt, _, _, _) = base_fake(alt_day);
    let mut fake_alt = fake_alt.setting("restMode", "alternate").setting("useHolidays", false).start();
    assert!(fake_alt.texts(&page).contains(&"大周".to_owned()));

    let small_day = utc_for_local(2026, 1, 16, 10, 30, OFFSET_CN);
    let (fake_small, _, _, _) = base_fake(small_day);
    let mut fake_small = fake_small.setting("restMode", "alternate").setting("useHolidays", false).start();
    assert!(fake_small.texts(&page).contains(&"小周".to_owned()));
}

#[test]
fn midnight_phase_timer_refreshes_holidays_when_entering_november() {
    let oct_31 = utc_for_local(2026, 10, 31, 23, 59, OFFSET_CN);
    let (fake, _, holidays, _) = base_fake(oct_31);
    holidays.set(vec![Day { date: "2027-10-01".into(), name: "国庆节".into(), off: true }]);
    let mut fake = fake.start();
    assert!(!fake.plugin().holiday_years.contains(&2027));

    fake.pass(2 * 60_000);
    let due = Due { id: "phase".into(), seq: 1, due_ms: fake.now() as i64, fired_ms: fake.now() as i64, missed: false };
    fake.emit(TimerV1::due(), &due);
    assert!(fake.plugin().holiday_years.contains(&2027));
}

struct RefusingLegacy {
    inner: FakeLegacy,
    refuse: AtomicBool,
}

impl Legacy for RefusingLegacy {
    fn home(&self, caller: Caller, params: ()) -> BoxFuture<'_, Result<Home, Failure>> {
        self.inner.home(caller, params)
    }

    fn settings(&self, caller: Caller, wanted: Wanted) -> BoxFuture<'_, Result<Settings, Failure>> {
        self.inner.settings(caller, wanted)
    }

    fn adopt_secrets(&self, caller: Caller, params: ()) -> BoxFuture<'_, Result<Vec<String>, Failure>> {
        self.inner.adopt_secrets(caller, params)
    }

    fn adopt_settings(&self, caller: Caller, values: BTreeMap<String, Value>) -> BoxFuture<'_, Result<Vec<String>, Failure>> {
        if self.refuse.load(Ordering::SeqCst) {
            return Box::pin(async { Err(Failure::new("busy", "settings are closing")) });
        }
        self.inner.adopt_settings(caller, values)
    }
}

fn importing(at: u64, legacy: Arc<RefusingLegacy>, fs: Arc<FakeFs>) -> Fake<OffWork> {
    Fake::<OffWork>::new()
        .manifest(CARGO)
        .at(at)
        .utc_offset(OFFSET_CN)
        .serve::<TimerV1>(Arc::new(FakeTimer::default()))
        .serve::<HolidaysV1>(Arc::new(FailingHolidays::fail(Failure::NOT_READY, "no calendar")))
        .serve::<IslandV1>(Arc::new(FakeIsland::default()))
        .serve::<LegacyV1>(legacy)
        .serve::<FsV1>(fs)
}

#[test]
fn settings_that_were_not_written_are_imported_on_the_next_start() {
    let at = utc_for_local(2026, 11, 19, 10, 30, OFFSET_CN);
    let legacy = Arc::new(RefusingLegacy { inner: FakeLegacy::default(), refuse: AtomicBool::new(true) });
    legacy.inner.set_home("C:/old/.fuyu");
    let fs = Arc::new(FakeFs::default());
    fs.put("C:/old/.fuyu/plugins-v3/data/@fuyu/off-work-countdown/config.json", br#"{"workEnd":"17:30"}"#);

    let mut fake = importing(at, legacy.clone(), fs.clone()).start();
    assert!(!fake.plugin().imported);
    assert!(legacy.inner.carried().is_empty());

    let saved = fake.stop();
    legacy.refuse.store(false, Ordering::SeqCst);
    let again = importing(at, legacy.clone(), fs).state(saved).start();
    assert!(again.plugin().imported);
    assert_eq!(legacy.inner.carried().get("workEnd"), Some(&json!("17:30")));
}

#[test]
fn a_full_holiday_cache_is_imported_up_to_its_limit() {
    let at = utc_for_local(2026, 11, 19, 10, 30, OFFSET_CN);
    let legacy = Arc::new(RefusingLegacy { inner: FakeLegacy::default(), refuse: AtomicBool::new(false) });
    legacy.inner.set_home("C:/old/.fuyu");
    let mut cache = serde_json::Map::new();
    for year in 2026..2038 {
        let start = days_from_civil(year, 1, 1);
        let days: Vec<Value> = (0..365)
            .map(|offset| {
                let (y, m, d) = civil_from_days(start + offset);
                json!({ "date": format_date_key(y, m, d), "name": "Break", "isOffDay": true })
            })
            .collect();
        cache.insert(year.to_string(), json!({ "year": year, "days": days }));
    }
    let raw = serde_json::to_vec(&Value::Object(cache)).unwrap();
    assert!(raw.len() < 512 * 1024);
    let fs = Arc::new(FakeFs::default());
    fs.put("C:/old/.fuyu/plugins-v3/data/@fuyu/off-work-countdown/holidays-cache.json", raw);

    let fake = importing(at, legacy, fs).start();
    assert!(fake.plugin().imported);
    assert_eq!(fake.plugin().holiday_years, (2026..2036).collect::<Vec<_>>());
    assert_eq!(fake.plugin().holidays.len(), 3650);
}

#[test]
fn days_are_worded_in_the_language_of_the_page_and_the_bar() {
    let saturday = utc_for_local(2026, 11, 21, 10, 0, OFFSET_CN);
    for (locale, page_clock, bar_clock) in [("zh-CN", "1天 23:00", "1天23时"), ("en", "1d 23:00", "1d 23h")] {
        let (fake, _, _, _) = base_fake(saturday);
        let mut fake = fake.locale(locale).start();
        assert!(fake.texts(&Surface::page(PAGE)).contains(&page_clock.to_owned()), "{locale}");
        assert!(fake.trail(BAR).expect("bar").name.ends_with(bar_clock), "{locale}");
    }

    let early = utc_for_local(2026, 11, 21, 9, 0, OFFSET_CN);
    for (locale, bar_clock) in [("zh-CN", "2天"), ("en", "2d")] {
        let (fake, _, _, _) = base_fake(early);
        let fake = fake.locale(locale).start();
        assert!(fake.trail(BAR).expect("bar").name.ends_with(bar_clock), "{locale}");
    }
}

#[test]
fn every_screen_passes_the_shared_checks() {
    let working = utc_for_local(2026, 11, 19, 10, 30, OFFSET_CN);
    let weekend = utc_for_local(2026, 11, 21, 10, 0, OFFSET_CN);
    let clock_out = utc_for_local(2026, 11, 19, 18, 0, OFFSET_CN);
    let page = Surface::page(PAGE);
    let bar = Surface::new(Point::Collapsed, BAR);
    for locale in LOCALES {
        for style in ["compact", "icon", "label"] {
            for at in [working, weekend] {
                let (fake, _, _, _) = base_fake(at);
                let mut fake = fake.locale(locale).setting("barStyle", style).setting("showEarnings", true).start();
                fake.audit(&page);
                fake.audit(&bar);
            }
        }

        let (fake, _, _, _) = base_fake(clock_out);
        let mut fake = fake.locale(locale).setting("offWorkBubble", true).start();
        fake.audit(&Surface::new(Point::Banner, BANNER));

        let (fake, _, _, _) = base_fake(working);
        let mut fake = fake.locale(locale).setting("workStart", "09:00").setting("workEnd", "09:00").start();
        fake.audit(&page);
    }
}

#[test]
fn the_percentage_stays_on_one_line_beside_the_bar_that_takes_the_rest() {
    let at = utc_for_local(2026, 11, 19, 8, 0, OFFSET_CN);
    let (fake, _, _, _) = base_fake(at);
    let mut fake = fake.start();
    let Node::Stack(root) = fake.render(&Surface::page(PAGE)) else { panic!("expected column") };
    let Node::Stack(hero) = &root.children[0] else { panic!("expected hero card") };
    let Some(Node::Stack(line)) = hero.children.last() else { panic!("expected the progress line") };
    assert!(line.across);
    let [Node::Stack(holder), Node::Text(percent)] = line.children.as_slice() else { panic!("expected bar then percentage") };
    assert!(holder.grow);
    assert!(matches!(holder.children.as_slice(), [Node::Progress(_)]));
    assert_eq!(percent.plain(), "0%");
    assert_eq!(percent.lines, 1);
    assert!(!percent.grow);
}
