use std::collections::BTreeMap;

use fuyu_plugin::Env;
use fuyu_plugin::view::Tone;
use fuyu_system_base::timer::Pace;
use serde::{Deserialize, Serialize};

use crate::missing::{BatteryInfo, DiskInfo, GpuSource, RawProgramEntry};

pub const PAGE_INTERVAL_MS: u64 = 1_000;
pub const WIDGET_INTERVAL_MS: u64 = 2_000;
pub const GPU_INTERVAL_MS: u64 = 2_000;
pub const PROGRAMS_INTERVAL_MS: u64 = 3_000;
pub const BACKGROUND_INTERVAL_MS: u64 = 5_000;
pub const BATTERY_INTERVAL_MS: u64 = 10_000;
pub const BACKGROUND_GPU_INTERVAL_MS: u64 = 15_000;
pub const DISK_INTERVAL_MS: u64 = 30_000;
pub const SLACK_MS: u64 = 100;
pub const PROGRAMS_LIMIT: usize = 10;
pub const WIDGET_TOP_LIMIT: usize = 5;
pub const SINGLE_COLUMN_BELOW: u32 = 600;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Layout {
    #[default]
    Auto,
    Single,
    Double,
}

impl Layout {
    pub fn parse(raw: &str) -> Self {
        match raw {
            "single" => Self::Single,
            "double" => Self::Double,
            _ => Self::Auto,
        }
    }
}

pub fn is_two_columns(layout: Layout, width: u32) -> bool {
    match layout {
        Layout::Single => false,
        Layout::Double => true,
        Layout::Auto => width == 0 || width >= SINGLE_COLUMN_BELOW,
    }
}

pub fn rows_for(height: u32, columns: usize) -> usize {
    if height == 0 {
        return PROGRAMS_LIMIT;
    }
    let per_col = ((height.saturating_sub(110) + 2) / 30).max(1) as usize;
    (per_col * columns.max(1)).min(PROGRAMS_LIMIT)
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SortBy {
    #[default]
    Cpu,
    Memory,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AlertLevel {
    #[default]
    Normal,
    Warm,
    Hot,
}

impl AlertLevel {
    pub fn to_tone(self) -> Tone {
        match self {
            Self::Normal => Tone::Plain,
            Self::Warm => Tone::Warn,
            Self::Hot => Tone::Danger,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Threshold {
    pub warm: f64,
    pub hot: f64,
}

pub const CPU_THRESHOLD: Threshold = Threshold { warm: 70.0, hot: 90.0 };
pub const GPU_THRESHOLD: Threshold = Threshold { warm: 70.0, hot: 90.0 };
pub const MEMORY_THRESHOLD: Threshold = Threshold { warm: 80.0, hot: 92.0 };
pub const CPU_TEMP_THRESHOLD: Threshold = Threshold { warm: 75.0, hot: 90.0 };
pub const GPU_TEMP_THRESHOLD: Threshold = Threshold { warm: 75.0, hot: 87.0 };
pub const DISK_THRESHOLD: Threshold = Threshold { warm: 85.0, hot: 95.0 };

pub fn clamp_percent(value: f64) -> f64 {
    if !value.is_finite() {
        return 0.0;
    }
    value.clamp(0.0, 100.0)
}

pub fn round1(value: f64) -> f64 {
    if !value.is_finite() {
        return 0.0;
    }
    (value * 10.0).round() / 10.0
}

pub fn level_of(value: Option<f64>, threshold: Threshold) -> AlertLevel {
    let Some(v) = value.filter(|n| n.is_finite()) else {
        return AlertLevel::Normal;
    };
    if v >= threshold.hot {
        AlertLevel::Hot
    } else if v >= threshold.warm {
        AlertLevel::Warm
    } else {
        AlertLevel::Normal
    }
}

pub fn battery_level(percent: f64, charging: bool) -> AlertLevel {
    if charging || !percent.is_finite() {
        return AlertLevel::Normal;
    }
    if percent <= 10.0 {
        AlertLevel::Hot
    } else if percent <= 20.0 {
        AlertLevel::Warm
    } else {
        AlertLevel::Normal
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", content = "value", rename_all = "kebab-case")]
pub enum Reading<T> {
    #[default]
    Pending,
    Unsupported,
    Absent,
    Error(String),
    Ok(T),
}

impl<T> Reading<T> {
    pub fn value(&self) -> Option<&T> {
        match self {
            Self::Ok(value) => Some(value),
            _ => None,
        }
    }

    pub fn is_shown(&self) -> bool {
        !matches!(self, Self::Unsupported | Self::Absent)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct NetworkReading {
    pub down_bytes_per_sec: u64,
    pub up_bytes_per_sec: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum GpuEngineId {
    #[serde(rename = "3d")]
    ThreeD,
    Copy,
    Decode,
    Encode,
}

impl GpuEngineId {
    pub fn text_key(self) -> &'static str {
        match self {
            Self::ThreeD => "gpu.engine3d",
            Self::Copy => "gpu.engineCopy",
            Self::Decode => "gpu.engineDecode",
            Self::Encode => "gpu.engineEncode",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GpuEngine {
    pub id: GpuEngineId,
    pub percent: f64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GpuReading {
    pub name: Option<String>,
    pub percent: Option<f64>,
    pub temperature_c: Option<f64>,
    pub memory_used_bytes: Option<u64>,
    pub memory_total_bytes: Option<u64>,
    pub memory_shared: bool,
    pub power_w: Option<f64>,
    pub engines: Vec<GpuEngine>,
}

pub fn short_gpu_name(name: Option<&str>) -> String {
    let Some(raw) = name.map(str::trim).filter(|s| !s.is_empty()) else {
        return "GPU".to_owned();
    };
    let rest = ["NVIDIA ", "AMD ", "Intel(R) "]
        .into_iter()
        .find_map(|prefix| raw.strip_prefix(prefix))
        .unwrap_or(raw);
    let stripped = ["GeForce ", "Radeon(TM) ", "Radeon ", "Arc(TM) "]
        .into_iter()
        .find_map(|prefix| rest.strip_prefix(prefix))
        .unwrap_or(rest)
        .trim();
    if stripped.is_empty() {
        raw.to_owned()
    } else {
        stripped.to_owned()
    }
}

pub fn resolve_gpu(source: &GpuSource, system_memory_total: u64) -> Reading<GpuReading> {
    if let Some(shared) = &source.shared {
        let total = shared.memory_used_bytes.map(|_| system_memory_total).filter(|&n| n > 0);
        return Reading::Ok(GpuReading {
            name: shared.name.clone().filter(|s| !s.trim().is_empty()),
            percent: Some(clamp_percent(shared.percent)),
            temperature_c: None,
            memory_used_bytes: shared.memory_used_bytes,
            memory_total_bytes: total,
            memory_shared: true,
            power_w: None,
            engines: Vec::new(),
        });
    }

    let picked_adapter = source
        .adapters
        .iter()
        .filter(|adapter| !adapter.engines.is_empty())
        .max_by_key(|adapter| adapter.memory_used_bytes.unwrap_or(0));

    let counter_reading = picked_adapter.map(|adapter| {
        let mut by_type: BTreeMap<String, f64> = BTreeMap::new();
        for engine in &adapter.engines {
            let key = engine.kind.to_ascii_lowercase();
            let clamped = clamp_percent(engine.percent);
            let slot = by_type.entry(key).or_insert(0.0);
            if clamped > *slot {
                *slot = clamped;
            }
        }
        let busiest = |prefix: &str| -> f64 {
            by_type
                .iter()
                .filter(|(kind, _)| kind.starts_with(prefix))
                .map(|(_, &v)| v)
                .fold(0.0_f64, f64::max)
                .round()
        };
        let overall = by_type.values().copied().fold(0.0_f64, f64::max).round();
        let engines = vec![
            GpuEngine { id: GpuEngineId::ThreeD, percent: busiest("3d") },
            GpuEngine { id: GpuEngineId::Copy, percent: busiest("copy") },
            GpuEngine {
                id: GpuEngineId::Decode,
                percent: busiest("videodecode").max(busiest("decode")),
            },
            GpuEngine {
                id: GpuEngineId::Encode,
                percent: busiest("videoencode").max(busiest("encode")),
            },
        ];
        (
            adapter.name.clone().filter(|s| !s.trim().is_empty()),
            overall,
            adapter.memory_used_bytes,
            engines,
        )
    });

    let smi = source.nvidia.as_ref();
    if smi.is_none() && counter_reading.is_none() {
        return if source.pending { Reading::Pending } else { Reading::Absent };
    }

    let (c_name, c_percent, c_mem, c_engines) = match counter_reading {
        Some((name, percent, mem, engines)) => (name, Some(percent), mem, engines),
        None => (None, None, None, Vec::new()),
    };

    Reading::Ok(GpuReading {
        name: smi.and_then(|s| s.name.clone().filter(|n| !n.trim().is_empty())).or(c_name),
        percent: c_percent.or_else(|| smi.and_then(|s| s.percent.map(clamp_percent))),
        temperature_c: smi.and_then(|s| s.temperature_c),
        memory_used_bytes: smi.and_then(|s| s.memory_used_bytes).or(c_mem),
        memory_total_bytes: smi.and_then(|s| s.memory_total_bytes),
        memory_shared: false,
        power_w: smi.and_then(|s| s.power_w),
        engines: c_engines,
    })
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ProgramReading {
    pub name: String,
    pub count: u32,
    pub cpu_percent: f64,
    pub memory_bytes: u64,
    pub path: Option<String>,
    pub is_self: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ProgramsReading {
    pub by_cpu: Vec<ProgramReading>,
    pub by_memory: Vec<ProgramReading>,
}

pub fn decode_vis(text: &str) -> String {
    if !text.contains("M-") && !text.contains("M^") {
        return text.to_owned();
    }
    let raw = text.as_bytes();
    let mut out = Vec::with_capacity(raw.len());
    let mut i = 0;
    while i < raw.len() {
        if i + 3 < raw.len() && raw[i] == b'M' && raw[i + 1] == b'-' && raw[i + 2] == b'^' && raw[i + 3] < 0x80 {
            out.push(((raw[i + 3] ^ 0x40) & 0x7f) | 0x80);
            i += 4;
            continue;
        }
        if i + 2 < raw.len() && raw[i] == b'M' && (raw[i + 1] == b'-' || raw[i + 1] == b'^') && raw[i + 2] < 0x80 {
            let decoded = if raw[i + 1] == b'-' {
                raw[i + 2] | 0x80
            } else {
                ((raw[i + 2] ^ 0x40) & 0x7f) | 0x80
            };
            out.push(decoded);
            i += 3;
            continue;
        }
        if raw[i] >= 0x80 {
            return text.to_owned();
        }
        out.push(raw[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| text.to_owned())
}

pub fn normalize_program_name(raw: &str, macos: bool) -> String {
    let decoded = if macos { decode_vis(raw.trim()) } else { raw.trim().to_owned() };
    if macos {
        for segment in decoded.split('/') {
            if let Some(bundle) = segment.strip_suffix(".app")
                && !bundle.trim().is_empty()
            {
                return bundle.trim().to_owned();
            }
        }
        return decoded
            .rsplit('/')
            .next()
            .filter(|s| !s.is_empty())
            .unwrap_or(&decoded)
            .trim()
            .to_owned();
    }
    let base = decoded.rsplit(['\\', '/']).next().unwrap_or(&decoded);
    let stripped = if base.len() > 4 && base[base.len() - 4..].eq_ignore_ascii_case(".exe") {
        &base[..base.len() - 4]
    } else {
        base
    };
    stripped.trim().to_owned()
}

fn finish_ranked(merged: BTreeMap<String, ProgramReading>, limit: usize) -> ProgramsReading {
    let list: Vec<ProgramReading> = merged
        .into_values()
        .map(|mut item| {
            item.cpu_percent = round1(clamp_percent(item.cpu_percent));
            item
        })
        .collect();
    let mut by_cpu = list.clone();
    by_cpu.sort_by(|a, b| {
        b.cpu_percent
            .total_cmp(&a.cpu_percent)
            .then_with(|| b.memory_bytes.cmp(&a.memory_bytes))
            .then_with(|| a.name.cmp(&b.name))
    });
    by_cpu.truncate(limit);

    let mut by_memory = list;
    by_memory.sort_by(|a, b| {
        b.memory_bytes
            .cmp(&a.memory_bytes)
            .then_with(|| b.cpu_percent.total_cmp(&a.cpu_percent))
            .then_with(|| a.name.cmp(&b.name))
    });
    by_memory.truncate(limit);

    ProgramsReading { by_cpu, by_memory }
}

fn accumulate_program(merged: &mut BTreeMap<String, ProgramReading>, row: &RawProgramEntry, macos: bool) {
    let name = normalize_program_name(&row.name, macos);
    if name.is_empty() {
        return;
    }
    let entry = merged.entry(name.clone()).or_insert_with(|| ProgramReading {
        name,
        count: 0,
        cpu_percent: 0.0,
        memory_bytes: 0,
        path: None,
        is_self: false,
    });
    entry.count = entry.count.saturating_add(row.count.max(1));
    if row.cpu_percent.is_finite() && row.cpu_percent > 0.0 {
        entry.cpu_percent += row.cpu_percent;
    }
    entry.memory_bytes = entry.memory_bytes.saturating_add(row.memory_bytes);
    if entry.path.is_none() {
        entry.path = row.path.clone().filter(|p| !p.trim().is_empty());
    }
    entry.is_self |= row.is_self;
}

pub fn rank_programs(rows: &[RawProgramEntry], limit: usize, macos: bool) -> ProgramsReading {
    let mut merged = BTreeMap::new();
    for row in rows {
        accumulate_program(&mut merged, row, macos);
    }
    finish_ranked(merged, limit)
}

pub async fn rank_programs_paced(
    rows: Vec<RawProgramEntry>,
    limit: usize,
    macos: bool,
    pace: &mut Pace,
) -> ProgramsReading {
    let mut merged = BTreeMap::new();
    for row in &rows {
        accumulate_program(&mut merged, row, macos);
        let weight = 64 + row.name.len() + row.path.as_ref().map_or(0, String::len);
        pace.spend(weight).await;
    }
    finish_ranked(merged, limit)
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Readings {
    pub cpu_temperature_c: Reading<f64>,
    pub gpu: Reading<GpuReading>,
    pub network: Reading<NetworkReading>,
    pub battery: Reading<BatteryInfo>,
    pub disk: Reading<DiskInfo>,
    pub programs: Reading<ProgramsReading>,
}

fn start_reading<T>(supported: bool) -> Reading<T> {
    if supported {
        Reading::Pending
    } else {
        Reading::Unsupported
    }
}

impl Readings {
    pub fn fresh(features: MonitorFeatures) -> Self {
        Self {
            cpu_temperature_c: start_reading(features.cpu_temperature),
            gpu: start_reading(features.gpu),
            network: start_reading(features.network),
            battery: start_reading(features.battery),
            disk: start_reading(features.disk),
            programs: start_reading(features.programs),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct MonitorSample {
    pub taken_at: u64,
    pub system: String,
    pub cpu_percent: f64,
    pub cores: Vec<f64>,
    pub cpu_model: String,
    pub memory_used_bytes: u64,
    pub memory_total_bytes: u64,
    pub memory_percent: f64,
    pub uptime_sec: u64,
    pub hostname: String,
    pub arch: String,
    pub cpu_temperature_c: Reading<f64>,
    pub gpu: Reading<GpuReading>,
    pub network: Reading<NetworkReading>,
    pub battery: Reading<BatteryInfo>,
    pub disk: Reading<DiskInfo>,
    pub programs: Reading<ProgramsReading>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MonitorFeatures {
    pub cpu_temperature: bool,
    pub gpu: bool,
    pub gpu_engines: bool,
    pub gpu_temperature: bool,
    pub network: bool,
    pub battery: bool,
    pub disk: bool,
    pub programs: bool,
    pub program_icons: bool,
    pub open_task_manager: bool,
}

impl MonitorFeatures {
    pub fn for_system(system: &str) -> Self {
        let windows = system == "windows";
        let macos = system == "macos";
        let known = windows || macos;
        Self {
            cpu_temperature: windows,
            gpu: known,
            gpu_engines: windows,
            gpu_temperature: windows,
            network: known,
            battery: known,
            disk: known,
            programs: known,
            program_icons: windows,
            open_task_manager: known,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MonitorConfig {
    pub interval_ms: u64,
    pub show_on_bar: bool,
    pub bar_cpu: bool,
    pub bar_memory: bool,
    pub bar_cpu_temperature: bool,
    pub bar_gpu_temperature: bool,
    pub bar_vram: bool,
    pub bar_network: bool,
    pub bar_disk: bool,
    pub bar_battery: bool,
    pub background_history: bool,
    pub layout: Layout,
}

impl Default for MonitorConfig {
    fn default() -> Self {
        Self {
            interval_ms: 2_000,
            show_on_bar: true,
            bar_cpu: true,
            bar_memory: true,
            bar_cpu_temperature: false,
            bar_gpu_temperature: false,
            bar_vram: false,
            bar_network: false,
            bar_disk: false,
            bar_battery: false,
            background_history: false,
            layout: Layout::Auto,
        }
    }
}

impl MonitorConfig {
    pub fn read(env: &Env) -> Self {
        let raw_interval: u64 = env.setting("intervalMs");
        let interval_ms = if raw_interval == 0 {
            2_000
        } else {
            raw_interval.clamp(1_000, 10_000)
        };
        Self {
            interval_ms,
            show_on_bar: env.setting("showOnBar"),
            bar_cpu: env.setting("barCpu"),
            bar_memory: env.setting("barMemory"),
            bar_cpu_temperature: env.setting("barCpuTemperature"),
            bar_gpu_temperature: env.setting("barGpuTemperature"),
            bar_vram: env.setting("barVram"),
            bar_network: env.setting("barNetwork"),
            bar_disk: env.setting("barDisk"),
            bar_battery: env.setting("barBattery"),
            background_history: env.system() == "windows" && env.setting::<bool>("backgroundHistory"),
            layout: Layout::parse(&env.setting::<String>("layout")),
        }
    }
}

pub fn bar_has_network(config: &MonitorConfig, features: &MonitorFeatures) -> bool {
    config.show_on_bar && config.bar_network && features.network
}

pub fn bar_has_cells(config: &MonitorConfig, features: &MonitorFeatures) -> bool {
    if !config.show_on_bar {
        return false;
    }
    config.bar_cpu
        || config.bar_memory
        || (config.bar_cpu_temperature && features.cpu_temperature)
        || (config.bar_gpu_temperature && features.gpu_temperature)
        || (config.bar_vram && features.gpu)
        || (config.bar_disk && features.disk)
        || (config.bar_battery && features.battery)
        || bar_has_network(config, features)
}
