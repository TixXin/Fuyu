mod world;

use std::collections::BTreeMap;
use std::sync::Arc;

use fuyu_plugin::api::{Frame, Inbound, Point, UserAct, raw};
use fuyu_plugin::fake::{Fake, LOCALES, assert_texts};
use fuyu_plugin::view::{Action, Tone};
use fuyu_plugin::{Plugin, Surface};
use fuyu_system_base::timer::{Due, FakeTimer, Now, TimerV1};
use fuyu_system_data::fs::{FakeFs, FsV1};
use fuyu_system_legacy::{FakeLegacy, LegacyV1};
use fuyu_system_net::net::{Chunk, Validators};
use serde_json::json;
use stock::market::{Zone, zoned_to_utc};
use stock::model::{SourceId, StockItem};
use stock::page::{EDIT_LIST_ID, SEARCH_INPUT, TABLE_ID};
use stock::{Act, BAR, PAGE, Stock};
use world::{CARGO, World, page, render_in_frame, settings, widget};

fn sh_ms(year: i32, month: u32, day: u32, hour: u32, minute: u32) -> u64 {
    u64::try_from(zoned_to_utc(year, month, day, hour, minute, 0, Zone::Shanghai)).expect("ms")
}

fn eastmoney_one(id: &str, price: f64, change: f64, percent: f64, time_sec: i64) -> String {
    let (m, code) = id.split_once('.').expect("id");
    let pre = ((price - change) * 100.0).round() / 100.0;
    json!({
        "rc": 0,
        "data": {
            "diff": [{
                "f2": price,
                "f3": percent,
                "f4": change,
                "f12": code,
                "f13": m.parse::<u32>().unwrap_or(1),
                "f15": price + 5.0,
                "f16": (price - 5.0).max(0.1),
                "f17": pre,
                "f18": pre,
                "f124": time_sec,
            }]
        }
    })
    .to_string()
}

fn deliver_http(fake: &mut Fake<Stock>, call_id: u64, body: &str) {
    let head = Chunk::Head {
        status: 200,
        url: String::new(),
        headers: Vec::new(),
        not_modified: false,
        validators: Validators::default(),
    };
    let text = Chunk::Text { text: body.to_owned() };
    let end = Chunk::End { bytes: body.len() as u64 };
    fake.send(Inbound::Part { id: call_id, body: raw(&head).expect("head") });
    fake.send(Inbound::Part { id: call_id, body: raw(&text).expect("text") });
    fake.send(Inbound::Part { id: call_id, body: raw(&end).expect("end") });
    fake.reply(call_id, &());
}

#[test]
fn texts_and_manifest_points_are_valid() {
    assert_texts(Stock::TEXT);
    let world = World::new();
    let mut fake = world.fake().start();
    let _ = fake.render(&page());
    let _ = fake.render(&widget());
    let _ = fake.render(&settings());
}

#[test]
fn english_first_start_uses_english_samples_and_switching_locale_keeps_saved_names() {
    let world = World::new();
    let mut en_fake = world.fake().locale("en").start();
    let en_texts = en_fake.texts(&page());
    assert!(en_texts.contains(&"SSE Composite".to_owned()));
    assert!(en_texts.contains(&"Kweichow Moutai".to_owned()));
    assert!(en_texts.contains(&"Sample · Customize".to_owned()));
    let saved = en_fake.stop();

    let mut zh_fake = world.fake().locale("zh-CN").state(saved).start();
    let zh_texts = zh_fake.texts(&page());
    assert!(zh_texts.contains(&"Kweichow Moutai".to_owned()));
    assert!(zh_texts.contains(&"示例 · 自定义".to_owned()));
}

#[test]
fn eastmoney_error_falls_back_to_tencent_and_partial_answer_preserves_other_quotes() {
    let world = World::new();
    let single_state = json!({
        "initialized": true,
        "imported": true,
        "stocks": [
            { "id": "1.600519", "code": "600519", "name": "贵州茅台", "kind": "沪A" },
            { "id": "116.00700", "code": "00700", "name": "腾讯控股", "kind": "港股" }
        ],
        "sample": false,
    });
    world.answer_status(502);
    world.answer_ok(
        [
            r#"v_sh600519="1~贵州茅台~600519~1464.02~1474.84~1470.00~0~0~0~0~0~0~0~0~0~0~0~0~0~0~0~0~0~0~0~0~0~0~0~~20261126094539~-10.82~-0.73~1470.00~1460.00";"#,
            r#"v_hk00700="100~腾讯控股~00700~341.000~337.400~344.800~0~0~0~0~0~0~0~0~0~0~0~0~0~0~0~0~0~0~0~0~0~0~0~0~2026/11/26 09:30:40~3.600~1.07~345.800~339.000";"#,
        ]
        .join("\n"),
    );
    let mut fake = world.fake().at(sh_ms(2026, 11, 26, 10, 0)).state(single_state).start();
    assert_eq!(fake.plugin().source, Some(SourceId::Tencent));
    assert_eq!(fake.plugin().quotes["1.600519"].price, Some(1464.02));
    assert_eq!(fake.plugin().quotes["116.00700"].price, Some(341.0));
    assert!(fake.texts(&page()).iter().any(|t| t.contains("数据来自腾讯")));

    world.answer_ok(eastmoney_one("1.600519", 1480.0, 5.16, 0.35, 1_795_658_000));
    fake.command("refresh");
    assert_eq!(fake.plugin().source, Some(SourceId::Eastmoney));
    assert_eq!(fake.plugin().quotes["1.600519"].price, Some(1480.0));
    assert_eq!(fake.plugin().quotes["116.00700"].price, Some(341.0));
}

#[test]
fn offline_backs_off_without_false_holiday_retries_after_close_and_sleeps_quietly() {
    let world = World::new();
    let thursday_open = sh_ms(2026, 11, 26, 10, 0);
    let wed_close_sec = zoned_to_utc(2026, 11, 25, 15, 0, 0, Zone::Shanghai) / 1_000;
    let state = json!({
        "initialized": true,
        "imported": true,
        "stocks": [{ "id": "1.600519", "code": "600519", "name": "贵州茅台", "kind": "沪A" }],
        "sample": false,
    });
    world.answer_ok(eastmoney_one("1.600519", 1464.73, -10.11, -0.69, (thursday_open / 1_000) as i64));
    let mut fake = world.fake().at(thursday_open).state(state).start();
    assert_eq!(fake.plugin().quotes["1.600519"].price, Some(1464.73));
    assert_eq!(world.timer.set_for("refresh"), Some(30_000));

    fake.plugin().quotes.get("1.600519").expect("quote");
    fake.pass(30_000);
    let due = Due { id: "refresh".into(), seq: 1, due_ms: 0, fired_ms: 0, missed: false };
    fake.emit(TimerV1::due(), &due);
    assert_eq!(fake.plugin().failures, 1);
    assert_eq!(world.timer.set_for("refresh"), Some(60_000));
    assert!(
        fake.texts(&page())
            .iter()
            .any(|t| t.contains("暂时取不到行情，显示的是上次的"))
    );

    let saved_with_ohlc = fake.stop();
    let world2 = World::new();
    let friday_open = sh_ms(2026, 11, 27, 10, 5);
    let mut restarted = world2.fake().at(friday_open).state(saved_with_ohlc).start();
    assert_eq!(restarted.plugin().quotes["1.600519"].open, Some(1474.84));
    assert!(
        restarted
            .texts(&page())
            .iter()
            .any(|t| t.contains("暂时取不到行情，显示的是上次的")),
        "offline during trading hours with older cached quotes must say offline, not holiday"
    );

    let friday_after_close = sh_ms(2026, 11, 27, 15, 30);
    restarted.pass(friday_after_close - friday_open);
    restarted.command("refresh");
    assert_eq!(restarted.plugin().failures, 2);
    assert_eq!(world2.timer.set_for("refresh"), Some(120_000));
    assert!(restarted.texts(&page()).iter().any(|t| t.contains("已休市")));

    world2.answer_ok(eastmoney_one("1.600519", 1470.0, 5.27, 0.36, wed_close_sec));
    restarted.emit(TimerV1::due(), &due);
    assert_eq!(restarted.plugin().failures, 0);
    assert_eq!(world2.timer.set_for("refresh"), Some(6 * 3_600_000));

    let asked_before_sleep = world2.net.asked().len();
    restarted.pass(6 * 3_600_000);
    restarted.emit(TimerV1::due(), &due);
    assert_eq!(
        world2.net.asked().len(),
        asked_before_sleep,
        "waking from 6h cap on Friday night while still closed must not hit the network"
    );

    let world_empty = World::new();
    let no_cache_state = json!({
        "initialized": true,
        "imported": true,
        "stocks": [{ "id": "1.600519", "code": "600519", "name": "贵州茅台", "kind": "沪A" }],
        "sample": false,
    });
    let mut never_fetched = world_empty.fake().at(friday_after_close).state(no_cache_state).start();
    let texts = never_fetched.texts(&page());
    assert!(texts.iter().any(|t| t.contains("暂时取不到行情")));
    assert!(!texts.iter().any(|t| t.contains("显示的是上次的")));
}

#[test]
fn stock_added_while_refresh_is_inflight_immediately_fetches_second_round() {
    let timer = Arc::new(FakeTimer::default());
    let fs = Arc::new(FakeFs::default());
    let legacy = Arc::new(FakeLegacy::default());
    let saturday = sh_ms(2026, 11, 28, 10, 0);
    let initial = json!({
        "initialized": true,
        "imported": true,
        "stocks": [{ "id": "1.600519", "code": "600519", "name": "贵州茅台", "kind": "沪A" }],
        "sample": false,
    });
    let mut fake = Fake::<Stock>::new()
        .manifest(CARGO)
        .at(saturday)
        .state(initial)
        .serve::<TimerV1>(timer)
        .serve::<FsV1>(fs)
        .serve::<LegacyV1>(legacy)
        .start();

    assert!(fake.plugin().loading);
    assert_eq!(fake.calls().len(), 1);
    let first_call = fake.calls()[0].id;
    assert!(fake.calls()[0].body["url"].as_str().expect("url").contains("1.600519"));

    let vanke = StockItem {
        id: "0.000002".into(),
        code: "000002".into(),
        name: "万科A".into(),
        kind: "深A".into(),
    };
    fake.act(
        &settings(),
        UserAct {
            action: Action::of(&Act::AddStock(vanke)),
            ..UserAct::default()
        },
    );

    deliver_http(&mut fake, first_call, &eastmoney_one("1.600519", 1465.0, 1.0, 0.07, 1_795_657_545));

    let quote_call = fake
        .calls()
        .iter()
        .find(|call| {
            call.body["url"]
                .as_str()
                .is_some_and(|u| u.contains("ulist.np/get") && u.contains("0.000002"))
        })
        .expect("follow-up quote request for newly added stock")
        .id;
    let both = json!({
        "rc": 0,
        "data": {
            "diff": [
                { "f2": 1465.0, "f3": 0.07, "f4": 1.0, "f12": "600519", "f13": 1, "f124": 1795657545 },
                { "f2": 8.25, "f3": 1.23, "f4": 0.1, "f12": "000002", "f13": 0, "f124": 1795657545 }
            ]
        }
    })
    .to_string();
    deliver_http(&mut fake, quote_call, &both);
    assert_eq!(fake.plugin().quotes["0.000002"].price, Some(8.25));
}

#[test]
fn missing_intraday_trend_is_not_requested_in_a_loop_and_retries_after_next_quote_update() {
    let world = World::new();
    let state = json!({
        "initialized": true,
        "imported": true,
        "stocks": [{ "id": "1.600519", "code": "600519", "name": "贵州茅台", "kind": "沪A" }],
        "sample": false,
    });
    world.answer_ok(eastmoney_one("1.600519", 1464.73, -10.11, -0.69, 1_795_657_545));
    let mut fake = world
        .fake()
        .setting("refreshOnOpen", false)
        .at(sh_ms(2026, 11, 26, 10, 0))
        .state(state)
        .start();

    let count_after_start = world.net.asked().len();
    assert_eq!(count_after_start, 3);
    fake.show(&page());
    fake.show(&widget());
    fake.tap(&page(), "1.600519");
    assert_eq!(
        world.net.asked().len(),
        count_after_start,
        "showing page/widget or tapping stock must not re-request a missing trend within the same quote update"
    );

    fake.pass(5_000);
    world.answer_ok(eastmoney_one("1.600519", 1466.0, -8.84, -0.60, 1_795_657_550));
    world.answer_ok(
        json!({
            "data": {
                "sh600519": {
                    "data": { "data": ["0930 1470.00 10", "0931 1466.00 12"] },
                    "qt": { "sh600519": ["1", "贵州茅台", "600519", "1466.00", "1474.84"] }
                }
            }
        })
        .to_string(),
    );
    fake.command("refresh");
    assert_eq!(fake.plugin().trends["1.600519"].points, vec![1470.0, 1466.0]);
}

#[test]
fn collapsed_bar_rotates_formats_price_and_stops_timer_when_hidden_fixed_or_single() {
    let world = World::new();
    world.answer_ok(
        json!({
            "rc": 0,
            "data": {
                "diff": [
                    { "f2": 3475.46, "f3": -0.03, "f4": -1.01, "f12": "000001", "f13": 1, "f124": 1795657545 },
                    { "f2": 1465.19, "f3": 0.66, "f4": 9.65, "f12": "600519", "f13": 1, "f124": 1795657545 }
                ]
            }
        })
        .to_string(),
    );
    let mut fake = world.fake().setting("barPrice", true).start();
    assert!(world.timer.set_ids().contains(&"bar".to_owned()));
    let first = fake.trail(BAR).expect("bar trail");
    assert_eq!(first.name, "上证指数 SH000001");
    assert_eq!(first.text, "上证指数 3475.46 ↓−0.03%");
    assert_eq!(first.tone, Tone::Good);

    let bar_due = Due { id: "bar".into(), seq: 1, due_ms: 0, fired_ms: 0, missed: false };
    fake.emit(TimerV1::due(), &bar_due);
    let second = fake.trail(BAR).expect("second trail");
    assert_eq!(second.name, "贵州茅台 SH600519");
    assert_eq!(second.text, "贵州茅台 1465.19 ↑+0.66%");
    assert_eq!(second.tone, Tone::Danger);

    fake.change_settings(BTreeMap::from([("barMode".to_owned(), json!("fixed"))]));
    assert!(!world.timer.set_ids().contains(&"bar".to_owned()));
    assert_eq!(fake.trail(BAR).expect("fixed trail").name, "上证指数 SH000001");

    fake.change_settings(BTreeMap::from([
        ("barMode".to_owned(), json!("rotate")),
        ("showInBar".to_owned(), json!(false)),
    ]));
    assert!(fake.trail(BAR).is_none());
    assert!(!world.timer.set_ids().contains(&"bar".to_owned()));
}

#[test]
fn search_stale_clear_add_limits_reorder_remove_and_sample_guard_work() {
    let world = World::new();
    let empty_state = json!({
        "initialized": true,
        "imported": true,
        "stocks": [],
        "sample": false,
    });
    let mut fake = world.fake().state(empty_state).start();
    assert!(fake.texts(&page()).contains(&"还没有自选股。".to_owned()));
    assert!(fake.texts(&widget()).contains(&"添加自选股".to_owned()));

    fake.click(&page(), "去设置里添加");
    assert_eq!(world.island.settings_asked(), [""]);

    fake.submit(&settings(), SEARCH_INPUT, "zzznonexistent");
    assert!(fake.texts(&settings()).contains(&"搜索失败，检查网络后再试。".to_owned()));

    world.answer_ok(r#"{"QuotationCodeTable":{"Data":[]}}"#);
    fake.submit(&settings(), SEARCH_INPUT, "nothing");
    assert!(fake.texts(&settings()).contains(&"没有找到。".to_owned()));

    world.answer_ok(
        json!({
            "QuotationCodeTable": {
                "Data": [
                    { "Code": "600519", "Name": "贵州茅台", "QuoteID": "1.600519", "SecurityTypeName": "沪A" },
                    { "Code": "00700", "Name": "腾讯控股", "QuoteID": "116.00700", "SecurityTypeName": "港股" }
                ]
            }
        })
        .to_string(),
    );
    fake.type_into(&settings(), SEARCH_INPUT, "茅台");
    fake.click(&settings(), "搜索");
    assert!(fake.texts(&settings()).contains(&"贵州茅台".to_owned()));

    world.answer_ok(eastmoney_one("1.600519", 1465.0, 1.0, 0.07, 1_795_657_545));
    fake.click(&settings(), "添加");
    assert_eq!(fake.plugin().stocks.len(), 1);
    assert!(!fake.plugin().sample);

    fake.click(&page(), "刷新");
    fake.act(
        &page(),
        UserAct {
            action: Action::of(&Act::RestoreSample),
            ..UserAct::default()
        },
    );
    assert_eq!(
        fake.plugin().stocks.len(),
        1,
        "RestoreSample must never replace a non-empty custom watchlist"
    );

    fake.act(
        &settings(),
        UserAct {
            action: Action::of(&Act::AddStock(StockItem {
                id: "1.600519".into(),
                code: "600519".into(),
                name: "贵州茅台".into(),
                kind: "沪A".into(),
            })),
            ..UserAct::default()
        },
    );
    assert!(fake.texts(&settings()).contains(&"已经在自选股里了。".to_owned()));

    fake.act(
        &settings(),
        UserAct {
            action: Action::of(&Act::AddStock(StockItem {
                id: "bad_id".into(),
                code: String::new(),
                name: String::new(),
                kind: String::new(),
            })),
            ..UserAct::default()
        },
    );
    assert!(fake.texts(&settings()).contains(&"这一项加不了。".to_owned()));

    for idx in 2..=20 {
        fake.act(
            &settings(),
            UserAct {
                action: Action::of(&Act::AddStock(StockItem {
                    id: format!("1.{idx:06}"),
                    code: format!("{idx:06}"),
                    name: format!("股票{idx}"),
                    kind: "沪A".into(),
                })),
                ..UserAct::default()
            },
        );
    }
    assert_eq!(fake.plugin().stocks.len(), 20);
    fake.act(
        &settings(),
        UserAct {
            action: Action::of(&Act::AddStock(StockItem {
                id: "1.999999".into(),
                code: "999999".into(),
                name: "超限".into(),
                kind: "沪A".into(),
            })),
            ..UserAct::default()
        },
    );
    assert!(fake.texts(&settings()).contains(&"最多 20 只。".to_owned()));

    fake.click(&settings(), "下移 贵州茅台");
    assert_eq!(fake.plugin().stocks[1].id, "1.600519");
    fake.move_row(&settings(), EDIT_LIST_ID, "1.600519", "", Some("1.000002"));
    assert_eq!(fake.plugin().stocks[0].id, "1.600519");

    let asked_before_remove = world.net.asked().len();
    fake.click(&settings(), "删除 贵州茅台");
    assert_eq!(fake.plugin().stocks.len(), 19);
    assert_eq!(world.net.asked().len(), asked_before_remove);
}

#[test]
fn clearing_search_input_while_search_is_inflight_discards_stale_results() {
    let mut fake = Fake::<Stock>::new()
        .manifest(CARGO)
        .at(1_800_000_000_000)
        .state(json!({ "initialized": true, "imported": true, "stocks": [] }))
        .serve::<TimerV1>(Arc::new(FakeTimer::default()))
        .serve::<FsV1>(Arc::new(FakeFs::default()))
        .serve::<LegacyV1>(Arc::new(FakeLegacy::default()))
        .start();

    fake.submit(&settings(), SEARCH_INPUT, "AAPL");
    assert!(fake.plugin().searching);
    let search_call = fake.calls()[0].id;

    fake.type_into(&settings(), SEARCH_INPUT, "");
    assert!(!fake.plugin().searching);

    let body = json!({
        "QuotationCodeTable": {
            "Data": [{ "Code": "AAPL", "Name": "苹果", "QuoteID": "105.AAPL", "SecurityTypeName": "美股" }]
        }
    })
    .to_string();
    deliver_http(&mut fake, search_call, &body);
    assert!(fake.plugin().search_results.is_empty());
    assert!(!fake.texts(&settings()).contains(&"苹果".to_owned()));
}

#[test]
fn view_menu_table_layout_narrow_windows_widget_frames_and_clock_events_work() {
    let world = World::new();
    world.answer_ok(
        json!({
            "rc": 0,
            "data": {
                "diff": [
                    { "f2": 1465.19, "f3": -0.65, "f4": -9.65, "f12": "600519", "f13": 1, "f15": 1475.0, "f16": 1460.0, "f17": 1470.0, "f18": 1474.84, "f124": 1795657545 },
                    { "f2": 344.2, "f3": 2.01, "f4": 6.8, "f12": "00700", "f13": 116, "f15": 346.0, "f16": 338.0, "f17": 338.4, "f18": 337.4, "f124": 1795657545 },
                    { "f2": 355.58, "f3": 0.43, "f4": 1.51, "f12": "AAPL", "f13": 105, "f15": 357.0, "f16": 353.0, "f17": 353.5, "f18": 354.07, "f124": 1795657545 }
                ]
            }
        })
        .to_string(),
    );
    let mut fake = world.fake().at(sh_ms(2026, 11, 26, 10, 24)).start();

    let bar_due = Due { id: "bar".into(), seq: 1, due_ms: 0, fired_ms: 0, missed: false };
    fake.emit(TimerV1::due(), &bar_due);
    assert_eq!(fake.trail(BAR).expect("trail").tone, Tone::Good);
    fake.pick(&page(), "视图与外观", "绿涨红跌");
    assert_eq!(fake.trail(BAR).expect("trail").tone, Tone::Danger);
    fake.tap(&page(), "116.00700");
    assert_eq!(fake.plugin().selected, "116.00700");

    fake.pick(&page(), "视图与外观", "终端表格");
    assert!(fake.texts(&page()).contains(&"最新价".to_owned()));
    assert!(fake.texts(&page()).contains(&"日内振幅".to_owned()));

    fake.sort(&page(), TABLE_ID, "price", true);
    fake.resize(&page(), TABLE_ID, "price", Some(96.0));
    fake.choose(&page(), TABLE_ID, "105.AAPL");
    assert_eq!(fake.plugin().selected, "105.AAPL");

    fake.act(
        &page(),
        UserAct {
            action: Action::of(&Act::TableFilter),
            value: Some(json!("hk")),
            ..UserAct::default()
        },
    );
    let hk_texts = fake.texts(&page());
    assert!(hk_texts.iter().any(|t| t.contains("腾讯控股")));
    assert!(!hk_texts.iter().any(|t| t.contains("贵州茅台")));

    fake.act(
        &widget(),
        UserAct {
            action: Action::of(&Act::OpenPage),
            ..UserAct::default()
        },
    );
    assert_eq!(world.island.asked(), [Some(PAGE.to_owned())]);

    fake.emit(
        TimerV1::clock(),
        &Now {
            unix_ms: sh_ms(2026, 11, 26, 10, 24) as i64,
            utc_offset_minutes: 0,
        },
    );
    assert!(fake.texts(&page()).iter().any(|t| t.contains("02:24")));

    let table_saved = fake.saved().expect("table state").clone();
    for locale in ["zh-CN", "en"] {
        for width in [360, 440, 520, 580, 640] {
            let _ = render_in_frame(
                &table_saved,
                locale,
                page(),
                Frame { width, height: 382, dark: true },
            );
        }
        for (w, h) in [(96, 98), (232, 104), (488, 104), (248, 240)] {
            let _ = render_in_frame(
                &table_saved,
                locale,
                widget(),
                Frame { width: w, height: h, dark: false },
            );
        }
    }

    fake.pick(&page(), "视图与外观", "左图右表");
    let split_saved = fake.saved().expect("split state").clone();
    for locale in ["zh-CN", "en"] {
        for width in [360, 440, 520, 640] {
            let _ = render_in_frame(
                &split_saved,
                locale,
                page(),
                Frame { width, height: 382, dark: true },
            );
        }
    }
}

#[test]
fn opening_island_page_respects_ten_second_soft_refresh_cooldown() {
    let world = World::new();
    let state = json!({
        "initialized": true,
        "imported": true,
        "stocks": [{ "id": "1.600519", "code": "600519", "name": "贵州茅台", "kind": "沪A" }],
        "sample": false,
    });
    world.answer_ok(eastmoney_one("1.600519", 1465.0, 1.0, 0.07, 1_795_657_545));
    let mut fake = world.fake().at(sh_ms(2026, 11, 26, 10, 0)).state(state).start();
    let after_start = world.net.asked().len();

    fake.pass(5_000);
    fake.show(&page());
    assert_eq!(world.net.asked().len(), after_start);

    fake.hide(&page());
    fake.pass(6_000);
    world.answer_ok(eastmoney_one("1.600519", 1468.0, 4.0, 0.27, 1_795_657_556));
    fake.show(&page());
    assert_eq!(fake.plugin().quotes["1.600519"].price, Some(1468.0));
}

#[test]
fn oversized_network_responses_fail_gracefully_without_crashing() {
    let world = World::new();
    let state = json!({
        "initialized": true,
        "imported": true,
        "stocks": [{ "id": "105.AAPL", "code": "AAPL", "name": "Apple", "kind": "US" }],
        "sample": false,
    });
    world.answer_ok("x".repeat(4_500_000));
    world.answer_ok("y".repeat(4_500_000));
    let mut fake = world
        .fake()
        .locale("en")
        .at(sh_ms(2026, 11, 25, 23, 0))
        .state(state)
        .start();
    assert_eq!(fake.plugin().failures, 1);
    assert!(
        fake.texts(&page())
            .iter()
            .any(|t| t.contains("Can't get quotes right now"))
    );

    world.answer_ok("z".repeat(4_500_000));
    fake.submit(&settings(), SEARCH_INPUT, "AAPL");
    assert!(
        fake.texts(&settings())
            .contains(&"Couldn't search. Check the connection and try again.".to_owned())
    );
}

#[test]
fn audit_passes_for_every_surface_and_state_in_both_locales() {
    let collapsed = Surface::new(Point::Collapsed, BAR);
    for locale in LOCALES {
        let world_empty = World::new();
        let empty_state = json!({
            "initialized": true,
            "imported": true,
            "stocks": [],
            "sample": false,
        });
        let mut empty_app = world_empty.fake().locale(locale).state(empty_state).start();
        empty_app.audit(&page());
        empty_app.audit(&widget());
        empty_app.audit(&settings());

        let world = World::new();
        world.answer_ok(
            json!({
                "rc": 0,
                "data": {
                    "diff": [
                        { "f2": 3475.46, "f3": -0.03, "f4": -1.01, "f12": "000001", "f13": 1, "f15": 3490.1, "f16": 3470.8, "f17": 3480.0, "f18": 3476.47, "f124": 1795657545 },
                        { "f2": 1465.19, "f3": 0.66, "f4": 9.65, "f12": "600519", "f13": 1, "f15": 1475.0, "f16": 1460.0, "f17": 1470.0, "f18": 1455.54, "f124": 1795657545 },
                        { "f2": 355.58, "f3": 0.43, "f4": 1.51, "f12": "AAPL", "f13": 105, "f15": 357.0, "f16": 353.0, "f17": 353.5, "f18": 354.07, "f124": 1795657545 }
                    ]
                }
            })
            .to_string(),
        );
        world.answer_ok(
            json!({
                "data": {
                    "sh000001": {
                        "data": { "data": ["0930 3480.00 10", "0931 3475.46 12"] },
                        "qt": { "sh000001": ["1", "Index", "000001", "3475.46", "3476.47"] }
                    }
                }
            })
            .to_string(),
        );
        let mut app = world
            .fake()
            .locale(locale)
            .setting("barPrice", true)
            .at(sh_ms(2026, 11, 26, 10, 24))
            .start();
        app.audit(&page());
        app.audit(&widget());
        app.audit(&settings());
        app.audit(&collapsed);

        let table_menu = if locale.starts_with("zh") {
            ("视图与外观", "终端表格")
        } else {
            ("View & appearance", "Data table")
        };
        app.pick(&page(), table_menu.0, table_menu.1);
        app.audit(&page());

        world.answer_ok(
            json!({
                "QuotationCodeTable": {
                    "Data": [{ "Code": "AAPL", "Name": "Apple", "QuoteID": "105.AAPL", "SecurityTypeName": "US" }]
                }
            })
            .to_string(),
        );
        app.submit(&settings(), SEARCH_INPUT, "AAPL");
        app.audit(&settings());

        app.command("refresh");
        app.audit(&page());
    }
}
