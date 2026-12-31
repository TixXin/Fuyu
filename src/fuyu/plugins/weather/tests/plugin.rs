mod world;

use std::collections::BTreeSet;

use fuyu_plugin::api::{Inbound, UserAct, raw};
use fuyu_plugin::fake::{Fake, LOCALES, assert_texts};
use fuyu_plugin::view::{Action, Node};
use fuyu_plugin::{Plugin, Point, Surface};
use fuyu_system_base::timer::{Now, TimerV1};
use fuyu_system_net::net::{Chunk, NetV1, Validators};
use serde_json::{Value, json};
use weather::model::{Kind, Main, SourceFailure, main_problem, source_chain, uv_key};
use weather::{Act, BAR, Weather};
use world::{
    CARGO, HANGZHOU, MINUTE, NOW, Reply, World, abroad, cities, city, due, has, open_meteo, page, render_in_frame, settings_now, state, widget,
};

const PARIS: &str = "48.8566,2.3522";
const TOKYO: &str = "35.0000,139.0000";

fn two() -> Value {
    state(&[city(PARIS, "Paris", "FR"), city(TOKYO, "Tokyo", "JP")])
}

fn names(fake: &Fake<Weather>) -> Vec<String> {
    fake.plugin().cities.iter().map(|city| city.name.clone()).collect()
}

fn pick(fake: &mut Fake<Weather>, id: &str) {
    fake.act(&page(), UserAct::new(Action::of(&Act::Pick)).with_list(None).with_row(None).with_value(Some(json!(id))));
}

#[test]
fn every_text_the_code_asks_for_exists() {
    assert_texts(Weather::TEXT);
    let mut keys = BTreeSet::new();
    let mut section = "";
    for line in Weather::TEXT.zh.lines() {
        if let Some(name) = line.strip_prefix('[') {
            section = name.trim_end_matches(']');
        } else if let Some((key, _)) = line.split_once(" = ") {
            keys.insert(format!("{section}.{key}"));
        }
    }
    let mut wanted: Vec<String> = Vec::new();
    for code in [
        include_str!("../src/lib.rs"),
        include_str!("../src/manage.rs"),
        include_str!("../src/model.rs"),
        include_str!("../src/page.rs"),
        include_str!("../src/say.rs"),
        include_str!("../src/widget.rs"),
    ] {
        let sections = ["page", "bar", "stat", "aqi", "uv", "source", "problem", "city", "alert", "cond"];
        let quoted = code.split('"').skip(1).step_by(2).filter(|text| !text.contains(['{', ' ', '/']) && !text.ends_with('.'));
        wanted.extend(quoted.filter(|text| text.split_once('.').is_some_and(|(at, _)| sections.contains(&at))).map(str::to_owned));
    }
    wanted.extend((0..7).map(|day| format!("weekday.d{day}")));
    wanted.extend((0..100).filter(|code| weather::model::is_known(*code)).flat_map(|code| [format!("cond.s{code}"), format!("cond.l{code}")]));
    for name in ["offline", "unreachable", "blocked", "failed", "searchOffline", "searchUnreachable", "searchBlocked", "searchFailed"] {
        wanted.extend([format!("problem.{name}Short"), format!("problem.{name}Hint")]);
    }
    wanted.extend(["storm", "freezing", "heavySnow", "heavyRain", "highWind"].map(|kind| format!("alert.{kind}")));
    let missing: Vec<_> = wanted.iter().filter(|key| !keys.contains(*key)).collect();
    assert!(wanted.len() > 100 && missing.is_empty(), "{missing:?}");
}

fn column<'a>(node: &'a Value, id: &str) -> Option<&'a Value> {
    match node {
        Value::Object(map) if map.get("id").and_then(Value::as_str) == Some(id) && map.contains_key("title") => Some(node),
        Value::Object(map) => map.values().find_map(|inner| column(inner, id)),
        Value::Array(all) => all.iter().find_map(|inner| column(inner, id)),
        _ => None,
    }
}

#[test]
fn a_long_condition_in_the_week_stays_on_one_line() {
    let mut fake = World::sunny().fake().state(abroad()).start();
    let drawn = serde_json::to_value(fake.render(&page())).unwrap();
    let weather = column(&drawn, "weather").unwrap();
    assert!(weather["least"].as_u64().is_some_and(|least| least >= 112), "{weather}");
}

#[test]
fn the_page_says_what_the_settings_ask_for() {
    let world = World::sunny();
    let mut fake = world.fake().state(abroad()).start();
    let said = fake.texts(&page());
    for part in ["Paris", "8°", "-2° / 12°", "体感 6°", "降水 5%", "60%", "更新于 16:00", "未来 7 天", "今天", "周六", "数据来源：Open-Meteo"] {
        assert!(has(&said, part), "{part} is missing in {said:?}");
    }
    assert!(!has(&said, "湿度") && !has(&said, "日出") && !has(&said, "示例"));
    let drawn = format!("{:?}", fake.render(&page()));
    assert!(drawn.contains("label: \"当前\""), "the chart writes the figure after the line's name itself");
    world.net.forget();
    settings_now(
        &mut fake,
        &[
            ("units", json!("fahrenheit")),
            ("showHumidity", json!(true)),
            ("showWind", json!(true)),
            ("windUnit", json!("ms")),
            ("showSunUv", json!(true)),
            ("timeFormat", json!("12")),
        ],
    );
    let said = fake.texts(&page());
    for part in ["47°", "28° / 54°", "湿度 55%", "风 3.3 m/s", "日出 上午6:55", "日落 下午5:20", "紫外线 3 中等", "更新于 下午4:00"] {
        assert!(has(&said, part), "{part} is missing in {said:?}");
    }
    assert!(world.net.asked().is_empty(), "changing units does not need the network");
    assert_eq!([uv_key(2.9), uv_key(3.0), uv_key(6.0), uv_key(8.0), uv_key(11.0)], ["uv.low", "uv.moderate", "uv.high", "uv.veryHigh", "uv.extreme"]);
}

#[test]
fn opening_the_page_asks_nothing_and_a_fresh_cache_is_kept() {
    let world = World::sunny();
    let mut fake = world.fake().state(two()).start();
    assert_eq!(world.net.asked().len(), 1);
    assert_eq!(world.timer.set_for("refresh"), Some(30 * MINUTE));
    fake.show(&page());
    fake.pass(10 * MINUTE);
    due(&mut fake, "refresh");
    assert_eq!(world.net.asked().len(), 1);
    fake.pass(19 * MINUTE);
    due(&mut fake, "refresh");
    assert_eq!(world.net.asked().len(), 2);
    let saved = fake.stop();
    world.fake().at(NOW + 30 * MINUTE).state(saved).start();
    assert_eq!(world.net.asked().len(), 2);
}

#[test]
fn alerts_keep_the_first_city_at_half_an_hour() {
    let world = World::sunny();
    let mut fake = world.fake().state(abroad()).setting("refreshMinutes", 180).start();
    assert_eq!(world.timer.set_for("refresh"), Some(180 * MINUTE));
    settings_now(&mut fake, &[("refreshMinutes", json!(180)), ("extremeAlert", json!(true))]);
    assert_eq!(world.timer.set_for("refresh"), Some(30 * MINUTE));
}

#[test]
fn settings_that_need_new_data_ask_for_it_and_others_do_not() {
    let world = World::sunny();
    world.net.body("/v1/forecast", &open_meteo(24, 15));
    let mut fake = world.fake().state(abroad()).start();
    world.net.forget();
    let mut step = |values: &[(&str, Value)], asks: usize| {
        settings_now(&mut fake, values);
        assert_eq!(world.net.count("/v1/forecast") + world.net.count("wttr.in"), asks, "{values:?}");
        world.net.forget();
    };
    step(&[("hours", json!(24))], 0);
    step(&[("forecastDays", json!(15))], 0);
    step(&[("forecastDays", json!(7))], 0);
    step(&[("showAqi", json!(true))], 1);
    step(&[("showAqi", json!(false))], 0);
    step(&[("autoFallback", json!(false))], 1);
    step(&[("weatherSource", json!("wttr")), ("autoFallback", json!(false))], 1);
    assert!(fake.plugin().problems.has(PARIS));
    assert!(fake.plugin().entries.has(PARIS), "the last forecast stays");
}

#[test]
fn failures_come_back_after_one_two_five_and_ten_minutes() {
    let world = World::sunny();
    world.net.offline();
    let mut fake = world.fake().state(abroad()).start();
    for minutes in [1, 2, 5, 10, 10, 10] {
        assert_eq!(world.timer.set_for("retry"), Some(minutes * MINUTE));
        fake.pass(minutes * MINUTE);
        due(&mut fake, "retry");
    }
    assert!(has(&fake.texts(&page()), "没连上网"));
    assert!(has(&fake.texts(&widget()), "重试"));
    world.net.body("/v1/forecast", &open_meteo(24, 7));
    fake.click(&widget(), "重试");
    assert!(fake.plugin().problems.all().is_empty());
    assert!(!world.timer.set_ids().contains(&"retry".to_owned()));
    world.net.offline();
    fake.command("refresh");
    assert_eq!(world.timer.set_for("retry"), Some(MINUTE));
    let said = fake.texts(&page());
    assert!(has(&said, "显示的是上次的结果") && has(&said, "8°"));
    assert!(has(&fake.texts(&widget()), "8°"), "a failed refresh does not hide the weather");
}

#[test]
fn a_refresh_under_way_is_not_repeated_and_an_overtaken_one_is_dropped() {
    let world = World::sunny();
    let mut fake = Fake::<Weather>::new().manifest(CARGO).at(NOW).utc_offset(480).serve::<TimerV1>(world.timer.clone()).state(abroad()).start();
    let asks = |fake: &Fake<Weather>| fake.calls().iter().filter(|call| call.service == "net/v1").map(|call| call.id).collect::<Vec<_>>();
    assert_eq!(asks(&fake).len(), 1);
    fake.command("refresh");
    assert_eq!(asks(&fake).len(), 1);
    settings_now(&mut fake, &[("weatherSource", json!("open-meteo"))]);
    let calls = asks(&fake);
    assert_eq!(calls.len(), 2);
    let mut answer = |id: u64, temp: f64| {
        let mut body = open_meteo(24, 7);
        body["current"]["temperature_2m"] = json!(temp);
        let head = Chunk::head(200, String::new(), Vec::new(), false, Validators::default());
        fake.send(Inbound::Part { id, body: raw(&head).unwrap() });
        fake.send(Inbound::Part { id, body: raw(&Chunk::text(body.to_string())).unwrap() });
        fake.reply(id, &());
        fake.plugin().entries.get(PARIS).map(|entry| entry.forecast.current.temp)
    };
    assert_eq!(answer(calls[0], 1.0), None);
    assert_eq!(answer(calls[1], 2.0), Some(2.0));
}

#[test]
fn the_bar_shows_only_the_first_city() {
    let world = World::sunny();
    let mut fake = world.fake().state(two()).start();
    assert!(fake.trail(BAR).is_none());
    settings_now(&mut fake, &[("showOnBar", json!(true))]);
    let trail = fake.trail(BAR).expect("a trail");
    assert_eq!((trail.text.as_str(), trail.icon.is_some()), ("8°", true));
    assert!(trail.name.contains("Paris") && trail.name.contains("8°"));
    fake.audit(&Surface::new(Point::Collapsed, BAR));
    settings_now(&mut fake, &[("showOnBar", json!(true)), ("barStyle", json!("text"))]);
    assert_eq!(fake.trail(BAR).unwrap().text, "多云 8°");
    settings_now(&mut fake, &[("showOnBar", json!(true)), ("barStyle", json!("temp"))]);
    assert!(fake.trail(BAR).unwrap().icon.is_none());
    world.net.offline();
    fake.click(&cities(), "设为主城市：Tokyo");
    assert_eq!(names(&fake), ["Tokyo", "Paris"]);
    assert!(fake.trail(BAR).is_none(), "another city's weather is not borrowed");
}

#[test]
fn cities_can_be_switched_led_and_removed() {
    let world = World::sunny();
    let mut fake = world.fake().state(two()).start();
    pick(&mut fake, TOKYO);
    assert_eq!(fake.plugin().active, TOKYO);
    assert_eq!(world.net.count("latitude=35"), 1);
    pick(&mut fake, PARIS);
    pick(&mut fake, TOKYO);
    assert_eq!(world.net.asked().len(), 2, "both are fresh");
    fake.click(&cities(), "移除城市：Tokyo");
    assert_eq!((names(&fake), fake.plugin().active.as_str()), (vec!["Paris".to_owned()], PARIS));
    assert!(!fake.plugin().entries.has(TOKYO));
    fake.click(&cities(), "移除城市：Paris");
    assert!(fake.plugin().cities.is_empty());
    assert!(!world.timer.set_ids().contains(&"refresh".to_owned()));
    assert!(has(&fake.texts(&widget()), "选一个城市"));
    fake.click(&page(), "去设置");
    assert_eq!(world.island.settings_asked().len(), 1);
}

fn found() -> (Value, Value) {
    let geo = json!({ "results": [
        { "name": "镇远", "admin1": "海南", "country": "中国", "country_code": "CN", "timezone": "Asia/Shanghai", "latitude": 19.1, "longitude": 109.6 },
        { "name": "镇远", "admin1": "贵州", "country": "中国", "country_code": "CN", "timezone": "Asia/Shanghai", "latitude": 27.05, "longitude": 108.42 }
    ] });
    let spot = |name: &str, state: &str, key: &str, lon: f64, lat: f64| {
        json!({ "geometry": { "coordinates": [lon, lat] }, "properties": { "name": name, "state": state, "country": "中国", "countrycode": "CN", "osm_key": key } })
    };
    let photon = json!({ "features": [
        spot("镇远镇", "海南省", "place", 109.8, 19.3), spot("镇远县", "贵州省", "boundary", 108.43, 27.06), spot("镇远古城", "贵州省", "tourism", 108.41, 27.04)
    ] });
    (geo, photon)
}

#[test]
fn searching_asks_both_sources_ranks_and_merges() {
    let world = World::sunny();
    let (geo, photon) = found();
    world.net.body("geocoding-api", &geo);
    world.net.body("photon", &photon);
    let mut fake = world.fake().state(abroad()).start();
    world.net.forget();
    fake.type_into(&cities(), "search", "镇");
    assert!(world.net.asked().is_empty());
    fake.type_into(&cities(), "search", "镇远");
    assert_eq!((world.net.count("language=zh"), world.net.count("photon")), (1, 1));
    let shown = fake.plugin().search.found.clone().unwrap();
    assert_eq!((shown[0].name.as_str(), shown[0].region.as_str()), ("镇远县", "贵州省"));
    assert_eq!(shown[0].timezone, "Asia/Shanghai", "taken from the other source");
    assert_eq!(shown.len(), 3);
    assert!(!shown.iter().any(|city| city.name == "镇远古城"));
    fake.submit(&cities(), "search", "镇远，海南");
    assert!(fake.plugin().search.found.as_ref().unwrap()[0].region.starts_with("海南"));
    let first = format!("found:{}", fake.plugin().search.found.as_ref().unwrap()[0].id);
    fake.tap(&cities(), &first);
    assert_eq!(names(&fake)[0], "Paris", "a new city does not take the lead");
    assert_ne!(fake.plugin().active, PARIS);
    assert!(has(&fake.texts(&cities()), "已添加"));
}

#[test]
fn search_and_location_say_plainly_what_went_wrong() {
    let world = World::sunny();
    let mut fake = world.fake().state(abroad()).start();
    fake.submit(&cities(), "search", "Oslo");
    assert!(fake.plugin().search.problem.is_some());
    assert!(!fake.texts(&cities()).iter().any(|text| text.contains("made up") || text.contains("no answer")));
    world.net.body("photon", &json!({ "features": [] }));
    fake.submit(&cities(), "search", "Oslo");
    assert!(fake.plugin().search.found.as_ref().is_some_and(Vec::is_empty), "one source that answers is enough");
    fake.click(&cities(), "定位");
    assert!(fake.plugin().search.could_not_locate);
    assert_eq!((world.net.count("ipwho.is"), world.net.count("get.geojs.io")), (1, 1));
    world.net.body("ipwho.is", &json!({ "success": false }));
    world.net.body("get.geojs.io", &json!({ "latitude": "59.91", "longitude": "10.75", "city": "", "region": "Oslo", "country": "Norway", "country_code": "NO", "timezone": "Europe/Oslo" }));
    fake.click(&cities(), "定位");
    assert_eq!(names(&fake), ["Paris", "Oslo"]);
    assert_eq!(fake.plugin().active, "59.9100,10.7500");
}

#[test]
fn eight_cities_are_enough() {
    let world = World::sunny();
    let all: Vec<Value> = (0..7).map(|at| city(&format!("{at}0.0000,10.0000"), &format!("City {at}"), "FR")).collect();
    let mut fake = world.fake().state(state(&all)).start();
    world.net.body("geocoding-api", &json!({ "results": [
        { "name": "Oslo", "country_code": "NO", "latitude": 59.91, "longitude": 10.75 }, { "name": "Oslo", "country_code": "US", "latitude": 48.2, "longitude": -97.1 }] }));
    fake.submit(&cities(), "search", "Oslo");
    fake.tap(&cities(), "found:59.9100,10.7500");
    assert_eq!(names(&fake).len(), 8);
    let said = fake.texts(&cities());
    assert!(has(&said, "8") && !has(&said, "定位"), "{said:?}");
    fake.audit(&cities());
}

#[test]
fn the_kind_of_failure_is_named_after_what_most_sources_met() {
    let of = |kinds: &[Kind]| main_problem(&kinds.iter().map(|kind| SourceFailure { from: "x", kind: *kind, code: String::new() }).collect::<Vec<_>>());
    use Kind::{Blocked, NoConnection, Source};
    assert_eq!(of(&[NoConnection, NoConnection]), Main::Offline);
    assert_eq!(of(&[NoConnection]), Main::Unreachable);
    assert_eq!(of(&[NoConnection, NoConnection, Source]), Main::Failed);
    assert_eq!(of(&[Blocked, Blocked, NoConnection]), Main::Blocked);
    assert_eq!(of(&[Source, Blocked]), Main::Failed);
    assert_eq!(source_chain(None, &weather::model::City::default(), true).len(), 4);
}

#[test]
fn the_widget_fits_every_size() {
    let world = World::sunny();
    let saved = world.fake().state(abroad()).start().stop();
    let json_of = |width: u32, height: u32| serde_json::to_string::<Node>(&render_in_frame(&saved, widget(), width, height)).unwrap();
    let (small, middle, wide, tall) = (json_of(150, 120), json_of(260, 120), json_of(400, 120), json_of(300, 252));
    assert!(!small.contains("体感") && middle.contains("体感") && !wide.contains("体感"));
    assert_eq!([&small, &wide].map(|tree| tree.matches(":00\"").count()), [0, 4]);
    assert_eq!(["今天", "周六", "周日", "周二", "周三", "周四"].map(|day| tall.contains(day)), [true, true, true, true, true, false]);
    let narrow = serde_json::to_string(&render_in_frame(&saved, page(), 420, 380)).unwrap();
    assert!(narrow.contains("未来 7 天"));
}

#[test]
fn when_settings_cannot_open_the_cities_are_managed_on_the_page() {
    let world = World::sunny();
    let mut fake = Fake::<Weather>::new().manifest(CARGO).at(NOW).serve::<TimerV1>(world.timer.clone()).serve::<NetV1>(world.net.clone()).state(state(&[])).start();
    fake.click(&page(), "去设置");
    let call = fake.calls().iter().find(|call| call.method == "settings").expect("a call").id;
    fake.fail(call, "no-method", "an old island");
    assert!(has(&fake.texts(&page()), "定位"));
    fake.audit(&page());
    fake.click(&page(), "返回天气");
    assert!(has(&fake.texts(&page()), "还没有设置城市"));
}

#[test]
fn the_clock_of_this_computer_is_followed() {
    let world = World::sunny();
    let mut fake = world.fake().state(abroad()).start();
    fake.emit(TimerV1::clock(), &Now::new(NOW as i64, 0));
    assert!(has(&fake.texts(&page()), "更新于 08:00"));
    fake.pass(24 * 60 * MINUTE);
    assert!(has(&fake.texts(&page()), "更新于 1/15 08:00"));
}

#[test]
fn audit_passes_for_every_surface_in_both_languages() {
    for locale in LOCALES {
        let world = World::sunny();
        world.net.body("air-quality", &json!({ "current": { "us_aqi": 180 } }));
        let mut fake = world.fake().locale(locale).state(two());
        for key in ["showAqi", "showHumidity", "showWind", "showSunUv", "showOnBar"] {
            fake = fake.setting(key, true);
        }
        let mut fake = fake.setting("hours", 24).setting("forecastDays", 15).setting("timeFormat", "12").start();
        for surface in [page(), widget(), cities()] {
            fake.audit(&surface);
        }
        world.net.on("", Reply::Status(500));
        fake.command("refresh");
        fake.submit(&cities(), "search", "Oslo");
        for surface in [page(), widget(), cities()] {
            fake.audit(&surface);
        }
        let mut empty = World::sunny().fake().locale(locale).state(state(&[])).start();
        for surface in [page(), widget(), cities()] {
            empty.audit(&surface);
        }
    }
    assert!(HANGZHOU.contains(','));
}
