use fuyu_plugin::Cx;
use fuyu_plugin::view::{Amount, Clock, IconSource, Level, Tone, Trail};

use crate::model::{BREAK_SNOOZE_MS, CoreKind, Target, is_water_active};
use crate::settings::{BarMetric, Config};
use crate::{Act, HealthReminders, TRAIL_BAR};

pub fn sync_bar(plugin: &mut HealthReminders, cx: &mut Cx<Act>) {
    let cfg = Config::from_env(cx);
    if !cfg.show_in_bar {
        hide(plugin, cx);
        return;
    }
    let now = cx.now_ms();
    let Some(trail) = build_trail(plugin, &cfg, now, cx) else {
        hide(plugin, cx);
        return;
    };
    cx.trail(TRAIL_BAR, &trail);
    plugin.on_bar = true;
}

fn hide(plugin: &mut HealthReminders, cx: &mut Cx<Act>) {
    if std::mem::take(&mut plugin.on_bar) {
        cx.hide_trail(TRAIL_BAR);
    }
}

fn build_trail(plugin: &HealthReminders, cfg: &Config, now: u64, cx: &Cx<Act>) -> Option<Trail> {
    if let Some(target) = plugin.active_due(cfg).into_iter().next() {
        let label = match &target {
            Target::Core(CoreKind::Sedentary) => cx.t("bar.sedentary").to_owned(),
            Target::Core(CoreKind::Water) => cx.t("bar.water").to_owned(),
            Target::Core(CoreKind::Eye) => cx.t("bar.eye").to_owned(),
            Target::Break(id) => plugin.break_display_name(id, cx),
        };
        let icon = match &target {
            Target::Core(kind) => kind.icon(),
            Target::Break(id) => plugin
                .custom_breaks
                .iter()
                .find(|item| item.id == *id)
                .map_or("bell", |item| item.icon.lucide()),
        };
        return Some(Trail::new()
            .with_icon(Some(IconSource::Name(icon.to_owned())))
            .with_text(label)
            .with_name(cx.t("bar.name").to_owned())
            .with_tone(Tone::Warn)
            .with_level(Level::Urgent));
    }

    if cfg.eye_enabled
        && let Some(until) = plugin.eye_resting_until
        && until > now
    {
        let from = until.saturating_sub(cfg.eye_rest_ms());
        return Some(Trail::new()
            .with_icon(Some(IconSource::Name("eye".into())))
            .with_text(cx.t("bar.resting").to_owned())
            .with_time(Some(Clock::Countdown(until)))
            .with_progress(Some(Amount::span(from, until)))
            .with_name(cx.t("kind.eye").to_owned())
            .with_tone(Tone::Accent)
            .with_level(Level::Active));
    }

    match cfg.bar_metric {
        BarMetric::Water if cfg.water_enabled => Some(Trail::new()
            .with_icon(Some(IconSource::Name("glass-water".into())))
            .with_text(format!("{}/{}", plugin.cups_today, cfg.water_goal_cups))
            .with_progress(Some(Amount::Value(
                (f64::from(plugin.cups_today) / f64::from(cfg.water_goal_cups.max(1))).min(1.0),
            )))
            .with_name(cx.t("kind.water").to_owned())
            .with_level(Level::Ambient)),
        BarMetric::Sedentary if cfg.sedentary_enabled => {
            Some(tracker_trail(
                "person-standing",
                cx.t("kind.sedentary"),
                &plugin.sedentary,
                cfg.sedentary_interval_ms(),
                cfg.sedentary_snooze_ms(),
                now,
                plugin.is_paused(),
            ))
        }
        _ => {
            if let Some((target, _)) = plugin.next_upcoming(cfg, now) {
                return Some(target_trail(plugin, cfg, &target, now, cx));
            }
            if cfg.water_enabled && !is_water_active(plugin.cups_today, cfg) {
                return Some(Trail::new()
                    .with_icon(Some(IconSource::Name("glass-water".into())))
                    .with_text(format!("{}/{}", plugin.cups_today, cfg.water_goal_cups))
                    .with_name(cx.t("kind.water").to_owned())
                    .with_tone(Tone::Good)
                    .with_level(Level::Ambient));
            }
            None
        }
    }
}

fn target_trail(
    plugin: &HealthReminders,
    cfg: &Config,
    target: &Target,
    now: u64,
    cx: &Cx<Act>,
) -> Trail {
    let paused = plugin.is_paused();
    match target {
        Target::Core(CoreKind::Sedentary) => tracker_trail(
            "person-standing",
            cx.t("kind.sedentary"),
            &plugin.sedentary,
            cfg.sedentary_interval_ms(),
            cfg.sedentary_snooze_ms(),
            now,
            paused,
        ),
        Target::Core(CoreKind::Water) => tracker_trail(
            "glass-water",
            cx.t("kind.water"),
            &plugin.water,
            cfg.water_interval_ms(),
            cfg.water_snooze_ms(),
            now,
            paused,
        ),
        Target::Core(CoreKind::Eye) => tracker_trail(
            "eye",
            cx.t("kind.eye"),
            &plugin.eye,
            cfg.eye_interval_ms(),
            cfg.eye_snooze_ms(),
            now,
            paused,
        ),
        Target::Break(id) => {
            let item = plugin.custom_breaks.iter().find(|item| item.id == *id);
            let icon = item.map_or("bell", |item| item.icon.lucide());
            let name = plugin.break_display_name(id, cx);
            let interval = item.map_or(30 * 60_000, |item| item.interval_ms());
            let slot = item.map(|item| &item.slot).unwrap_or(&plugin.sedentary);
            tracker_trail(icon, &name, slot, interval, BREAK_SNOOZE_MS, now, paused)
        }
    }
}

fn tracker_trail(
    icon_name: &str,
    label: &str,
    slot: &crate::model::Tracker,
    interval_ms: u64,
    snooze_ms: u64,
    now: u64,
    paused: bool,
) -> Trail {
    let left = slot.remaining(now, interval_ms);
    let mut trail = Trail::new()
        .with_icon(Some(IconSource::Name(icon_name.to_owned())))
        .with_name(label.to_owned())
        .with_level(Level::Ambient);
    if paused {
        trail.time = Some(Clock::Held(left));
        trail.tone = Tone::Dim;
    } else if let Some(until) = slot.deadline(interval_ms) {
        trail.time = Some(Clock::Countdown(until));
        if let Some((from, to)) = slot.span(interval_ms, snooze_ms) {
            trail.progress = Some(Amount::span(from, to));
        }
    } else {
        trail.time = Some(Clock::Held(left));
    }
    trail
}
