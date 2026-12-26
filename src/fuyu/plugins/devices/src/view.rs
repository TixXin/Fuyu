use fuyu_plugin::view::{
    Align, Amount, Banner, ChartKind, EmptyKind, IconSource, List, Size, Tone, badge, button, chart, column, empty, icon, metric, progress, row,
    row_item, series, text,
};
use fuyu_plugin::{Env, Node};

use crate::model::batteries::{is_low_battery, sort_for_display};
use crate::model::laptop::{
    BatteryPoint, BatterySnapshot, BatteryState, battery_icon_name, battery_state_of, format_clock_hm, format_watt_hours, format_watts,
    is_laptop_battery_low,
};
use crate::model::low_battery::{ALERT_MS as LOW_ALERT_MS, PeripheralLowBatteryAlert};
use crate::model::{AudioKind, DeviceAlert, PeripheralKind};
use crate::{Act, DEVICE_ALERT_MS, Devices};

const NARROW_WIDTH: u32 = 340;
const LOW_ALERT_THRESHOLD: u8 = 20;

fn audio_icon(device: AudioKind) -> &'static str {
    match device {
        AudioKind::Speaker => "speaker",
        AudioKind::Headphones | AudioKind::Headset => "headphones",
    }
}

fn peripheral_icon(device: PeripheralKind) -> &'static str {
    match device {
        PeripheralKind::Mouse => "mouse",
        PeripheralKind::Keyboard => "keyboard",
        PeripheralKind::Trackpad => "touchpad",
    }
}

pub fn alert_banner(alert: &DeviceAlert, env: &Env) -> Banner {
    let (symbol, title, tone, battery) = match alert {
        DeviceAlert::AudioConnected { name, device, battery } => {
            (audio_icon(*device), env.tf("alert.connected", &[("name", name)]), Tone::Good, *battery)
        }
        DeviceAlert::AudioDisconnected { name, device } => {
            (audio_icon(*device), env.tf("alert.disconnected", &[("name", name)]), Tone::Plain, None)
        }
        DeviceAlert::PeripheralConnected { name, device, battery } => {
            let tone = if *battery <= LOW_ALERT_THRESHOLD { Tone::Warn } else { Tone::Good };
            (peripheral_icon(*device), env.tf("alert.connected", &[("name", name)]), tone, Some(*battery))
        }
        DeviceAlert::PowerConnected { battery } => ("battery-charging", env.t("alert.charging").to_owned(), Tone::Good, *battery),
        DeviceAlert::PowerDisconnected { battery } => ("unplug", env.t("alert.unplugged").to_owned(), Tone::Plain, *battery),
    };
    let body = battery.map_or_else(String::new, |percent| env.tf("alert.battery", &[("percent", &percent)]));
    Banner::new()
        .with_title(title)
        .with_body(body)
        .with_icon(Some(IconSource::Name(symbol.to_owned())))
        .with_tone(tone)
        .with_ttl_ms(DEVICE_ALERT_MS)
}

pub fn low_battery_banner(alert: &PeripheralLowBatteryAlert, env: &Env) -> Banner {
    Banner::new()
        .with_title(env.tf("alert.batteryLow", &[("name", &alert.name)]))
        .with_body(env.tf("alert.battery", &[("percent", &alert.battery)]))
        .with_icon(Some(IconSource::Name("battery-low".to_owned())))
        .with_tone(Tone::Warn)
        .with_ttl_ms(LOW_ALERT_MS)
}

pub fn format_duration(minutes: u32, env: &Env) -> String {
    let total = minutes.max(1);
    let hours = total / 60;
    let mins = total % 60;
    if hours == 0 {
        env.tf("battery.durationMinutes", &[("m", &mins)])
    } else if mins == 0 {
        env.tf("battery.durationHours", &[("h", &hours)])
    } else {
        env.tf("battery.durationHoursMinutes", &[("h", &hours), ("m", &mins)])
    }
}

pub fn format_ago(minutes: u32, env: &Env) -> String {
    if minutes == 0 {
        env.t("peripherals.justNow").to_owned()
    } else if minutes < 60 {
        env.tf("peripherals.minutesAgo", &[("n", &minutes)])
    } else {
        let hours = minutes / 60;
        env.tf("peripherals.hoursAgo", &[("n", &hours)])
    }
}

fn local_clock(at_ms: u64, env: &Env) -> String {
    let offset_ms = env.local_ms() as i128 - env.now_ms() as i128;
    let shifted = (at_ms as i128 + offset_ms).max(0) as u64;
    format_clock_hm(shifted)
}

fn curve_section(points: &[BatteryPoint], picked: Option<usize>, env: &Env) -> Node {
    let labels: Vec<String> = points.iter().map(|point| local_clock(point.at, env)).collect();
    let values = points.iter().map(|point| Some(f64::from(point.level)));
    let graph = chart(env.t("battery.curveName"), ChartKind::Area)
        .series(series(env.t("battery.curveSeries"), values).tone(Tone::Accent))
        .labels(labels)
        .range(Some(0.0), Some(100.0))
        .unit("%")
        .height(96)
        .legend(false)
        .on_pick(Act::PickCurvePoint);
    let detail = match picked.and_then(|index| points.get(index)) {
        Some(point) => {
            let clock = local_clock(point.at, env);
            let key = if point.plugged_in { "battery.curvePointPlugged" } else { "battery.curvePointBattery" };
            text(env.tf(key, &[("clock", &clock), ("percent", &point.level)])).size(Size::S)
        }
        None => text(env.t("battery.curveHint")).dim().size(Size::S),
    };
    column([Node::from(graph), detail.into()]).gap(Size::Xs).into()
}

fn laptop_details(snapshot: BatterySnapshot, narrow: bool, env: &Env) -> Node {
    let state_key = match battery_state_of(&snapshot) {
        BatteryState::Charging => "battery.charging",
        BatteryState::Charged => "battery.charged",
        BatteryState::PluggedIn => "battery.pluggedIn",
        BatteryState::OnBattery => "battery.onBattery",
    };
    let eta = if snapshot.plugged_in {
        snapshot.time_to_full_minutes.map(|mins| env.tf("battery.fullIn", &[("time", &format_duration(mins, env))]))
    } else {
        snapshot.remaining_minutes.map(|mins| env.tf("battery.remaining", &[("time", &format_duration(mins, env))]))
    };
    let summary = eta.unwrap_or_else(|| env.t(state_key).to_owned());
    let low = is_laptop_battery_low(&snapshot);
    let tone = if low { Tone::Warn } else { Tone::Accent };
    let mut parts = column(Vec::<Node>::new()).gap(Size::S);
    if let Some(level) = snapshot.level {
        let head_icon = icon(battery_icon_name(Some(&snapshot))).tone(tone);
        let reading = metric(level).unit("%").caption(summary.clone());
        let head = if narrow {
            column([Node::from(row([Node::from(head_icon), text(summary).size(Size::S).into()]).gap(Size::Xs)), reading.into()]).gap(Size::Xs)
        } else {
            row([Node::from(head_icon), reading.into()]).gap(Size::S).align(Align::Center)
        };
        parts = parts.push(head);
        parts = parts.push(progress(env.t("battery.title"), Amount::Value(f64::from(level) / 100.0)).tone(tone));
    } else {
        parts = parts.push(text(summary).dim());
    }
    let mut extras = Vec::new();
    if let Some(rate) = snapshot.rate_mw.filter(|rate| rate.unsigned_abs() >= 100) {
        extras.push(format_watts(rate));
    }
    if let (Some(current), Some(full)) = (snapshot.current_mwh, snapshot.full_charge_mwh) {
        extras.push(format!("{} / {}", format_watt_hours(current), format_watt_hours(full)));
    } else if let (Some(full), Some(design)) = (snapshot.full_charge_mwh, snapshot.design_mwh) {
        extras.push(format!("{} / {}", format_watt_hours(full), format_watt_hours(design)));
    }
    if let Some(health) = snapshot.health_percent {
        extras.push(env.tf("battery.health", &[("percent", &health)]));
    }
    if !extras.is_empty() {
        parts = parts.push(text(extras.join(" · ")).dim().size(Size::S));
    }
    parts.into()
}

fn power_section(plugin: &Devices, narrow: bool, env: &Env) -> Node {
    let mut section = column(Vec::<Node>::new()).card().title(env.t("page.power")).gap(Size::S);
    if let Some(why) = &plugin.power_error {
        let message = text(env.tf("page.powerError", &[("why", why)])).tone(Tone::Danger).size(Size::S);
        let retry = button(env.t("page.retry")).icon("refresh-cw").busy(plugin.refreshing).on(Act::Refresh);
        section = section.push(message).push(retry);
    } else if let Some(on_battery) = plugin.on_battery {
        let (symbol, label, tone) = if on_battery {
            ("battery", env.t("page.powerOnBattery"), Tone::Plain)
        } else {
            ("plug", env.t("page.powerPluggedIn"), Tone::Good)
        };
        let status = if narrow {
            column([Node::from(icon(symbol).tone(tone)), text(label).into()]).gap(Size::Xs)
        } else {
            row([Node::from(icon(symbol).tone(tone)), text(label).grow().into()]).gap(Size::S).align(Align::Center)
        };
        section = section.push(status);
    } else {
        section = section.push(empty(env.t("page.loading")).kind(EmptyKind::Loading));
    }
    if !plugin.legacy_done && plugin.legacy_failures > 0 {
        section = section.push(text(env.t("page.legacyRetrying")).dim().size(Size::S));
    }
    section.into()
}

fn battery_section(plugin: &Devices, narrow: bool, env: &Env) -> Node {
    let mut section = column(Vec::<Node>::new()).card().title(env.t("page.laptop")).gap(Size::S);
    match plugin.laptop {
        Some(snapshot) => section = section.push(laptop_details(snapshot, narrow, env)),
        None => {
            section = section.push(
                empty(env.t("battery.unavailable"))
                    .hint(env.t("battery.unavailableHint"))
                    .icon("battery"),
            );
        }
    }
    if plugin.show_curve && plugin.battery_history.len() >= 2 {
        section = section.push(curve_section(&plugin.battery_history, plugin.picked_point, env));
    }
    section.into()
}

fn peripherals_section(plugin: &Devices, env: &Env) -> Node {
    let mut section = column(Vec::<Node>::new()).card().title(env.t("page.peripherals")).gap(Size::S);
    if !plugin.peripherals.is_empty() {
        let ordered = sort_for_display(&plugin.peripherals);
        let threshold = plugin.low_battery_threshold;
        let items = List::of(
            "peripherals",
            ordered.iter().map(|item| {
                let low = is_low_battery(item.battery, threshold);
                let tone = if low { Tone::Warn } else { Tone::Plain };
                let mut entry = row_item(item.id.as_str(), item.name.as_str())
                    .lead(icon(item.kind.icon_name()).tone(tone))
                    .trail(badge(format!("{}%", item.battery)).tone(tone));
                if let Some(minutes) = item.last_seen_minutes {
                    let ago = format_ago(minutes, env);
                    entry = entry.meta(text(env.tf("peripherals.last", &[("ago", &ago)])).dim().size(Size::S));
                } else {
                    let label = env.tf("peripherals.level", &[("name", &item.name), ("percent", &item.battery)]);
                    entry = entry.meta(progress(label, Amount::Value(f64::from(item.battery) / 100.0)).tone(tone));
                }
                entry
            }),
        );
        section = section.push(items);
    } else if plugin.peripherals_loaded {
        section = section.push(empty(env.t("peripherals.empty")).hint(env.t("peripherals.emptyHint")).icon("headphones"));
    } else {
        section = section.push(
            empty(env.t("peripherals.unavailable"))
                .hint(env.t("peripherals.unavailableHint"))
                .icon("headphones"),
        );
    }
    section.into()
}

pub fn page(plugin: &Devices, env: &Env) -> Node {
    let narrow = env.frame().width > 0 && env.frame().width < NARROW_WIDTH;
    let refresh = button(env.t("page.refresh")).icon("refresh-cw").busy(plugin.refreshing).on(Act::Refresh);
    let header = if narrow {
        column([Node::from(text(env.t("page.title")).bold()), refresh.into()]).gap(Size::Xs)
    } else {
        row([Node::from(text(env.t("page.title")).bold().grow()), refresh.into()])
            .gap(Size::S)
            .align(Align::Between)
    };
    column([
        Node::from(header),
        power_section(plugin, narrow, env),
        battery_section(plugin, narrow, env),
        peripherals_section(plugin, env),
    ])
    .gap(Size::M)
    .padded()
    .into()
}
