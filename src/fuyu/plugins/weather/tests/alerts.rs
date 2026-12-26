mod world;

use serde_json::{Value, json};
use weather::model::{Current, Forecast, Hour, Rain, Soon, beaufort, extreme_of, is_quiet, rain_of};
use weather::shelf::Shelf;
use weather::{BANNER_EXTREME, BANNER_RAIN, PAGE};
use world::{MINUTE, NOW, World, abroad, city, due, open_meteo, settings_now, state};

const HOUR: i64 = 3_600_000;

fn rainy(at: usize, mm: f64) -> Value {
    let mut body = open_meteo(24, 7);
    body["minutely_15"]["precipitation"][at] = json!(mm);
    body
}

fn quiet_until(fake: &fuyu_plugin::fake::Fake<weather::Weather>) -> i64 {
    fake.plugin().entries["48.8566,2.3522"].rain_quiet - NOW as i64
}

#[test]
fn rain_is_told_once_and_the_quiet_time_outlives_a_restart() {
    let world = World::sunny();
    world.net.body("/v1/forecast", &rainy(3, 0.1));
    let mut fake = world.fake().state(abroad()).setting("rainAlert", true).start();
    let banner = fake.banner(BANNER_RAIN).expect("a banner");
    assert!(banner.body.contains("Paris") && banner.body.contains("16:45"), "{}", banner.body);
    assert_eq!(banner.ttl_ms, 10_000);
    assert_eq!(quiet_until(&fake), 3 * HOUR);
    let saved = fake.stop();
    let mut again = world.fake().state(saved).setting("rainAlert", true).start();
    again.command("refresh");
    assert!(again.banner(BANNER_RAIN).is_none());
    again.pass(3 * 60 * MINUTE + 1);
    again.command("refresh");
    assert!(again.banner(BANNER_RAIN).is_some());
}

#[test]
fn rain_too_far_off_or_too_light_or_unwanted_says_nothing() {
    for (body, wanted, lead) in [(rainy(5, 2.0), true, 60), (rainy(1, 0.05), true, 60), (rainy(1, 2.0), false, 60)] {
        let world = World::sunny();
        world.net.body("/v1/forecast", &body);
        let fake = world.fake().state(abroad()).setting("rainAlert", wanted).setting("rainLeadMinutes", lead).start();
        assert!(fake.banner(BANNER_RAIN).is_none());
    }
}

#[test]
fn rain_that_already_falls_only_holds_the_alert_back() {
    let world = World::sunny();
    let mut body = rainy(1, 2.0);
    body["current"]["precipitation"] = json!(0.4);
    world.net.body("/v1/forecast", &body);
    let mut fake = world.fake().state(abroad()).setting("rainAlert", true).start();
    assert!(fake.banner(BANNER_RAIN).is_none());
    assert_eq!(quiet_until(&fake), HOUR);

    let world = World::sunny();
    world.net.body("/v1/forecast", &rainy(1, 2.0));
    fake = world.fake().state(abroad()).setting("rainAlert", true).start();
    world.net.body("/v1/forecast", &body);
    fake.command("refresh");
    assert_eq!(quiet_until(&fake), 3 * HOUR, "never shortened");
}

#[test]
fn quiet_hours_say_nothing_and_leave_the_alert_for_later() {
    let world = World::sunny();
    let mut body = rainy(1, 2.0);
    body["current"]["weather_code"] = json!(95);
    world.net.body("/v1/forecast", &body);
    let settings = [
        ("rainAlert", json!(true)),
        ("extremeAlert", json!(true)),
        ("quietHours", json!(true)),
        ("quietStart", json!("15:00")),
        ("quietEnd", json!("16:01")),
    ];
    let mut fake = world.fake().state(abroad());
    for (key, value) in &settings {
        fake = fake.setting(key, value.clone());
    }
    let mut fake = fake.start();
    assert!(fake.banner(BANNER_RAIN).is_none() && fake.banner(BANNER_EXTREME).is_none());
    assert_eq!(fake.plugin().entries["48.8566,2.3522"].rain_quiet, 0);
    fake.pass(MINUTE);
    fake.command("refresh");
    assert!(fake.banner(BANNER_RAIN).is_some() && fake.banner(BANNER_EXTREME).is_some());

    let minutes = |clock: i64| clock * 60_000;
    assert!(is_quiet(minutes(23 * 60), "22:00", "07:00") && is_quiet(minutes(60), "22:00", "07:00"));
    assert!(!is_quiet(minutes(7 * 60), "22:00", "07:00") && !is_quiet(minutes(60), "07:00", "07:00"));
}

#[test]
fn only_the_first_city_raises_alerts_and_a_click_opens_the_page() {
    let world = World::sunny();
    world.net.body("latitude=35", &rainy(1, 2.0));
    let mut cities = state(&[city("48.8566,2.3522", "Paris", "FR"), city("35.0000,139.0000", "Tokyo", "JP")]);
    cities["active"] = json!("35.0000,139.0000");
    let mut fake = world.fake().state(cities).setting("rainAlert", true).start();
    assert!(fake.plugin().entries.has("35.0000,139.0000"));
    assert!(fake.banner(BANNER_RAIN).is_none());
    world.net.body("latitude=48", &rainy(1, 2.0));
    fake.command("refresh");
    let banner = fake.banner(BANNER_RAIN).expect("a banner");
    let surface = fuyu_plugin::Surface::new(fuyu_plugin::Point::Banner, BANNER_RAIN);
    fake.audit(&surface);
    fake.act(&surface, fuyu_plugin::api::UserAct::new(banner.on).with_list(None).with_row(None).with_value(None));
    assert_eq!(world.island.asked(), [Some(PAGE.to_owned())]);
}

#[test]
fn hazards_are_ranked_and_each_kind_rests_on_its_own() {
    let hour = |time: &str, code: u16, wind: f64| Hour { time: time.into(), code, wind: Some(wind), ..Hour::default() };
    let forecast = Forecast {
        now: "2027-01-15T16:20".into(),
        current: Current { code: 65, wind: 70.0, ..Current::default() },
        hourly: vec![hour("2027-01-15T16:00", 95, 0.0), hour("2027-01-15T18:00", 66, 0.0), hour("2027-01-15T23:00", 1, 0.0)],
        ..Forecast::default()
    };
    let mut quiet = Shelf::default();
    let mut order = Vec::new();
    while let Some(found) = extreme_of(&forecast, 5, &quiet) {
        quiet.put(found.kind, 6);
        order.push((found.kind, found.now, found.wind));
    }
    assert_eq!(order, [("freezing", false, None), ("heavyRain", true, None), ("highWind", true, Some(70.0))]);
    assert!(extreme_of(&forecast, 6, &quiet).is_some());
    assert_eq!([beaufort(0.5), beaufort(61.9), beaufort(62.0), beaufort(130.0)], [0, 7, 8, 12]);
}

#[test]
fn a_hazard_is_told_with_its_wind_and_does_not_repeat_within_six_hours() {
    let world = World::sunny();
    let mut body = open_meteo(24, 7);
    body["current"]["wind_speed_10m"] = json!(75.0);
    world.net.body("/v1/forecast", &body);
    let mut fake = world.fake().state(abroad()).setting("extremeAlert", true).setting("windUnit", "bft").start();
    let banner = fake.banner(BANNER_EXTREME).expect("a banner");
    assert!(banner.body.contains("9 级"), "{}", banner.body);
    assert_eq!(banner.ttl_ms, 12_000);
    fake.close_banner(BANNER_EXTREME, fuyu_plugin::api::Closed::Dismissed);
    for _ in 0..2 {
        fake.pass(30 * MINUTE);
        due(&mut fake, "refresh");
    }
    assert_eq!(fake.plugin().entries["48.8566,2.3522"].extreme_quiet["highWind"], NOW as i64 + 6 * HOUR);
    settings_now(&mut fake, &[("extremeAlert", json!(false))]);
}

#[test]
fn the_lead_time_is_counted_on_the_clock_of_the_rain() {
    let soon = |time: &str, mm: f64| Soon { time: time.into(), mm };
    let mut forecast = Forecast {
        now: "2027-01-15T16:00".into(),
        soon: vec![soon("2027-01-15T17:00", 0.1), soon("2027-01-15T17:15", 3.0)],
        ..Forecast::default()
    };
    assert_eq!(rain_of(&forecast, 60), Rain::Coming("2027-01-15T17:00".into()));
    assert_eq!(rain_of(&forecast, 30), Rain::None);
    forecast.current.mm = 0.1;
    assert_eq!(rain_of(&forecast, 30), Rain::Raining);
}
