mod world;

use fuyu_plugin::fake::Fake;
use serde_json::{Value, json};
use weather::Weather;
use weather::model::{City, Entry, Forecast, Hour, Problem, Source, source_chain};
use weather::nmc;
use world::{HANGZHOU, LOCAL, NOW, Reply, World, abroad, city, has, open_meteo, page, state};

fn entry(fake: &Fake<Weather>) -> &Entry {
    let weather = fake.plugin();
    weather.entries.get(&weather.active_city().unwrap().id).expect("a forecast")
}

fn hangzhou() -> Value {
    let mut home = city(HANGZHOU, "杭州", "CN");
    home["nmcStationId"] = json!("58457");
    state(&[home])
}

fn nmc_answer() -> Value {
    let day = |date: &str, warm: &str, cold: &str, info: &str| {
        json!({ "date": date, "precipitation": 4, "day": { "weather": { "info": info, "temperature": warm } },
            "night": { "weather": { "info": "多云", "temperature": cold } } })
    };
    json!({ "data": {
        "real": {
            "publish_time": "2027-01-15 15:35",
            "weather": { "temperature": 9.1, "feelst": 7.7, "humidity": 9999, "rain": 0.0, "info": "晴" },
            "wind": { "speed": 2.5 },
            "sunriseSunset": { "sunrise": "2027-01-15 06:55", "sunset": "2027-01-15 17:20" }
        },
        "predict": { "detail": [
            day("2027-01-14", "1", "0", "晴"), day("2027-01-15", "9999", "3", "9999"), day("2027-01-16", "11", "4", "小雨")
        ] }
    } })
}

#[test]
fn open_meteo_drops_past_hours_and_items_without_data() {
    let world = World::default();
    let mut body = open_meteo(24, 7);
    body["hourly"]["temperature_2m"][17] = Value::Null;
    body["daily"]["weather_code"][2] = Value::Null;
    world.net.body("/v1/forecast", &body);
    let fake = world.fake().state(abroad()).start();
    let found = entry(&fake);
    assert_eq!(found.source, Some(Source::OpenMeteo));
    assert_eq!(found.forecast.now, LOCAL);
    assert_eq!(found.forecast.hourly[0].time, LOCAL);
    assert_eq!(found.forecast.hourly[1].time, "2027-01-15T18:00");
    assert_eq!(found.forecast.daily.len(), 6);
    assert_eq!(found.forecast.current.uv, Some(3.2));
    let asked = &world.net.asked()[0];
    assert!(asked.url.contains("latitude=48.8566&longitude=2.3522") && asked.url.contains("forecast_days=7"));
    assert!(asked.headers.iter().any(|(name, value)| name == "User-Agent" && value.starts_with("FuyuWeather/")));
    assert_eq!(asked.total_timeout_ms, 12_000);
}

#[test]
fn a_source_without_a_temperature_is_a_failed_source() {
    let world = World::sunny();
    let mut body = open_meteo(24, 7);
    body["current"]["temperature_2m"] = Value::Null;
    world.net.body("/v1/forecast", &body);
    world.net.offline();
    world.net.body("/v1/forecast", &body);
    let mut fake = world.fake().state(abroad()).start();
    assert_eq!(world.net.hosts(), ["api.open-meteo.com", "api.met.no", "wttr.in", "api.open-meteo.com"]);
    assert!(has(&fake.texts(&page()), "没能获取天气"));
}

#[test]
fn nmc_keeps_its_own_numbers_and_takes_the_rest_from_the_cma_model() {
    let world = World::sunny();
    world.net.body("rest/weather?stationid=58457", &nmc_answer());
    let fake = world.fake().state(hangzhou()).start();
    let found = entry(&fake);
    assert_eq!((found.source, found.fell_back), (Some(Source::Nmc), false));
    let forecast = &found.forecast;
    assert_eq!((forecast.current.temp, forecast.current.humidity, forecast.current.wind), (9.1, 0.0, 9.0));
    assert_eq!(forecast.now, LOCAL, "the clock belongs to the rain");
    assert_eq!((forecast.hourly.len(), forecast.soon.len()), (24, 8));
    assert_eq!(forecast.daily.len(), 7);
    assert_eq!((forecast.daily[0].min, forecast.daily[0].max, forecast.daily[0].code), (3.0, 3.0, 2));
    assert_eq!((forecast.daily[1].min, forecast.daily[1].max, forecast.daily[1].pop), (4.0, 11.0, 60.0));
    assert_eq!(forecast.daily[2].max, 14.0);
    let asked = world.net.asked();
    assert!(asked[0].headers.contains(&("Referer".to_owned(), "https://www.nmc.cn/".to_owned())));
    assert!(asked[1].url.contains("models=cma_grapes_global"));
}

#[test]
fn nmc_finds_its_station_once_and_the_city_remembers_it() {
    let world = World::sunny();
    world.net.body("rest/weather?stationid=57707", &nmc_answer());
    world.net.body("rest/province", &json!([{ "code": "AHI", "name": "海南省" }, { "code": "AGZ", "name": "贵州省" }]));
    world.net.body("rest/province/AGZ", &json!([{ "code": "57816", "city": "贵阳" }, { "code": "57707", "city": "镇远" }]));
    let mut home = city("27.0500,108.4200", "镇远县", "CN");
    home["region"] = json!("贵州");
    let mut fake = world.fake().state(state(&[home])).start();
    assert_eq!(fake.plugin().cities[0].nmc_station_id, "57707");
    world.net.forget();
    fake.command("refresh");
    assert_eq!(world.net.count("province"), 0);
    assert_eq!(world.net.count("stationid=57707"), 1);
}

#[test]
fn nmc_words_become_codes() {
    let read = |info: &str| nmc::code_of(info);
    assert_eq!([read("晴"), read("多云"), read("阴"), read("雷阵雨"), read("雷阵雨伴有冰雹")], [0, 2, 3, 95, 96]);
    assert_eq!([read("大暴雨"), read("小雨"), read("阵雪"), read("冻雨"), read("浮尘"), read("")], [65, 61, 85, 66, 45, 2]);
    assert!(nmc::read(&json!({ "data": { "real": { "weather": { "temperature": 9999 } } } })).is_err());
}

#[test]
fn the_cma_model_is_filled_from_the_usual_one() {
    let world = World::default();
    world.net.body("/v1/forecast", &open_meteo(24, 15));
    let mut short = open_meteo(6, 4);
    short["daily"]["uv_index_max"] = json!([null, null, null, null]);
    short["daily"]["temperature_2m_max"][0] = json!(20);
    world.net.body("models=cma", &short);
    let fake = world.fake().state(hangzhou()).setting("weatherSource", "open-meteo-cma").setting("forecastDays", 15).start();
    let forecast = &entry(&fake).forecast;
    assert_eq!((forecast.daily.len(), forecast.hourly.len()), (15, 24));
    assert_eq!((forecast.daily[0].max, forecast.daily[0].uv_max), (20.0, Some(4.0)));
    assert_eq!(world.net.count("open-meteo"), 2);
}

fn metno() -> Value {
    let point = |time: &str, temp: f64, symbol: &str, mm: f64| {
        json!({ "time": time, "data": {
            "instant": { "details": { "air_temperature": temp, "relative_humidity": 80.0, "wind_speed": 5.0 } },
            "next_1_hours": { "summary": { "symbol_code": symbol }, "details": { "precipitation_amount": mm } }
        } })
    };
    json!({ "properties": { "timeseries": [
        point("2027-01-15T08:00:00Z", 4.0, "partlycloudy_day", 0.0),
        point("2027-01-15T09:00:00Z", 6.0, "lightrainshowers_day", 0.4),
        point("2027-01-15T15:00:00Z", 2.0, "clearsky_night", 0.0),
        point("2027-01-15T16:00:00Z", 1.0, "heavysnow", 3.0)
    ] } })
}

#[test]
fn metno_is_read_in_the_local_time_of_the_place() {
    let world = World::default();
    world.net.body("api.met.no", &metno());
    let mut home = city(HANGZHOU, "杭州", "CN");
    home["timezone"] = json!("");
    let fake = world.fake().state(state(&[home])).setting("weatherSource", "metno").start();
    let forecast = &entry(&fake).forecast;
    assert_eq!(forecast.now, LOCAL);
    assert_eq!((forecast.current.wind, forecast.current.code, forecast.current.day), (18.0, 2, 1));
    assert!(forecast.current.feels < 4.0, "wind chill");
    assert_eq!((forecast.hourly[1].code, forecast.hourly[1].pop), (80, 55.0));
    assert_eq!(forecast.hourly[2].day, 0);
    let days: Vec<_> = forecast.daily.iter().map(|day| (day.date.as_str(), day.min, day.max, day.code)).collect();
    assert_eq!(days, [("2027-01-15", 2.0, 6.0, 80), ("2027-01-16", 1.0, 1.0, 75)]);

    let mut paris = city("48.8566,2.3522", "Paris", "FR");
    paris["timezone"] = json!("Europe/Paris");
    let fake = world.fake().state(state(&[paris])).setting("weatherSource", "metno").start();
    assert_eq!(entry(&fake).forecast.now, "2027-01-15T09:00");
}

#[test]
fn wttr_is_read_at_the_time_seen_there() {
    let world = World::default();
    let slot = |time: &str, code: &str, rain: &str| {
        json!({ "time": time, "tempC": "7", "weatherCode": code, "chanceofrain": rain, "windspeedKmph": "11", "uvIndex": "2", "precipMM": "0.3" })
    };
    world.net.body("wttr.in/48.8566,2.3522?format=j1", &json!({
        "current_condition": [{ "temp_C": "8", "FeelsLikeC": "5", "humidity": "70", "windspeedKmph": "14", "weatherCode": "296",
            "precipMM": "0.2", "uvIndex": "1", "localObsDateTime": "2027-01-15 12:40 PM" }],
        "weather": [{ "date": "2027-01-15", "maxtempC": "9", "mintempC": "3", "uvIndex": "2",
            "astronomy": [{ "sunrise": "08:35 AM", "sunset": "05:25 PM" }],
            "hourly": [slot("0", "113", "0"), slot("1200", "116", "10"), slot("1500", "389", "80")] }]
    }));
    let fake = world.fake().state(abroad()).setting("weatherSource", "wttr").start();
    let forecast = &entry(&fake).forecast;
    assert_eq!(forecast.now, "2027-01-15T12:40");
    assert_eq!((forecast.current.temp, forecast.current.code, forecast.current.mm), (8.0, 61, 0.2));
    assert_eq!(forecast.hourly.iter().map(|hour| hour.time.as_str()).collect::<Vec<_>>(), ["2027-01-15T12:00", "2027-01-15T15:00"]);
    let day = &forecast.daily[0];
    assert_eq!((day.code, day.pop), (95, 80.0));
    assert_eq!((day.sunrise.as_deref(), day.sunset.as_deref()), (Some("2027-01-15T08:35"), Some("2027-01-15T17:25")));
}

#[test]
fn sources_are_tried_in_the_right_order() {
    use Source::{Metno, Nmc, OpenMeteo, OpenMeteoCma, Wttr};
    let home = City { country_code: "CN".into(), ..City::default() };
    let seoul = City { country_code: "KR".into(), name: "首尔".into(), latitude: Some(37.5), longitude: Some(127.0), ..City::default() };
    let unnamed = City { name: "杭州".into(), latitude: Some(30.2), longitude: Some(120.1), ..City::default() };
    let china = [Nmc, OpenMeteoCma, Metno, OpenMeteo, Wttr];
    assert_eq!(source_chain(None, &home, false), china);
    assert_eq!(source_chain(None, &unnamed, true), china);
    assert_eq!(source_chain(None, &seoul, true), [OpenMeteo, Metno, Wttr, OpenMeteoCma]);
    assert_eq!(source_chain(Some(Wttr), &seoul, true), [Wttr, OpenMeteo, Metno, OpenMeteoCma]);
    assert_eq!(source_chain(Some(Wttr), &seoul, false), [Wttr]);
}

#[test]
fn a_chosen_source_that_fails_says_who_stepped_in() {
    let world = World::sunny();
    world.net.on("wttr.in", Reply::Fail("timeout"));
    let mut fake = world.fake().state(abroad()).setting("weatherSource", "wttr").start();
    assert_eq!(world.net.hosts(), ["wttr.in", "api.open-meteo.com"]);
    assert!(entry(&fake).fell_back);
    assert!(has(&fake.texts(&page()), "数据来源：Open-Meteo（已自动切换）"));

    let world = World::sunny();
    world.net.on("wttr.in", Reply::Fail("timeout"));
    let mut fake = world.fake().state(abroad()).setting("weatherSource", "wttr").setting("autoFallback", false).start();
    assert_eq!(world.net.hosts(), ["wttr.in"]);
    assert!(has(&fake.texts(&page()), "连不上数据源"));
}

#[test]
fn air_quality_is_only_asked_for_when_wanted_and_never_costs_the_forecast() {
    let world = World::sunny();
    world.fake().state(abroad()).start();
    assert_eq!(world.net.count("air-quality"), 0);
    let mut fake = world.fake().state(abroad()).setting("showAqi", true).start();
    assert_eq!(world.net.count("air-quality"), 1);
    assert_eq!(entry(&fake).aqi, None);
    assert!(fake.plugin().problems.all().is_empty());
    world.net.body("air-quality", &json!({ "current": { "us_aqi": 42.4 } }));
    fake.command("refresh");
    assert_eq!(entry(&fake).aqi, Some(42.0));
    assert!(has(&fake.texts(&page()), "空气 42 优"));
    world.net.on("air-quality", Reply::Status(500));
    fake.command("refresh");
    assert_eq!(entry(&fake).aqi, Some(42.0));
}

#[test]
fn a_city_known_by_name_only_is_looked_up_first() {
    let world = World::sunny();
    world.net.body("geocoding-api", &json!({ "results": [
        { "name": "Paris", "admin1": "Île-de-France", "country": "France", "country_code": "FR", "timezone": "Europe/Paris",
          "latitude": 48.85341, "longitude": 2.3488 }
    ] }));
    world.net.body("photon", &json!({ "features": [] }));
    let named = json!({ "id": "query:paris", "query": "paris", "name": "paris" });
    let fake = world.fake().state(state(std::slice::from_ref(&named))).start();
    let weather = fake.plugin();
    assert_eq!((weather.cities[0].id.as_str(), weather.active.as_str()), ("48.8534,2.3488", "48.8534,2.3488"));
    assert_eq!(weather.cities[0].timezone, "Europe/Paris");
    assert!(weather.entries.has("48.8534,2.3488"));

    let world = World::sunny();
    world.net.body("geocoding-api", &json!({}));
    world.net.body("photon", &json!({ "features": [] }));
    let mut fake = world.fake().state(state(&[named])).start();
    assert!(matches!(fake.plugin().problems["query:paris"], Problem::NoPlace(_)));
    assert!(!world.timer.set_ids().contains(&"retry".to_owned()));
    assert!(has(&fake.texts(&page()), "paris"));
}

#[test]
fn a_cache_from_last_night_loses_what_is_over() {
    let hour = |time: &str| Hour { time: time.into(), ..Hour::default() };
    let day = |date: &str| weather::model::Day { date: date.into(), ..Default::default() };
    let kept = Forecast {
        now: "2027-01-14T22:10".into(),
        hourly: vec![hour("2027-01-14T22:00"), hour("2027-01-15T07:00"), hour("2027-01-15T08:00")],
        daily: vec![day("2027-01-14"), day("2027-01-15")],
        ..Forecast::default()
    };
    let left = kept.after(9 * 3_600_000 + 5 * 60_000);
    assert_eq!(left.hourly.len(), 2);
    assert_eq!(left.daily[0].date, "2027-01-15");
    assert_eq!(kept.after(30_000), kept);
    assert_eq!(kept.after(-(NOW as i64)), kept);
}
