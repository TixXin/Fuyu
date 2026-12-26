use devices::model::BatteryCollapsedMode;
use devices::model::laptop::{
    BatteryPoint, BatterySnapshot, BatterySource, BatteryState, Estimator, append_battery_sample, battery_chip_text, battery_icon_name,
    battery_state_of, format_clock_hm, format_compact_duration, format_watt_hours, format_watts, health_of, is_laptop_battery_low,
    normalize_battery_history,
};
use serde_json::json;

fn source(
    plugged_in: bool,
    charging: bool,
    level: u8,
    current_mwh: Option<u32>,
    full_charge_mwh: Option<u32>,
    rate_mw: Option<i32>,
) -> BatterySource {
    BatterySource {
        plugged_in,
        charging,
        level: Some(level),
        remaining_minutes: None,
        time_to_full_minutes: None,
        current_mwh,
        full_charge_mwh,
        design_mwh: Some(60_000),
        rate_mw,
    }
}

#[test]
fn estimator_prefers_os_then_driver_rate_then_measured_rate() {
    let mut est = Estimator::default();
    let mut with_os = source(false, false, 80, Some(40_000), Some(50_000), Some(-10_000));
    with_os.remaining_minutes = Some(195);
    assert_eq!(est.update(with_os, 10_000).remaining_minutes, Some(195));

    let mut est2 = Estimator::default();
    let from_driver = est2.update(source(false, false, 80, Some(40_000), Some(50_000), Some(-10_000)), 10_000);
    assert_eq!(from_driver.remaining_minutes, Some(240));
    assert_eq!(from_driver.health_percent, Some(83));

    let mut est3 = Estimator::default();
    let charging = est3.update(source(true, true, 50, Some(25_000), Some(50_000), Some(25_000)), 10_000);
    assert_eq!(charging.time_to_full_minutes, Some(60));

    let mut weak = Estimator::default();
    assert_eq!(weak.update(source(true, true, 50, Some(25_000), Some(50_000), Some(-3_000)), 10_000).time_to_full_minutes, None);

    let mut measured = Estimator::default();
    assert_eq!(measured.update(source(false, false, 80, Some(40_000), Some(50_000), None), 1_000_000).remaining_minutes, None);
    let second = measured.update(source(false, false, 79, Some(39_500), Some(50_000), None), 1_120_000);
    assert_eq!(second.remaining_minutes, Some(158));
    let after_gap = measured.update(source(false, false, 70, Some(35_000), Some(50_000), None), 1_820_000);
    assert_eq!(after_gap.remaining_minutes, None);
    let plugged = measured.update(source(true, true, 70, Some(35_500), Some(50_000), None), 1_880_000);
    assert_eq!(plugged.time_to_full_minutes, None);

    assert_eq!(health_of(Some(50_000), Some(60_000)), Some(83));
    assert_eq!(health_of(Some(0), Some(60_000)), None);
}

#[test]
fn plugged_in_not_charging_shows_plug_icon_and_plugged_in_state() {
    let snap = |plugged_in, charging, level| BatterySnapshot {
        level,
        plugged_in,
        charging,
        ..BatterySnapshot::default()
    };
    let plugged_idle = snap(true, false, Some(80));
    assert_eq!(battery_state_of(&plugged_idle), BatteryState::PluggedIn);
    assert_eq!(battery_icon_name(Some(&plugged_idle)), "plug");

    let charged = snap(true, false, Some(100));
    assert_eq!(battery_state_of(&charged), BatteryState::Charged);
    assert_eq!(battery_icon_name(Some(&charged)), "plug");

    let charging = snap(true, true, Some(80));
    assert_eq!(battery_state_of(&charging), BatteryState::Charging);
    assert_eq!(battery_icon_name(Some(&charging)), "battery-charging");

    let low = snap(false, false, Some(20));
    assert_eq!(battery_state_of(&low), BatteryState::OnBattery);
    assert_eq!(battery_icon_name(Some(&low)), "battery-low");
    assert!(is_laptop_battery_low(&low));
    assert!(!is_laptop_battery_low(&snap(true, false, Some(20))));
}

#[test]
fn battery_history_dedup_trim_and_formatting() {
    let now = 1_700_000_000_000;
    let first = append_battery_sample(&[], BatteryPoint { at: now - 10_000, level: 80, plugged_in: false });
    let same_soon = append_battery_sample(&first, BatteryPoint { at: now - 5_000, level: 80, plugged_in: false });
    assert_eq!(same_soon.len(), 1);
    let dropped = append_battery_sample(&same_soon, BatteryPoint { at: now, level: 79, plugged_in: false });
    assert_eq!(dropped.len(), 2);

    let cleaned = normalize_battery_history(
        &json!([
            { "at": now - 25 * 3_600_000, "level": 50, "pluggedIn": false },
            { "at": now - 1_000, "level": 79, "pluggedIn": false },
            { "at": now, "level": 120, "pluggedIn": false }
        ]),
        now,
    );
    assert_eq!(cleaned.len(), 1);
    assert_eq!(cleaned[0].level, 79);

    assert_eq!(format_compact_duration(40), "40m");
    assert_eq!(format_compact_duration(120), "2h");
    assert_eq!(format_compact_duration(125), "2h05");
    assert_eq!(format_watt_hours(52_840), "52.8 Wh");
    assert_eq!(format_watts(-12_400), "\u{2212}12.4 W");
    assert_eq!(format_watts(38_500), "+38.5 W");
    assert_eq!(format_clock_hm((9 * 60 + 5) * 60_000), "09:05");

    let on_bat = BatterySnapshot { level: Some(84), plugged_in: false, remaining_minutes: Some(195), ..BatterySnapshot::default() };
    assert_eq!(battery_chip_text(&on_bat, BatteryCollapsedMode::Percent).as_deref(), Some("84%"));
    assert_eq!(battery_chip_text(&on_bat, BatteryCollapsedMode::Time).as_deref(), Some("3h15"));
    let full = BatterySnapshot { level: Some(100), plugged_in: true, time_to_full_minutes: None, ..BatterySnapshot::default() };
    assert_eq!(battery_chip_text(&full, BatteryCollapsedMode::Time).as_deref(), Some("100%"));
}
