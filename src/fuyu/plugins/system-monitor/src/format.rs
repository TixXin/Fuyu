use fuyu_plugin::Env;

const KIB: f64 = 1024.0;
const MIB: f64 = KIB * 1024.0;
const GIB: f64 = MIB * 1024.0;

pub fn format_bytes(bytes: u64) -> String {
    if bytes == 0 {
        return "0 B".to_owned();
    }
    let value = bytes as f64;
    let gb = value / GIB;
    if gb >= 1.0 {
        return format!("{gb:.1} GB");
    }
    let mb = value / MIB;
    if mb >= 1.0 {
        return format!("{:.0} MB", mb.round());
    }
    let kb = (value / KIB).round().max(1.0);
    format!("{kb:.0} KB")
}

pub fn format_short_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "K", "M", "G", "T"];
    let mut value = bytes as f64;
    let mut index = 0;
    while value >= KIB && index + 1 < UNITS.len() {
        value /= KIB;
        index += 1;
    }
    if value >= 100.0 || index == 0 {
        format!("{:.0}{}", value.round(), UNITS[index])
    } else {
        format!("{value:.1}{}", UNITS[index])
    }
}

pub fn format_disk_bytes(bytes: u64, system: &str) -> String {
    if bytes == 0 {
        return "0 B".to_owned();
    }
    let step = if system == "macos" { 1000.0_f64 } else { 1024.0_f64 };
    let value = bytes as f64;
    let tb = value / step.powi(4);
    if tb >= 1.0 {
        return if tb >= 10.0 {
            format!("{tb:.1} TB")
        } else {
            format!("{tb:.2} TB")
        };
    }
    let gb = value / step.powi(3);
    if gb >= 1.0 {
        return format!("{gb:.1} GB");
    }
    let mb = value / step.powi(2);
    if mb >= 1.0 {
        return format!("{:.0} MB", mb.round());
    }
    let kb = (value / step).round().max(1.0);
    format!("{kb:.0} KB")
}

pub fn format_short_disk_bytes(bytes: u64, system: &str) -> String {
    const UNITS: [&str; 5] = ["B", "K", "M", "G", "T"];
    let step = if system == "macos" { 1000.0_f64 } else { 1024.0_f64 };
    let mut value = bytes as f64;
    let mut index = 0;
    while value >= step && index + 1 < UNITS.len() {
        value /= step;
        index += 1;
    }
    if value >= 100.0 || index == 0 {
        format!("{:.0}{}", value.round(), UNITS[index])
    } else {
        format!("{value:.1}{}", UNITS[index])
    }
}

pub fn format_rate(bytes_per_sec: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KB", "MB", "GB"];
    let mut value = bytes_per_sec as f64;
    let mut index = 0;
    while value >= KIB && index + 1 < UNITS.len() {
        value /= KIB;
        index += 1;
    }
    if value >= 100.0 || index == 0 {
        format!("{:.0} {}/s", value.round(), UNITS[index])
    } else {
        format!("{value:.1} {}/s", UNITS[index])
    }
}

pub fn format_bar_rate(bytes_per_sec: u64) -> String {
    const UNITS: [&str; 5] = ["B", "K", "M", "G", "T"];
    let mut value = bytes_per_sec as f64;
    let mut index = 0;
    while value >= 999.5 && index + 1 < UNITS.len() {
        value /= KIB;
        index += 1;
    }
    if index > 0 && value < 9.95 {
        format!("{value:.1}{}", UNITS[index])
    } else {
        format!("{:.0}{}", value.round(), UNITS[index])
    }
}

pub fn format_gb(bytes: u64) -> String {
    format!("{:.1}", bytes as f64 / GIB)
}

pub fn format_widget_memory(bytes: u64) -> String {
    if bytes == 0 {
        return "0 MB".to_owned();
    }
    let value = bytes as f64;
    let gb = value / GIB;
    if gb >= 10.0 {
        return format!("{gb:.1} GB");
    }
    if gb >= 1.0 {
        let two = format!("{gb:.2}");
        let trimmed = two.trim_end_matches('0').trim_end_matches('.');
        return format!("{trimmed} GB");
    }
    let mb = (value / MIB).round().max(1.0);
    format!("{mb:.0} MB")
}

pub fn format_uptime(seconds: u64, env: &Env) -> String {
    let days = seconds / 86_400;
    let hours = (seconds % 86_400) / 3_600;
    let minutes = (seconds % 3_600) / 60;
    if days > 0 {
        env.tf("uptime.days", &[("days", &days), ("hours", &hours), ("minutes", &minutes)])
    } else if hours > 0 {
        env.tf("uptime.hours", &[("hours", &hours), ("minutes", &minutes)])
    } else {
        env.tf("uptime.minutes", &[("minutes", &minutes)])
    }
}

pub fn recent_summary(values: &[f64], fmt: impl Fn(f64) -> String) -> Option<(String, String)> {
    if values.is_empty() {
        return None;
    }
    let sum: f64 = values.iter().copied().sum();
    let avg = sum / values.len() as f64;
    let peak = values.iter().copied().fold(0.0_f64, f64::max);
    Some((fmt(avg), fmt(peak)))
}
