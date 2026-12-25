use std::collections::BTreeMap;
use std::sync::Arc;

use devices::model::{AudioKind, DeviceAlert, PeripheralKind};
use devices::model::low_battery::PeripheralLowBatteryAlert;
use devices::view::{alert_banner, low_battery_banner};
use devices::{ALERT_BANNER, DEVICE_ALERT_MS, Devices, PAGE};
use fuyu_plugin::api::{Frame, Inbound};
use fuyu_plugin::fake::{Fake, assert_texts};
use fuyu_plugin::view::{Node, Tone, check};
use fuyu_plugin::{Env, Plugin, Surface};
use fuyu_system_base::timer::{FakeTimer, TimerV1};
use fuyu_system_legacy::{FakeLegacy, LegacyV1};
use fuyu_system_machine::power::{FakePower, PowerV1, Source};
use serde_json::Value;

const CARGO: &str = include_str!("../Cargo.toml");

fn page() -> Surface {
    Surface::page(PAGE)
}

fn start_default() -> (Fake<Devices>, Arc<FakePower>, Arc<FakeTimer>, Arc<FakeLegacy>) {
    let power = Arc::new(FakePower::default());
    let timer = Arc::new(FakeTimer::default());
    let legacy = Arc::new(FakeLegacy::default());
    let fake = Fake::<Devices>::new()
        .manifest(CARGO)
        .serve::<PowerV1>(power.clone())
        .serve::<TimerV1>(timer.clone())
        .serve::<LegacyV1>(legacy.clone())
        .start();
    (fake, power, timer, legacy)
}

fn render_in(plugin: &Devices, locale: &str, width: u32, height: u32, dark: bool) -> Node {
    let mut probe = Fake::<Devices>::new()
        .manifest(CARGO)
        .locale(locale)
        .state(serde_json::to_value(plugin).expect("state"))
        .serve::<PowerV1>(Arc::new(FakePower::default()))
        .serve::<TimerV1>(Arc::new(FakeTimer::default()))
        .serve::<LegacyV1>(Arc::new(FakeLegacy::default()))
        .start();
    probe.send(Inbound::Render { id: 999_999, surface: page(), frame: Frame { width, height, dark } });
    let node = probe.render(&page());
    assert_eq!(check(&node), Ok(()));
    node
}

fn audit_node(node: &Node) {
    assert_eq!(check(node), Ok(()));
    match node {
        Node::Stack(stack) => {
            if !stack.on.is_empty() {
                assert!(!stack.name.is_empty());
            }
            for child in &stack.children {
                audit_node(child);
            }
        }
        Node::Button(button) => {
            assert!(!button.label.is_empty() || !button.name.is_empty());
        }
        Node::Empty(empty) => {
            assert!(!empty.title.is_empty());
            if let Some(action) = &empty.action {
                assert!(!action.label.is_empty() || !action.name.is_empty());
            }
        }
        Node::Chart(chart) => {
            assert!(!chart.name.is_empty());
        }
        Node::Progress(progress) => {
            assert!(!progress.name.is_empty());
        }
        Node::List(list) => {
            for row in &list.rows {
                if let Some(lead) = &row.lead {
                    audit_node(lead);
                }
                for item in &row.meta {
                    audit_node(item);
                }
                for item in &row.trail {
                    audit_node(item);
                }
            }
        }
        _ => {}
    }
}

#[test]
fn texts_are_valid_and_aligned() {
    assert_texts(Devices::TEXT);
}

#[test]
fn power_source_baseline_does_not_alert_but_plug_and_unplug_do() {
    let (mut fake, _, _, _) = start_default();
    assert_eq!(fake.emit(PowerV1::source(), &Source { battery: false }), 1);
    assert!(fake.banner(ALERT_BANNER).is_none());

    assert_eq!(fake.emit(PowerV1::source(), &Source { battery: false }), 1);
    assert!(fake.banner(ALERT_BANNER).is_none());

    assert_eq!(fake.emit(PowerV1::source(), &Source { battery: true }), 1);
    let unplugged = fake.banner(ALERT_BANNER).expect("unplugged banner");
    assert_eq!(unplugged.title, "已拔下电源");
    assert_eq!(unplugged.tone, Tone::Plain);
    assert_eq!(unplugged.ttl_ms, DEVICE_ALERT_MS);

    assert_eq!(fake.emit(PowerV1::source(), &Source { battery: false }), 1);
    let charging = fake.banner(ALERT_BANNER).expect("charging banner");
    assert_eq!(charging.title, "正在充电");
    assert_eq!(charging.tone, Tone::Good);
    assert_eq!(charging.ttl_ms, DEVICE_ALERT_MS);
}

#[test]
fn english_locale_renders_alerts_and_page_text() {
    let power = Arc::new(FakePower::default());
    power.set_battery(true);
    let mut fake = Fake::<Devices>::new()
        .manifest(CARGO)
        .locale("en")
        .serve::<PowerV1>(power)
        .serve::<TimerV1>(Arc::new(FakeTimer::default()))
        .serve::<LegacyV1>(Arc::new(FakeLegacy::default()))
        .start();

    fake.emit(PowerV1::source(), &Source { battery: true });
    assert!(fake.banner(ALERT_BANNER).is_none());
    fake.emit(PowerV1::source(), &Source { battery: false });
    assert_eq!(fake.banner(ALERT_BANNER).expect("banner").title, "Charging");
    fake.emit(PowerV1::source(), &Source { battery: true });
    assert_eq!(fake.banner(ALERT_BANNER).expect("banner").title, "Unplugged");

    fake.show(&page());
    let texts = fake.texts(&page());
    assert!(texts.iter().any(|line| line == "Devices & Battery"), "{texts:?}");
    assert!(texts.iter().any(|line| line == "Running on battery"), "{texts:?}");
    assert!(texts.iter().any(|line| line == "Laptop battery details unavailable"), "{texts:?}");
    assert!(texts.iter().any(|line| line == "Peripheral batteries unavailable"), "{texts:?}");
    audit_node(&fake.render(&page()));
}

#[test]
fn turning_off_device_alerts_hides_banner_unwatches_and_resets_baseline() {
    let (mut fake, _, _, _) = start_default();
    fake.emit(PowerV1::source(), &Source { battery: false });
    fake.emit(PowerV1::source(), &Source { battery: true });
    assert!(fake.banner(ALERT_BANNER).is_some());

    fake.change_settings(BTreeMap::from([("deviceAlerts".to_owned(), Value::from(false))]));
    assert!(fake.banner(ALERT_BANNER).is_none());
    assert_eq!(fake.emit(PowerV1::source(), &Source { battery: false }), 0);

    fake.change_settings(BTreeMap::from([("deviceAlerts".to_owned(), Value::from(true))]));
    assert_eq!(fake.emit(PowerV1::source(), &Source { battery: false }), 1);
    assert!(fake.banner(ALERT_BANNER).is_none());
    assert_eq!(fake.emit(PowerV1::source(), &Source { battery: true }), 1);
    assert_eq!(fake.banner(ALERT_BANNER).expect("banner").title, "已拔下电源");
}

#[test]
fn page_shows_loading_then_error_and_recovers_on_retry() {
    let mut fake = Fake::<Devices>::new()
        .manifest(CARGO)
        .serve::<TimerV1>(Arc::new(FakeTimer::default()))
        .serve::<LegacyV1>(Arc::new(FakeLegacy::default()))
        .start();

    let loading = fake.texts(&page());
    assert!(loading.iter().any(|line| line == "正在读取电源状态…"), "{loading:?}");

    fake.show(&page());
    let call = fake.calls().iter().find(|call| call.service == "power/v1" && call.method == "source").expect("power call").clone();
    fake.fail(call.id, "timeout", "power query timed out");

    let failed = fake.texts(&page());
    assert!(failed.iter().any(|line| line.contains("power query timed out")), "{failed:?}");
    assert!(failed.iter().any(|line| line == "重试"), "{failed:?}");
    audit_node(&fake.render(&page()));

    fake.click(&page(), "重试");
    let retry = fake.calls().iter().find(|call| call.service == "power/v1" && call.method == "source").expect("retry call").clone();
    fake.reply(retry.id, &Source { battery: false });

    let ready = fake.texts(&page());
    assert!(ready.iter().any(|line| line == "已接通电源"), "{ready:?}");
    assert!(ready.iter().all(|line| !line.contains("power query timed out")), "{ready:?}");
}

#[test]
fn wake_event_queries_power_source_and_alerts_on_change() {
    let (mut fake, power, _, _) = start_default();
    power.set_battery(false);
    fake.emit(PowerV1::source(), &Source { battery: false });
    assert!(fake.banner(ALERT_BANNER).is_none());

    power.set_battery(true);
    assert_eq!(fake.emit(PowerV1::wake(), &()), 1);
    assert_eq!(fake.plugin().on_battery, Some(true));
    assert_eq!(fake.banner(ALERT_BANNER).expect("banner").title, "已拔下电源");
}

#[test]
fn narrow_and_wide_frames_pass_checks_in_both_locales() {
    let (mut fake, _, _, _) = start_default();
    fake.emit(PowerV1::source(), &Source { battery: false });
    for locale in ["zh-CN", "en"] {
        let narrow = render_in(fake.plugin(), locale, 260, 320, true);
        let wide = render_in(fake.plugin(), locale, 640, 360, false);
        audit_node(&narrow);
        audit_node(&wide);
    }
}

#[test]
fn alert_and_low_battery_banners_format_every_kind_in_zh_and_en() {
    let cases = [
        (
            DeviceAlert::AudioConnected { name: "AirPods".into(), device: AudioKind::Headphones, battery: Some(80) },
            "headphones",
            Tone::Good,
        ),
        (
            DeviceAlert::AudioDisconnected { name: "JBL".into(), device: AudioKind::Speaker },
            "speaker",
            Tone::Plain,
        ),
        (
            DeviceAlert::PeripheralConnected { name: "MX Master".into(), device: PeripheralKind::Mouse, battery: 15 },
            "mouse",
            Tone::Warn,
        ),
        (
            DeviceAlert::PeripheralConnected { name: "MX Keys".into(), device: PeripheralKind::Keyboard, battery: 75 },
            "keyboard",
            Tone::Good,
        ),
        (
            DeviceAlert::PeripheralConnected { name: "Magic Trackpad".into(), device: PeripheralKind::Trackpad, battery: 90 },
            "touchpad",
            Tone::Good,
        ),
        (DeviceAlert::PowerConnected { battery: Some(60) }, "battery-charging", Tone::Good),
        (DeviceAlert::PowerDisconnected { battery: None }, "unplug", Tone::Plain),
    ];
    let env = Env::default();
    for (alert, expected_icon, expected_tone) in cases {
        let banner = alert_banner(&alert, &env);
        assert_eq!(banner.tone, expected_tone);
        assert_eq!(banner.ttl_ms, DEVICE_ALERT_MS);
        assert_eq!(banner.icon, Some(fuyu_plugin::view::IconSource::Name(expected_icon.to_owned())));
    }
    let low = low_battery_banner(&PeripheralLowBatteryAlert { id: "m".into(), name: "MX".into(), battery: 12 }, &env);
    assert_eq!(low.tone, Tone::Warn);
    assert_eq!(low.ttl_ms, DEVICE_ALERT_MS);
    assert_eq!(low.icon, Some(fuyu_plugin::view::IconSource::Name("battery-low".to_owned())));
}
