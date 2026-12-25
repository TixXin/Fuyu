mod world;

use fuyu_plugin::fake::Fake;
use serde_json::{Value, json};
use weather::Weather;
use weather::model::Source;
use world::{CARGO, HANGZHOU, NOW, World, city, cities, due, has, open_meteo, page};

const HOME: &str = "C:/Users/me/AppData/Roaming/com.tixxin.fuyu";
const FOLDER: &str = "plugins-v3/data/@fuyu/weather";

fn put(world: &World, name: &str, text: &str) {
    world.legacy.set_home(HOME);
    world.fs.put(&format!("{HOME}/{FOLDER}/{name}"), text.to_owned());
}

fn cached(at: u64, units: &str) -> Value {
    json!({
        "city": "杭州", "units": units, "sourceUsed": "nmc", "fetchedAt": at, "fallbackFrom": null,
        "aqi": { "usAqi": 60 }, "rainQuietUntil": NOW + 5, "extremeQuietUntil": { "storm": NOW + 6 },
        "forecast": {
            "now": "2027-01-15T16:00",
            "current": { "temp": 50.0, "feels": 41.0, "humidity": 40, "wind": 3, "code": 1, "day": 1, "mm": 0 },
            "hourly": [{ "time": "2027-01-15T16:00", "temp": 32.0, "pop": 0, "code": 1, "day": 1 }],
            "daily": [{ "date": "2027-01-15", "code": 1, "max": 68.0, "min": 32.0, "pop": 0, "sunrise": null, "sunset": null }],
            "soon": [{ "time": "2027-01-15T16:00", "mm": 0 }]
        }
    })
}

#[test]
fn cities_settings_and_cache_come_along_once() {
    let world = World::sunny();
    let config = json!({
        "version": 3, "cities": [city(HANGZHOU, "杭州", "CN"), city("48.8566,2.3522", "Paris", "FR"), city(HANGZHOU, "又一个", "CN")],
        "activeCityId": "48.8566,2.3522", "sample": false, "units": "fahrenheit", "windUnit": "furlongs", "hours": 12,
        "refreshMinutes": 45, "showOnBar": true, "quietStart": "7:05", "showAqi": "yes"
    });
    put(&world, "config.json", &format!("\u{feff}{config}"));
    put(&world, "cache.json", &json!({ "version": 2, "entries": { HANGZHOU: cached(NOW, "fahrenheit") } }).to_string());
    let mut fake = world.fake().start();
    let weather = fake.plugin();
    assert!(weather.imported && !weather.sample);
    assert_eq!(weather.cities.iter().map(|city| city.name.as_str()).collect::<Vec<_>>(), ["杭州", "Paris"]);
    assert_eq!(weather.active, "48.8566,2.3522");
    let kept = &weather.entries[HANGZHOU];
    assert_eq!((kept.forecast.current.temp, kept.forecast.daily[0].max, kept.forecast.hourly[0].temp), (10.0, 20.0, 0.0));
    assert_eq!((kept.source, kept.aqi, kept.rain_quiet), (Some(Source::Nmc), None, NOW as i64 + 5));
    assert_eq!(kept.extreme_quiet["storm"], NOW as i64 + 6);
    assert_eq!(world.net.count("latitude=30"), 0, "the cache is still fresh");
    let carried = world.legacy.carried();
    assert_eq!((carried["units"].clone(), carried["hours"].clone()), (json!("fahrenheit"), json!(12)));
    assert_eq!((carried["refreshMinutes"].clone(), carried["quietStart"].clone()), (json!(45), json!("07:05")));
    assert!(!carried.contains_key("windUnit") && !carried.contains_key("showAqi") && !carried.contains_key("rainAlert"));

    let saved = fake.stop();
    put(&world, "config.json", "{}");
    assert_eq!(world.fake().state(saved).start().plugin().cities.len(), 2);
}

#[test]
fn the_first_version_had_one_city_and_its_alerts_on() {
    let world = World::sunny();
    world.net.offline();
    put(&world, "config.json", &json!({ "city": "杭州", "rainAlert": false }).to_string());
    put(&world, "cache.json", &cached(NOW - 90_000_000, "celsius").to_string());
    let fake = world.fake().start();
    let weather = fake.plugin();
    assert_eq!(weather.cities[0].id, "query:杭州");
    assert_eq!(weather.entries["query:杭州"].forecast.current.temp, 50.0);
    let carried = world.legacy.carried();
    assert_eq!((carried["showOnBar"].clone(), carried["rainAlert"].clone()), (json!(true), json!(false)));

    let world = World::sunny();
    put(&world, "config.json", &json!({ "city": "", "showOnBar": true }).to_string());
    let fake = world.fake().start();
    assert!(fake.plugin().cities.is_empty() && !fake.plugin().sample);
    assert!(!world.legacy.carried().contains_key("showOnBar"));
}

#[test]
fn a_broken_file_uses_its_backup_and_two_broken_ones_give_no_sample() {
    let world = World::sunny();
    put(&world, "config.json", "{ broken");
    put(&world, "config.json.bak", &json!({ "version": 3, "cities": [city(HANGZHOU, "杭州", "CN")] }).to_string());
    assert_eq!(world.fake().start().plugin().cities[0].name, "杭州");

    let world = World::sunny();
    put(&world, "config.json", "{ broken");
    put(&world, "config.json.bak", "[]");
    let mut fake = world.fake().start();
    assert!(fake.plugin().imported && fake.plugin().cities.is_empty());
    assert!(world.net.asked().is_empty());
    assert!(has(&fake.texts(&page()), "还没有设置城市"));
    fake.click(&page(), "载入示例城市");
    assert!(fake.plugin().sample);
}

#[test]
fn a_file_that_cannot_be_read_right_now_is_tried_again_and_keeps_new_cities() {
    let world = World::sunny();
    put(&world, "config.json", &json!({ "version": 3, "cities": [city(HANGZHOU, "杭州", "CN")] }).to_string());
    let mut fake = Fake::<Weather>::new()
        .manifest(CARGO)
        .at(NOW)
        .utc_offset(480)
        .serve::<fuyu_system_net::net::NetV1>(world.net.clone())
        .serve::<fuyu_system_base::timer::TimerV1>(world.timer.clone())
        .serve::<fuyu_system_legacy::LegacyV1>(world.legacy.clone())
        .start();
    let call = fake.calls().iter().find(|call| call.service == "fs/v1").expect("a read").id;
    fake.fail(call, "busy", "locked by another program");
    assert!(fake.plugin().unreadable && fake.plugin().cities.is_empty());
    assert_eq!(world.timer.set_for("old"), Some(15_000));
    let said = fake.texts(&page());
    assert!(has(&said, "还没有设置城市") && !has(&said, "载入示例城市"));

    world.net.body("geocoding-api", &json!({ "results": [
        { "name": "Paris", "country": "France", "country_code": "FR", "latitude": 48.8566, "longitude": 2.3522 }] }));
    fake.submit(&cities(), "search", "Paris");
    fake.tap(&cities(), "found:48.8566,2.3522");
    assert_eq!(fake.plugin().cities.len(), 1);
    let saved = fake.stop();
    let mut again = world.fake().state(saved).start();
    let names = |fake: &Fake<Weather>| fake.plugin().cities.iter().map(|city| city.name.clone()).collect::<Vec<_>>();
    assert_eq!(names(&again), ["Paris", "杭州"]);
    assert_eq!(again.plugin().active, "48.8566,2.3522");
    assert!(again.plugin().imported);
    due(&mut again, "old");
    assert_eq!(names(&again).len(), 2);
}

#[test]
fn a_new_user_gets_a_sample_in_their_language_until_they_choose() {
    for (locale, name) in [("zh-CN", "杭州"), ("en", "San Francisco")] {
        let world = World::sunny();
        let mut fake = world.fake().locale(locale).start();
        assert!(fake.plugin().sample);
        assert_eq!(fake.plugin().cities[0].name, name);
        assert_eq!(fake.plugin().entries.all().len(), 1);
        world.net.body("geocoding-api", &json!({ "results": [
            { "name": "Paris", "country": "France", "country_code": "FR", "latitude": 48.8566, "longitude": 2.3522 }] }));
        let saved = fake.stop();
        let other = if locale == "en" { "zh-CN" } else { "en" };
        let mut fake = world.fake().locale(other).state(saved).start();
        assert_ne!(fake.plugin().cities[0].name, name);
        fake.submit(&cities(), "search", "Paris");
        fake.tap(&cities(), "found:48.8566,2.3522");
        assert!(!fake.plugin().sample);
        assert_eq!(fake.plugin().cities.len(), 1);
    }
}

#[test]
fn old_files_are_only_read() {
    let world = World::sunny();
    world.net.body("/v1/forecast", &open_meteo(24, 7));
    put(&world, "config.json", &json!({ "version": 3, "cities": [city(HANGZHOU, "杭州", "CN")] }).to_string());
    let fake = world.fake().start();
    assert!(fake.calls().iter().filter(|call| call.service == "fs/v1").all(|call| call.method == "read"));
}
