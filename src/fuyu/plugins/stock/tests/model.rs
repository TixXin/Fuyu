use std::collections::{BTreeMap, BTreeSet};
use std::future::Future;
use std::sync::Arc;
use std::task::{Context, Poll, Waker};

use fuyu_system_base::timer::{FakeTimer, Pace};
use serde_json::json;
use stock::market::{
    Zone, is_session_time, local_clock, looks_like_holiday, next_open_at, quote_clock, zoned_to_utc,
};
use stock::model::{
    Market, Quote, StockItem, WatchlistTally, WidgetMode, WidgetPlan, display_code, format_change,
    format_percent, format_price, is_quote_id, market_badge, normalize_bar_seconds,
    normalize_refresh_seconds, normalize_stock_list, sample_stocks, tally_quotes, widget_plan,
};
use stock::sources::{
    downsample, parse_eastmoney, parse_eastmoney_trend, parse_search, parse_tencent,
    parse_tencent_minute, tencent_minute_code, tencent_symbol,
};

fn block_on<T>(future: impl Future<Output = T>) -> T {
    let mut pinned = Box::pin(future);
    match pinned.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(val) => val,
        Poll::Pending => panic!("fake timer answers immediately"),
    }
}

fn pace() -> (Pace, Arc<FakeTimer>) {
    let timer = Arc::new(FakeTimer::default());
    (Pace::new(timer.clone()), timer)
}

#[test]
fn eastmoney_batch_quotes_join_ids_and_keep_suspended_stocks_empty() {
    let body = json!({
        "rc": 0,
        "data": {
            "total": 4,
            "diff": [
                { "f2": 1464.73, "f3": -0.69, "f4": -10.11, "f12": "600519", "f13": 1, "f14": "贵州茅台", "f15": 1475.0, "f16": 1460.0, "f17": 1470.0, "f18": 1474.84, "f124": 1795657545 },
                { "f2": 338.4, "f3": 0.3, "f4": 1.0, "f12": "00700", "f13": 116, "f14": "腾讯控股", "f124": 1795657546 },
                { "f2": 355.58, "f3": 0.43, "f4": 1.51, "f12": "AAPL", "f13": 105, "f14": "苹果", "f124": 1795640400 },
                { "f2": "-", "f3": "-", "f4": "-", "f12": "000002", "f13": 0, "f14": "万科A", "f124": 1795600000 }
            ]
        }
    })
    .to_string();

    let (mut p, _) = pace();
    let parsed = block_on(parse_eastmoney(&body, &mut p)).expect("valid json");
    let quotes: BTreeMap<String, Quote> = parsed.into_iter().map(|q| (q.id.clone(), q)).collect();

    assert_eq!(quotes["1.600519"].price, Some(1464.73));
    assert_eq!(quotes["1.600519"].change, Some(-10.11));
    assert_eq!(quotes["1.600519"].percent, Some(-0.69));
    assert_eq!(quotes["1.600519"].time, Some(1_795_657_545_000));
    assert_eq!(quotes["1.600519"].open, Some(1470.0));
    assert_eq!(quotes["1.600519"].high, Some(1475.0));
    assert_eq!(quotes["1.600519"].low, Some(1460.0));
    assert_eq!(quotes["1.600519"].pre_close, Some(1474.84));
    assert_eq!(quotes["116.00700"].price, Some(338.4));
    assert_eq!(quotes["105.AAPL"].percent, Some(0.43));
    assert_eq!(quotes["0.000002"].price, None);
    assert_eq!(quotes["0.000002"].change, None);
    assert_eq!(quotes["0.000002"].percent, None);
    assert_eq!(quotes["0.000002"].time, Some(1_795_600_000_000));

    let map_body = json!({
        "rc": 0,
        "data": { "diff": { "0": { "f2": "12.34", "f3": "1.2", "f4": "0.15", "f12": "300750", "f13": 0 } } }
    })
    .to_string();
    let (mut p2, _) = pace();
    assert_eq!(block_on(parse_eastmoney(&map_body, &mut p2)).expect("map diff").len(), 1);

    let (mut p3, _) = pace();
    assert!(block_on(parse_eastmoney(r#"{"rc":0,"data":null}"#, &mut p3)).expect("null data").is_empty());

    let (mut p4, _) = pace();
    assert!(block_on(parse_eastmoney("{not json", &mut p4)).is_err());
}

#[test]
fn tencent_fallback_finds_code_offset_and_converts_exchange_times() {
    let body = [
        r#"v_sh600519="1~贵州茅台~600519~1464.02~1474.84~1470.00~6038~2900~3135~1464.00~2~1463.97~5~1463.94~6~1463.70~2~1463.56~1~1464.73~4~1465.06~2~1465.09~1~1465.10~10~1465.11~1~~20261126094539~-10.82~-0.73~1470.00~1461.00";"#,
        r#"v_hk00700="100~腾讯控股~00700~341.000~337.400~344.800~1527668.0~0~0~341.000~0~0~0~0~0~0~0~0~0~341.000~0~0~0~0~0~0~0~0~0~1527668.0~2026/11/26 09:30:40~3.600~1.07~345.800~339.200";"#,
        r#"v_usAAPL="200~苹果~AAPL.OQ~355.58~354.07~353.48~54285255~0~0~354.90~80~0~0~0~0~0~0~0~0~355.20~40~0~0~0~0~0~0~0~0~~2026-11-25 16:00:02~1.51~0.43~356.75~352.10";"#,
    ]
    .join("\n");
    let ids = vec![
        "1.600519".to_owned(),
        "116.00700".to_owned(),
        "105.AAPL".to_owned(),
    ];
    let (mut p, _) = pace();
    let quotes: BTreeMap<String, Quote> = block_on(parse_tencent(&body, &ids, &mut p))
        .into_iter()
        .map(|q| (q.id.clone(), q))
        .collect();

    assert_eq!(quotes["1.600519"].price, Some(1464.02));
    assert_eq!(quotes["1.600519"].change, Some(-10.82));
    assert_eq!(quotes["1.600519"].percent, Some(-0.73));
    assert_eq!(
        quotes["1.600519"].time,
        Some(zoned_to_utc(2026, 11, 26, 9, 45, 39, Zone::Shanghai))
    );
    assert_eq!(quotes["1.600519"].open, Some(1470.0));
    assert_eq!(quotes["1.600519"].high, Some(1470.0));
    assert_eq!(quotes["1.600519"].low, Some(1461.0));
    assert_eq!(quotes["1.600519"].pre_close, Some(1474.84));

    assert_eq!(
        quotes["116.00700"].time,
        Some(zoned_to_utc(2026, 11, 26, 9, 30, 40, Zone::HongKong))
    );
    assert_eq!(quotes["116.00700"].percent, Some(1.07));
    assert_eq!(
        quotes["105.AAPL"].time,
        Some(zoned_to_utc(2026, 11, 25, 16, 0, 2, Zone::NewYork))
    );
    assert_eq!(quotes["105.AAPL"].change, Some(1.51));

    let shifted = body.replace("1~贵州茅台~600519", "1~贵州~茅台~600519");
    let (mut p2, _) = pace();
    let shifted_quotes = block_on(parse_tencent(&shifted, &ids, &mut p2));
    let moutai = shifted_quotes.iter().find(|q| q.id == "1.600519").expect("moutai");
    assert_eq!(moutai.price, Some(1464.02));
}

#[test]
fn quote_ids_symbols_badges_codes_and_number_formats_match_contract() {
    assert!(is_quote_id("1.600519"));
    assert!(is_quote_id("106.BRK_B"));
    assert!(!is_quote_id("nope"));
    assert!(!is_quote_id("1234.600519"));

    assert_eq!(tencent_symbol("1.600519").as_deref(), Some("sh600519"));
    assert_eq!(tencent_symbol("0.000001").as_deref(), Some("sz000001"));
    assert_eq!(tencent_symbol("0.830799").as_deref(), Some("bj830799"));
    assert_eq!(tencent_symbol("0.430047").as_deref(), Some("bj430047"));
    assert_eq!(tencent_symbol("0.920001").as_deref(), Some("bj920001"));
    assert_eq!(tencent_symbol("116.00700").as_deref(), Some("hk00700"));
    assert_eq!(tencent_symbol("106.BRK_B").as_deref(), Some("usBRK.B"));
    assert_eq!(tencent_symbol("124.HSTECH"), None);

    assert_eq!(tencent_minute_code("105.AAPL"), Some(("usAAPL.OQ".to_owned(), true)));
    assert_eq!(tencent_minute_code("106.BRK_B"), Some(("usBRK.B.N".to_owned(), true)));
    assert_eq!(tencent_minute_code("107.SPY"), Some(("usSPY.AM".to_owned(), true)));

    let sh = StockItem { id: "1.600519".into(), code: "600519".into(), name: String::new(), kind: String::new() };
    let bj = StockItem { id: "0.830799".into(), code: "830799".into(), name: String::new(), kind: String::new() };
    let hk = StockItem { id: "116.00700".into(), code: "00700".into(), name: String::new(), kind: String::new() };
    let us = StockItem { id: "106.BRK_B".into(), code: "BRK_B".into(), name: String::new(), kind: String::new() };
    let other = StockItem { id: "100.NDX".into(), code: "NDX".into(), name: String::new(), kind: String::new() };
    assert_eq!(display_code(&sh), "SH600519");
    assert_eq!(display_code(&bj), "BJ830799");
    assert_eq!(display_code(&hk), "HK00700");
    assert_eq!(display_code(&us), "BRK.B");
    assert_eq!(market_badge(&bj), "BJ");
    assert_eq!(market_badge(&other), "MKT");

    assert_eq!(format_price(Some(1464.7)), "1464.70");
    assert_eq!(format_price(Some(0.5126)), "0.513");
    assert_eq!(format_price(None), "--");
    assert_eq!(format_percent(Some(-0.7)), "−0.70%");
    assert_eq!(format_percent(Some(1.5)), "+1.50%");
    assert_eq!(format_percent(Some(0.0)), "0.00%");
    assert_eq!(format_change(Some(-0.042), Some(0.85)), "−0.042");
    assert_eq!(format_change(Some(1.5), Some(100.0)), "+1.50");
}

#[test]
fn search_intraday_downsampling_and_large_payload_pacing_work() {
    let search_body = json!({
        "QuotationCodeTable": {
            "Data": [
                { "Code": "00700", "Name": "腾讯控股", "QuoteID": "116.00700", "SecurityTypeName": "港股" },
                { "Code": "00700", "Name": "腾讯控股", "QuoteID": "116.00700", "SecurityTypeName": "港股" },
                { "Code": "X", "Name": "broken", "QuoteID": "" }
            ]
        }
    })
    .to_string();
    let (mut p, _) = pace();
    assert_eq!(
        block_on(parse_search(&search_body, &mut p)).expect("search"),
        vec![StockItem {
            id: "116.00700".into(),
            code: "00700".into(),
            name: "腾讯控股".into(),
            kind: "港股".into(),
        }]
    );
    let (mut p_null, _) = pace();
    assert!(
        block_on(parse_search(r#"{"QuotationCodeTable":{"Data":null}}"#, &mut p_null))
            .expect("null search")
            .is_empty()
    );

    let rows: Vec<String> = (0..10_000)
        .map(|i| format!("0930 {:.2} 100", 100.0 + (i as f64) * 0.01))
        .collect();
    let huge_minute = json!({
        "data": {
            "sh600519": {
                "data": { "data": rows },
                "qt": { "sh600519": ["1", "贵州茅台", "600519", "199.99", "99.50"] }
            }
        }
    })
    .to_string();
    let (mut p_big, timer_big) = pace();
    let series = block_on(parse_tencent_minute(
        &huge_minute,
        "1.600519",
        "sh600519",
        5_000,
        &mut p_big,
    ))
    .expect("series");
    assert_eq!(series.points.len(), 64);
    assert_eq!(series.pre_close, Some(99.5));
    assert_eq!(series.points.first().copied(), Some(100.0));
    assert_eq!(series.points.last().copied(), Some(199.99));
    assert!(
        timer_big.waits().len() >= 2,
        "expected large trend payload to yield across turns, waits={:?}",
        timer_big.waits()
    );

    let em_trend = json!({
        "data": {
            "preClose": 350.0,
            "trends": ["2026-11-26 09:30,351.2,100", "2026-11-26 09:31,352.4,120"]
        }
    })
    .to_string();
    let (mut p_em, _) = pace();
    let parsed_em = block_on(parse_eastmoney_trend(&em_trend, "105.AAPL", 9_000, &mut p_em)).expect("em trend");
    assert_eq!(parsed_em.pre_close, Some(350.0));
    assert_eq!(parsed_em.points, vec![351.2, 352.4]);
    assert_eq!(downsample(&[1.0, 2.0, 3.0], 64), vec![1.0, 2.0, 3.0]);

    let many_search_rows: Vec<serde_json::Value> = (0..5_000)
        .map(|i| {
            json!({
                "Code": format!("{i:06}"),
                "Name": format!("Stock {i}"),
                "QuoteID": if i < 3 { format!("1.{i:06}") } else { String::new() },
                "SecurityTypeName": "SSE"
            })
        })
        .collect();
    let big_search = json!({ "QuotationCodeTable": { "Data": many_search_rows } }).to_string();
    let (mut p_search, timer_search) = pace();
    let found_search = block_on(parse_search(&big_search, &mut p_search)).expect("5000 search rows");
    assert_eq!(found_search.len(), 3);
    assert!(
        !timer_search.waits().is_empty(),
        "expected 5000-row search payload to yield with Pace"
    );
}

#[test]
fn trading_hours_lunch_weekends_us_dst_holidays_and_clocks_are_exact() {
    let sh = |y, mo, d, h, mi| zoned_to_utc(y, mo, d, h, mi, 0, Zone::Shanghai);
    assert!(is_session_time(Market::Cn, sh(2026, 11, 26, 10, 0)));
    assert!(!is_session_time(Market::Cn, sh(2026, 11, 26, 12, 0)));
    assert!(!is_session_time(Market::Cn, sh(2026, 11, 28, 10, 0)));
    assert!(is_session_time(Market::Hk, sh(2026, 11, 26, 16, 5)));

    let us_summer = zoned_to_utc(2026, 7, 15, 9, 45, 0, Zone::NewYork);
    assert_eq!(us_summer, zoned_to_utc(2026, 7, 15, 21, 45, 0, Zone::Shanghai));
    assert!(is_session_time(Market::Us, us_summer));

    let us_winter = zoned_to_utc(2026, 11, 25, 9, 45, 0, Zone::NewYork);
    assert_eq!(us_winter, zoned_to_utc(2026, 11, 25, 22, 45, 0, Zone::Shanghai));
    assert!(is_session_time(Market::Us, us_winter));
    assert!(!is_session_time(
        Market::Us,
        zoned_to_utc(2026, 11, 25, 16, 30, 0, Zone::NewYork)
    ));

    let cn_set = BTreeSet::from([Market::Cn]);
    assert_eq!(
        next_open_at(&cn_set, sh(2026, 11, 27, 15, 30)),
        Some(sh(2026, 11, 30, 9, 15))
    );
    let us_set = BTreeSet::from([Market::Us]);
    assert_eq!(
        next_open_at(&us_set, sh(2026, 11, 26, 10, 0)),
        Some(zoned_to_utc(2026, 11, 26, 9, 30, 0, Zone::NewYork))
    );

    let yesterday = Quote {
        id: "1.600519".into(),
        price: Some(1.0),
        change: Some(0.0),
        percent: Some(0.0),
        time: Some(sh(2026, 11, 25, 15, 0)),
        ..Quote::default()
    };
    assert!(!looks_like_holiday(
        Market::Cn,
        sh(2026, 11, 26, 9, 30),
        [Some(&yesterday)]
    ));
    assert!(looks_like_holiday(
        Market::Cn,
        sh(2026, 11, 26, 10, 0),
        [Some(&yesterday)]
    ));
    let today = Quote {
        time: Some(sh(2026, 11, 26, 9, 59)),
        ..yesterday
    };
    assert!(!looks_like_holiday(
        Market::Cn,
        sh(2026, 11, 26, 10, 0),
        [Some(&today)]
    ));

    assert_eq!(local_clock(sh(2026, 11, 26, 9, 5), 480), "09:05");
    assert_eq!(
        quote_clock(sh(2026, 11, 26, 9, 5), sh(2026, 11, 26, 14, 0), 480),
        "09:05"
    );
    assert_eq!(
        quote_clock(sh(2026, 11, 25, 15, 0), sh(2026, 11, 26, 14, 0), 480),
        "11/25 15:00"
    );
}

#[test]
fn settings_normalization_samples_and_widget_plans_match() {
    let normalized = normalize_stock_list(&[
        StockItem { id: "1.600519".into(), code: String::new(), name: "贵州茅台".into(), kind: String::new() },
        StockItem { id: "1.600519".into(), code: String::new(), name: "重复".into(), kind: String::new() },
        StockItem { id: "nope".into(), code: String::new(), name: String::new(), kind: String::new() },
    ]);
    assert_eq!(
        normalized,
        vec![StockItem {
            id: "1.600519".into(),
            code: "600519".into(),
            name: "贵州茅台".into(),
            kind: String::new(),
        }]
    );
    assert_eq!(normalize_refresh_seconds(7), 30);
    assert_eq!(normalize_refresh_seconds(15), 15);
    assert_eq!(normalize_bar_seconds(9), 5);
    assert_eq!(normalize_bar_seconds(8), 8);

    assert_eq!(
        widget_plan(104, 104, 6),
        WidgetPlan {
            mode: WidgetMode::Compact,
            side_rows: 0,
            strip_cards: 0,
            list_rows: 0,
            show_spark: false,
            show_code: false,
        }
    );
    assert_eq!(
        widget_plan(232, 104, 6),
        WidgetPlan {
            mode: WidgetMode::Wide,
            side_rows: 2,
            strip_cards: 0,
            list_rows: 0,
            show_spark: false,
            show_code: true,
        }
    );
    assert_eq!(
        widget_plan(232, 120, 1),
        WidgetPlan {
            mode: WidgetMode::Wide,
            side_rows: 0,
            strip_cards: 0,
            list_rows: 0,
            show_spark: true,
            show_code: true,
        }
    );
    assert_eq!(
        widget_plan(488, 104, 6),
        WidgetPlan {
            mode: WidgetMode::Strip,
            side_rows: 0,
            strip_cards: 3,
            list_rows: 0,
            show_spark: true,
            show_code: true,
        }
    );
    let tall = widget_plan(248, 240, 6);
    assert_eq!(tall.mode, WidgetMode::List);
    assert_eq!(tall.list_rows, 6);
    assert!(tall.show_spark && tall.show_code);
    assert_eq!(widget_plan(0, -10, 2).mode, WidgetMode::Compact);

    let stocks = vec![
        StockItem { id: "1.600519".into(), code: "600519".into(), name: "贵州茅台".into(), kind: "沪A".into() },
        StockItem { id: "116.00700".into(), code: "00700".into(), name: "腾讯控股".into(), kind: "港股".into() },
        StockItem { id: "105.AAPL".into(), code: "AAPL".into(), name: "苹果".into(), kind: "美股".into() },
    ];
    let quotes = BTreeMap::from([
        ("1.600519".to_owned(), Quote { id: "1.600519".into(), price: Some(1464.73), change: Some(-10.11), percent: Some(-0.69), ..Quote::default() }),
        ("116.00700".to_owned(), Quote { id: "116.00700".into(), price: Some(338.4), change: Some(1.0), percent: Some(0.3), ..Quote::default() }),
        ("105.AAPL".to_owned(), Quote { id: "105.AAPL".into(), price: Some(355.58), change: Some(0.0), percent: Some(0.0), ..Quote::default() }),
    ]);
    assert_eq!(tally_quotes(&stocks, &quotes), WatchlistTally { up: 1, down: 1 });

    let zh = sample_stocks(true);
    let en = sample_stocks(false);
    assert_eq!(zh.len(), 6);
    assert_eq!(en.len(), 6);
    assert!(zh.iter().all(|s| s.name.chars().any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c))));
    assert!(en.iter().all(|s| !s.name.chars().any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c))
        && !s.kind.chars().any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c))));
}
