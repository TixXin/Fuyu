use fuyu_plugin::Env;
use fuyu_plugin::view::{IconSource, Level, Trail};

use crate::format::{
    format_bar_rate, format_bytes, format_disk_bytes, format_rate, format_short_bytes, format_short_disk_bytes,
};
use crate::model::{
    AlertLevel, CPU_TEMP_THRESHOLD, CPU_THRESHOLD, DISK_THRESHOLD, GPU_TEMP_THRESHOLD, MEMORY_THRESHOLD,
    MonitorConfig, MonitorFeatures, MonitorSample, battery_level, level_of,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BarCell {
    pub key: &'static str,
    pub value: String,
    pub label: String,
    pub title: String,
    pub level: AlertLevel,
}

impl BarCell {
    pub fn display_text(&self) -> String {
        if self.label.is_empty() {
            self.value.clone()
        } else {
            format!("{} {}", self.value, self.label)
        }
    }
}

pub fn bar_cells(
    sample: &MonitorSample,
    config: &MonitorConfig,
    features: &MonitorFeatures,
    env: &Env,
) -> Vec<BarCell> {
    if !config.show_on_bar {
        return Vec::new();
    }
    let mut cells = Vec::new();

    if config.bar_cpu {
        cells.push(BarCell {
            key: "cpu",
            value: format!("{:.0}%", sample.cpu_percent.round()),
            label: env.t("bar.cpu").to_owned(),
            title: format!("CPU {:.1}%", sample.cpu_percent),
            level: level_of(Some(sample.cpu_percent), CPU_THRESHOLD),
        });
    }

    if config.bar_memory {
        cells.push(BarCell {
            key: "memory",
            value: format!("{:.0}%", sample.memory_percent.round()),
            label: env.t("bar.memory").to_owned(),
            title: format!(
                "{} {} / {}",
                env.t("memory.title"),
                format_bytes(sample.memory_used_bytes),
                format_bytes(sample.memory_total_bytes)
            ),
            level: level_of(Some(sample.memory_percent), MEMORY_THRESHOLD),
        });
    }

    if config.bar_cpu_temperature
        && features.cpu_temperature
        && let Some(&temp) = sample.cpu_temperature_c.value()
    {
        let rounded = temp.round();
        cells.push(BarCell {
            key: "cpu-temperature",
            value: format!("{rounded:.0}°"),
            label: env.t("bar.cpu").to_owned(),
            title: format!("{} {rounded:.0}°C", env.t("cpu.temperature")),
            level: level_of(Some(temp), CPU_TEMP_THRESHOLD),
        });
    }

    if config.bar_gpu_temperature
        && features.gpu_temperature
        && let Some(temp) = sample.gpu.value().and_then(|g| g.temperature_c)
    {
        let rounded = temp.round();
        cells.push(BarCell {
            key: "gpu-temperature",
            value: format!("{rounded:.0}°"),
            label: env.t("bar.gpu").to_owned(),
            title: format!("{} {rounded:.0}°C", env.t("gpu.temperature")),
            level: level_of(Some(temp), GPU_TEMP_THRESHOLD),
        });
    }

    if config.bar_vram
        && features.gpu
        && let Some(gpu) = sample.gpu.value()
        && let Some(used) = gpu.memory_used_bytes
    {
        let label = if gpu.memory_shared { env.t("bar.gpu") } else { env.t("bar.vram") };
        let head = if gpu.memory_shared { env.t("gpu.shared") } else { env.t("gpu.vram") };
        let title = match gpu.memory_total_bytes.filter(|&t| t > 0) {
            Some(total) => format!("{head} {} / {}", format_bytes(used), format_bytes(total)),
            None => format!("{head} {}", format_bytes(used)),
        };
        let level = match gpu.memory_total_bytes.filter(|&t| t > 0) {
            Some(total) => level_of(Some((used as f64 / total as f64) * 100.0), MEMORY_THRESHOLD),
            None => AlertLevel::Normal,
        };
        cells.push(BarCell {
            key: "vram",
            value: format_short_bytes(used),
            label: label.to_owned(),
            title,
            level,
        });
    }

    if config.bar_network
        && features.network
        && let Some(net) = sample.network.value()
    {
        let down = format_bar_rate(net.down_bytes_per_sec);
        let up = format_bar_rate(net.up_bytes_per_sec);
        cells.push(BarCell {
            key: "network",
            value: format!("↓{down} ↑{up}"),
            label: String::new(),
            title: format!(
                "{} {} · {} {}",
                env.t("network.download"),
                format_rate(net.down_bytes_per_sec),
                env.t("network.upload"),
                format_rate(net.up_bytes_per_sec)
            ),
            level: AlertLevel::Normal,
        });
    }

    if config.bar_disk
        && features.disk
        && let Some(disk) = sample.disk.value()
    {
        let used_percent = if disk.total_bytes > 0 {
            (disk.total_bytes.saturating_sub(disk.free_bytes) as f64 / disk.total_bytes as f64) * 100.0
        } else {
            0.0
        };
        let free = format_disk_bytes(disk.free_bytes, &sample.system);
        let total = format_disk_bytes(disk.total_bytes, &sample.system);
        let mount = disk.mount.trim();
        let title = if !mount.is_empty() && mount != "/" {
            env.tf("disk.hoverMount", &[("mount", &mount), ("free", &free), ("total", &total)])
        } else {
            env.tf("disk.hoverRoot", &[("free", &free), ("total", &total)])
        };
        cells.push(BarCell {
            key: "disk",
            value: format_short_disk_bytes(disk.free_bytes, &sample.system),
            label: env.t("bar.disk").to_owned(),
            title,
            level: level_of(Some(used_percent), DISK_THRESHOLD),
        });
    }

    if config.bar_battery
        && features.battery
        && let Some(bat) = sample.battery.value()
    {
        let state_text = if bat.charging {
            env.t("battery.charging")
        } else if bat.plugged_in {
            env.t("battery.pluggedIn")
        } else {
            env.t("battery.onBattery")
        };
        let prefix = if bat.charging { "⚡" } else { "" };
        let value = format!("{prefix}{:.0}%", bat.percent.round());
        cells.push(BarCell {
            key: "battery",
            value: value.clone(),
            label: env.t("bar.battery").to_owned(),
            title: format!("{} {value} · {state_text}", env.t("battery.title")),
            level: battery_level(bat.percent, bat.charging),
        });
    }

    cells
}

pub fn build_trail(
    sample: Option<&MonitorSample>,
    config: &MonitorConfig,
    features: &MonitorFeatures,
    env: &Env,
) -> Option<Trail> {
    let sample = sample?;
    let cells = bar_cells(sample, config, features, env);
    if cells.is_empty() {
        return None;
    }
    let worst = cells.iter().map(|c| c.level).max().unwrap_or(AlertLevel::Normal);
    let text = cells.iter().map(BarCell::display_text).collect::<Vec<_>>().join("  ");
    let name = cells.iter().map(|c| c.title.as_str()).collect::<Vec<_>>().join(" · ");
    Some(Trail::new()
        .with_icon(Some(IconSource::Name("activity".to_owned())))
        .with_text(text)
        .with_name(name)
        .with_tone(worst.to_tone())
        .with_level(Level::Ambient))
}
