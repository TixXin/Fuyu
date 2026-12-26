use std::collections::BTreeSet;

use world_clock::cities::{CITIES, SearchKind, derive_names, search_cities, search_cities_with_zones};
use world_clock::civil::{DAY_MS, HOUR_MS, days_from_civil};
use world_clock::zone::{is_valid_time_zone, offset_minutes_at_utc};

fn utc_ms(year: i32, month: u32, day: u32, hour: i64) -> i64 {
    days_from_civil(year, month, day) * DAY_MS + hour * HOUR_MS
}

#[test]
fn built_in_cities_are_all_valid_and_unique() {
    assert_eq!(CITIES.len(), 98);
    let mut keys = BTreeSet::new();
    for city in CITIES {
        assert!(is_valid_time_zone(city.time_zone), "{}", city.time_zone);
        assert!(keys.insert((city.time_zone, city.en)), "{} {}", city.time_zone, city.en);
    }
}

#[test]
fn validates_zones_and_rejects_bad_or_long_ones() {
    assert!(is_valid_time_zone("Asia/Tokyo"));
    assert!(is_valid_time_zone("UTC"));
    assert!(is_valid_time_zone("Etc/GMT+5"));
    assert!(is_valid_time_zone("Etc/GMT-9"));
    assert!(!is_valid_time_zone(""));
    assert!(!is_valid_time_zone("Not/AZone"));
    assert!(!is_valid_time_zone(&"A".repeat(65)));
}

#[test]
fn dst_offsets_for_major_hemispheres_and_fixed_zones() {
    let winter = utc_ms(2026, 1, 15, 12);
    let summer = utc_ms(2026, 7, 15, 12);

    assert_eq!(offset_minutes_at_utc("America/New_York", winter), Some(-300));
    assert_eq!(offset_minutes_at_utc("America/New_York", summer), Some(-240));

    assert_eq!(offset_minutes_at_utc("Europe/London", winter), Some(0));
    assert_eq!(offset_minutes_at_utc("Europe/London", summer), Some(60));
    assert_eq!(offset_minutes_at_utc("Europe/Berlin", winter), Some(60));
    assert_eq!(offset_minutes_at_utc("Europe/Berlin", summer), Some(120));

    assert_eq!(offset_minutes_at_utc("Australia/Sydney", winter), Some(660));
    assert_eq!(offset_minutes_at_utc("Australia/Sydney", summer), Some(600));
    assert_eq!(offset_minutes_at_utc("Pacific/Auckland", winter), Some(780));
    assert_eq!(offset_minutes_at_utc("Pacific/Auckland", summer), Some(720));

    assert_eq!(offset_minutes_at_utc("Asia/Jerusalem", winter), Some(120));
    assert_eq!(offset_minutes_at_utc("Asia/Jerusalem", summer), Some(180));
    assert_eq!(offset_minutes_at_utc("America/Santiago", winter), Some(-180));
    assert_eq!(offset_minutes_at_utc("America/Santiago", summer), Some(-240));
    assert_eq!(offset_minutes_at_utc("Africa/Cairo", winter), Some(120));
    assert_eq!(offset_minutes_at_utc("Africa/Cairo", summer), Some(180));
    assert_eq!(offset_minutes_at_utc("Australia/Lord_Howe", winter), Some(660));
    assert_eq!(offset_minutes_at_utc("Australia/Lord_Howe", summer), Some(630));

    assert_eq!(offset_minutes_at_utc("Asia/Tokyo", winter), Some(540));
    assert_eq!(offset_minutes_at_utc("Asia/Tokyo", summer), Some(540));
    assert_eq!(offset_minutes_at_utc("Asia/Kolkata", summer), Some(330));
    assert_eq!(offset_minutes_at_utc("Asia/Kathmandu", summer), Some(345));
    assert_eq!(offset_minutes_at_utc("America/Mexico_City", summer), Some(-360));
    assert_eq!(offset_minutes_at_utc("Etc/GMT+5", summer), Some(-300));
    assert_eq!(offset_minutes_at_utc("Etc/GMT-9", summer), Some(540));
}

#[test]
fn city_search_supports_chinese_english_code_accents_and_extra_zones() {
    assert_eq!(search_cities("东京", 10)[0].en, "Tokyo");
    assert_eq!(search_cities("sfo", 10)[0].en, "San Francisco");
    assert_eq!(search_cities("sao paulo", 10)[0].time_zone, "America/Sao_Paulo");
    assert_eq!(search_cities("bogota", 10)[0].time_zone, "America/Bogota");
    assert_eq!(search_cities("new_york", 10)[0].time_zone, "America/New_York");

    let berlin = search_cities_with_zones("berlin", 30, &["Europe/Berlin", "Europe/Busingen"]);
    assert_eq!(berlin[0].kind, SearchKind::City);
    assert!(!berlin.iter().any(|z| z.kind == SearchKind::Zone && z.time_zone == "Europe/Berlin"));

    let extra = search_cities_with_zones("busingen", 30, &["Europe/Berlin", "Europe/Busingen"]);
    assert_eq!(extra.len(), 1);
    assert_eq!(extra[0].kind, SearchKind::Zone);
    assert_eq!(extra[0].time_zone, "Europe/Busingen");
    assert_eq!(extra[0].code, "BUS");

    assert_eq!(search_cities("", 8).len(), 8);
    assert_eq!(search_cities("", 30).len(), 30);
    assert!(search_cities("nonexistentcityxyz", 10).is_empty());
}

#[test]
fn derive_names_falls_back_to_zone_tail_and_clk() {
    assert_eq!(derive_names("Asia/Tokyo"), ("东京".into(), "Tokyo".into(), "TYO".into()));
    assert_eq!(
        derive_names("America/Port_of_Spain"),
        ("Port of Spain".into(), "Port of Spain".into(), "POR".into())
    );
    assert_eq!(derive_names("Etc/12345"), ("12345".into(), "12345".into(), "CLK".into()));
}

#[test]
fn offsets_change_at_the_exact_minute_in_each_region() {
    let cases = [
        ("America/New_York", utc_ms(2026, 3, 8, 7), -300, -240),
        ("America/New_York", utc_ms(2026, 11, 1, 6), -240, -300),
        ("Europe/Berlin", utc_ms(2026, 3, 29, 1), 60, 120),
        ("Europe/Berlin", utc_ms(2026, 10, 25, 1), 120, 60),
        ("Australia/Sydney", utc_ms(2026, 4, 4, 16), 660, 600),
        ("Australia/Sydney", utc_ms(2026, 10, 3, 16), 600, 660),
        ("Pacific/Auckland", utc_ms(2026, 4, 4, 14), 780, 720),
        ("Pacific/Auckland", utc_ms(2026, 9, 26, 14), 720, 780),
    ];
    for (zone, change, before, after) in cases {
        assert_eq!(offset_minutes_at_utc(zone, change - 60_000), Some(before), "{zone} before {change}");
        assert_eq!(offset_minutes_at_utc(zone, change), Some(after), "{zone} at {change}");
    }
    assert_eq!(offset_minutes_at_utc("America/Nuuk", utc_ms(2026, 1, 15, 12)), Some(-120));
    assert_eq!(offset_minutes_at_utc("America/Nuuk", utc_ms(2026, 7, 15, 12)), Some(-60));
}
