mod world;

use std::sync::Arc;

use fuyu_plugin::fake::Fake;
use fuyu_system_base::timer::{FakeTimer, TimerV1};
use fuyu_system_legacy::{FakeLegacy, LegacyV1};
use fuyu_system_net::net::{FakeNet, NetV1};
use serde_json::json;
use stock::Stock;
use world::{CARGO, World, page};

const OLD_HOME: &str = "C:/Users/me/AppData/Roaming/com.tixxin.fuyu";
const CONFIG: &str = "plugins-v3/data/@fuyu/stock/config.json";
const CACHE: &str = "plugins-v3/data/@fuyu/stock/cache.json";

#[test]
fn old_watchlist_cached_quotes_and_settings_are_carried_once() {
    let world = World::new();
    world.legacy.set_home(OLD_HOME);
    let old_config = json!({
        "stocks": [
            { "id": "1.600519", "code": "600519", "name": "贵州茅台", "kind": "沪A" },
            { "id": "105.AAPL", "code": "AAPL", "name": "苹果", "kind": "美股" }
        ],
        "sample": false,
        "layout": "table",
        "refreshSeconds": 60,
        "colorScheme": "greenUp",
        "showInBar": true,
        "barMode": "fixed",
        "barSeconds": 8,
        "barPrice": true,
        "refreshOnOpen": false
    });
    let old_cache = json!({
        "quotes": [
            {
                "id": "1.600519",
                "price": 1465.19,
                "change": -9.65,
                "percent": -0.65,
                "time": 1795657545000_i64,
                "open": 1470.0,
                "high": 1475.0,
                "low": 1460.0,
                "preClose": 1474.84
            }
        ]
    });
    world.fs.put(&format!("{OLD_HOME}/{CONFIG}"), format!("\u{feff}{old_config}"));
    world.fs.put(&format!("{OLD_HOME}/{CACHE}"), old_cache.to_string());

    let mut fake = world.fake().start();
    assert!(fake.plugin().imported);
    assert!(!fake.plugin().sample);
    assert_eq!(fake.plugin().stocks.len(), 2);
    assert_eq!(fake.plugin().stocks[0].id, "1.600519");
    assert_eq!(fake.plugin().quotes["1.600519"].price, Some(1465.19));
    assert_eq!(fake.plugin().quotes["1.600519"].open, Some(1470.0));
    assert_eq!(fake.plugin().quotes["1.600519"].pre_close, Some(1474.84));

    let carried = world.legacy.carried();
    assert_eq!(carried.get("layout"), Some(&json!("table")));
    assert_eq!(carried.get("refreshSeconds"), Some(&json!(60)));
    assert_eq!(carried.get("colorScheme"), Some(&json!("greenUp")));
    assert_eq!(carried.get("barMode"), Some(&json!("fixed")));
    assert_eq!(carried.get("barSeconds"), Some(&json!(8)));
    assert_eq!(carried.get("barPrice"), Some(&json!(true)));
    assert_eq!(carried.get("refreshOnOpen"), Some(&json!(false)));

    let saved = fake.stop();
    world.fs.put(
        &format!("{OLD_HOME}/{CONFIG}"),
        json!({ "stocks": [{ "id": "0.300750", "name": "宁德时代" }] }).to_string(),
    );
    let again = world.fake().state(saved).start();
    assert_eq!(again.plugin().stocks.len(), 2);
    assert_eq!(again.plugin().stocks[0].id, "1.600519");
}

#[test]
fn damaged_old_config_uses_backup_and_both_damaged_starts_empty_not_sample() {
    let world = World::new();
    world.legacy.set_home(OLD_HOME);
    world.fs.put(&format!("{OLD_HOME}/{CONFIG}"), "{ broken json");
    world.fs.put(
        &format!("{OLD_HOME}/{CONFIG}.bak"),
        json!({
            "stocks": [{ "id": "116.00700", "code": "00700", "name": "腾讯控股", "kind": "港股" }],
            "sample": false
        })
        .to_string(),
    );
    let from_bak = world.fake().start();
    assert!(from_bak.plugin().imported);
    assert_eq!(from_bak.plugin().stocks.len(), 1);
    assert_eq!(from_bak.plugin().stocks[0].id, "116.00700");

    let world2 = World::new();
    world2.legacy.set_home(OLD_HOME);
    world2.fs.put(&format!("{OLD_HOME}/{CONFIG}"), "{ broken");
    world2.fs.put(&format!("{OLD_HOME}/{CONFIG}.bak"), "not json either");
    let mut both_bad = world2.fake().start();
    assert!(both_bad.plugin().imported);
    assert!(both_bad.plugin().stocks.is_empty());
    assert!(!both_bad.plugin().sample);
    assert!(
        both_bad
            .texts(&page())
            .contains(&"旧版保存的自选股文件已损坏，请重新添加。".to_owned())
    );
}

#[test]
fn temporarily_unreadable_old_file_is_retried_next_start_without_overwriting() {
    let legacy = Arc::new(FakeLegacy::default());
    legacy.set_home(OLD_HOME);
    let mut fake = Fake::<Stock>::new()
        .manifest(CARGO)
        .at(1_800_000_000_000)
        .serve::<NetV1>(Arc::new(FakeNet::default()))
        .serve::<TimerV1>(Arc::new(FakeTimer::default()))
        .serve::<LegacyV1>(legacy)
        .start();

    let fs_call = fake
        .calls()
        .iter()
        .find(|c| c.service == "fs/v1" && c.method == "read")
        .expect("fs read config")
        .id;
    fake.fail(fs_call, "busy", "locked by another process");
    let bak_call = fake
        .calls()
        .iter()
        .find(|c| c.service == "fs/v1" && c.method == "read")
        .expect("fs read bak")
        .id;
    fake.fail(bak_call, "not-found", "no bak");

    assert!(!fake.plugin().imported);
    assert!(
        fake.texts(&page())
            .contains(&"旧版自选股刚才读不出来，下次启动会再试。".to_owned())
    );
}

#[test]
fn large_old_cache_reads_in_pieces_paces_turns_and_requests_start_afresh() {
    let world = World::new();
    world.legacy.set_home(OLD_HOME);
    let config = json!({
        "stocks": [{ "id": "1.600519", "code": "600519", "name": "贵州茅台", "kind": "沪A" }],
        "sample": false
    });
    let padding = "x".repeat(4_100_000);
    let huge_cache = json!({
        "pad": padding,
        "quotes": [{ "id": "1.600519", "price": 1500.0, "change": 12.0, "percent": 0.81 }]
    })
    .to_string();
    world.fs.put(&format!("{OLD_HOME}/{CONFIG}"), config.to_string());
    world.fs.put(&format!("{OLD_HOME}/{CACHE}"), huge_cache);

    let fake = world.fake().start();
    assert!(fake.plugin().imported);
    assert_eq!(fake.plugin().quotes["1.600519"].price, Some(1500.0));
    assert!(fake.wants_afresh());
    assert!(
        world.timer.waits().len() >= 4,
        "expected 4 MB cache import to read in 512 KB pieces and yield with Pace, waits={:?}",
        world.timer.waits()
    );

    let world_over = World::new();
    world_over.legacy.set_home(OLD_HOME);
    world_over
        .fs
        .put(&format!("{OLD_HOME}/{CONFIG}"), "x".repeat(9_000_000));
    let mut over_fake = world_over.fake().start();
    assert!(over_fake.plugin().imported);
    assert!(
        over_fake
            .texts(&page())
            .contains(&"旧版自选股文件过大，未能导入。".to_owned())
    );
}
