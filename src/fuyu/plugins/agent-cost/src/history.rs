use std::collections::BTreeMap;

use crate::{
    day::{parse_date_parts, shift_date, weekday_sun0},
    entries::AgentSource,
};

pub const KEEP_DAYS: i32 = 400;
pub const MAX_FILE_ENTRIES: usize = 2_000;
pub const MAX_HISTORY_BYTES: usize = 2 * 1024 * 1024;
pub const SCAN_INTERVAL_MS: i64 = 10 * 60 * 1_000;
pub const MAX_HEATMAP_WEEKS: usize = 53;
pub const MIN_HEATMAP_WEEKS: usize = 14;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TokenCounts {
    pub input: u64,
    pub output: u64,
    pub cache_write: u64,
    pub cache_read: u64,
}

impl TokenCounts {
    pub fn is_empty(&self) -> bool {
        self.input == 0 && self.output == 0 && self.cache_write == 0 && self.cache_read == 0
    }

    pub fn total(&self) -> u64 {
        self.input
            .saturating_add(self.output)
            .saturating_add(self.cache_write)
            .saturating_add(self.cache_read)
    }

    pub fn cache_total(&self) -> u64 {
        self.cache_write.saturating_add(self.cache_read)
    }

    pub fn add_assign(&mut self, other: Self) {
        self.input = self.input.saturating_add(other.input);
        self.output = self.output.saturating_add(other.output);
        self.cache_write = self.cache_write.saturating_add(other.cache_write);
        self.cache_read = self.cache_read.saturating_add(other.cache_read);
    }

    pub fn plus(mut self, other: Self) -> Self {
        self.add_assign(other);
        self
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DayTokens {
    pub claude: TokenCounts,
    pub codex: TokenCounts,
}

impl DayTokens {
    pub fn is_empty(&self) -> bool {
        self.claude.is_empty() && self.codex.is_empty()
    }

    pub fn total(&self) -> u64 {
        self.claude.total().saturating_add(self.codex.total())
    }

    pub fn add_source(&mut self, source: AgentSource, counts: TokenCounts) {
        match source {
            AgentSource::Claude => self.claude.add_assign(counts),
            AgentSource::Codex => self.codex.add_assign(counts),
        }
    }

    pub fn add_assign(&mut self, other: &Self) {
        self.claude.add_assign(other.claude);
        self.codex.add_assign(other.codex);
    }

    pub fn filtered(&self, claude_on: bool, codex_on: bool) -> Self {
        Self {
            claude: if claude_on {
                self.claude
            } else {
                TokenCounts::default()
            },
            codex: if codex_on {
                self.codex
            } else {
                TokenCounts::default()
            },
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TokenHistoryDay {
    pub date: String,
    pub claude: TokenCounts,
    pub codex: TokenCounts,
}

impl TokenHistoryDay {
    pub fn total(&self) -> u64 {
        self.claude.total().saturating_add(self.codex.total())
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TokenRange {
    Day,
    Week,
    #[default]
    Month,
    Year,
}

impl TokenRange {
    pub fn id(self) -> &'static str {
        match self {
            Self::Day => "1D",
            Self::Week => "1W",
            Self::Month => "1M",
            Self::Year => "1Y",
        }
    }

    pub fn parse(id: &str) -> Self {
        match id {
            "1D" => Self::Day,
            "1W" => Self::Week,
            "1Y" => Self::Year,
            _ => Self::Month,
        }
    }

    pub fn days(self) -> i32 {
        match self {
            Self::Day => 1,
            Self::Week => 7,
            Self::Month => 30,
            Self::Year => 365,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TokenOverview {
    pub day: u64,
    pub week: u64,
    pub month: u64,
    pub year: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SourceSlice {
    pub source: AgentSource,
    pub total: u64,
    pub share: f64,
    pub percent: u32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SourceShare {
    pub total: u64,
    pub slices: Vec<SourceSlice>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HeatmapCell {
    pub date: String,
    pub total: u64,
    pub level: u8,
    pub claude: TokenCounts,
    pub codex: TokenCounts,
    pub future: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MonthLabel {
    pub column: usize,
    pub month: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HeatmapGrid {
    pub weeks: usize,
    pub first_day: String,
    pub cells: Vec<HeatmapCell>,
    pub month_labels: Vec<MonthLabel>,
    pub max_total: u64,
}

fn format_scaled(value: f64, unit: &str) -> String {
    let rounded = ((value + 1e-9) * 10.0).round() / 10.0;
    let fixed = format!("{rounded:.1}");
    let body = fixed.strip_suffix(".0").unwrap_or(&fixed);
    format!("{body}{unit}")
}

pub fn format_compact_tokens(count: u64) -> String {
    if count == 0 {
        return "0".to_owned();
    }
    if count < 1_000 {
        return count.to_string();
    }
    if count < 1_000_000 {
        let k = count as f64 / 1_000.0;
        if k >= 999.95 {
            return "1M".to_owned();
        }
        return format_scaled(k, "K");
    }
    if count < 1_000_000_000 {
        let m = count as f64 / 1_000_000.0;
        if m >= 999.95 {
            return "1B".to_owned();
        }
        return format_scaled(m, "M");
    }
    format_scaled(count as f64 / 1_000_000_000.0, "B")
}

pub fn compute_overview(days: &[TokenHistoryDay], today_key: &str) -> TokenOverview {
    let start_week = shift_date(today_key, -6);
    let start_month = shift_date(today_key, -29);
    let start_year = shift_date(today_key, -364);
    let mut overview = TokenOverview::default();
    for entry in days {
        if entry.date.as_str() > today_key || entry.date < start_year {
            continue;
        }
        let total = entry.total();
        if total == 0 {
            continue;
        }
        overview.year = overview.year.saturating_add(total);
        if entry.date >= start_month {
            overview.month = overview.month.saturating_add(total);
        }
        if entry.date >= start_week {
            overview.week = overview.week.saturating_add(total);
        }
        if entry.date == today_key {
            overview.day = overview.day.saturating_add(total);
        }
    }
    overview
}

pub fn compute_share(
    days: &[TokenHistoryDay],
    today_key: &str,
    range: TokenRange,
) -> SourceShare {
    let start_key = shift_date(today_key, -(range.days() - 1));
    let mut claude = 0_u64;
    let mut codex = 0_u64;
    for entry in days {
        if entry.date.as_str() > today_key || entry.date < start_key {
            continue;
        }
        claude = claude.saturating_add(entry.claude.total());
        codex = codex.saturating_add(entry.codex.total());
    }
    let total = claude.saturating_add(codex);
    if total == 0 {
        return SourceShare::default();
    }
    let mut raw = Vec::new();
    if claude > 0 {
        raw.push((AgentSource::Claude, claude));
    }
    if codex > 0 {
        raw.push((AgentSource::Codex, codex));
    }
    raw.sort_by(|a, b| {
        b.1.cmp(&a.1).then_with(|| match (a.0, b.0) {
            (AgentSource::Claude, AgentSource::Codex) => std::cmp::Ordering::Less,
            (AgentSource::Codex, AgentSource::Claude) => std::cmp::Ordering::Greater,
            _ => std::cmp::Ordering::Equal,
        })
    });
    if raw.len() == 1 {
        let (source, count) = raw[0];
        return SourceShare {
            total,
            slices: vec![SourceSlice {
                source,
                total: count,
                share: 1.0,
                percent: 100,
            }],
        };
    }
    let exact_first = (raw[0].1 as f64 / total as f64) * 100.0;
    let first_pct = (exact_first.round() as i32).clamp(1, 99) as u32;
    let second_pct = 100 - first_pct;
    SourceShare {
        total,
        slices: vec![
            SourceSlice {
                source: raw[0].0,
                total: raw[0].1,
                share: raw[0].1 as f64 / total as f64,
                percent: first_pct,
            },
            SourceSlice {
                source: raw[1].0,
                total: raw[1].1,
                share: raw[1].1 as f64 / total as f64,
                percent: second_pct,
            },
        ],
    }
}

fn quantile(sorted: &[u64], ratio: f64) -> u64 {
    if sorted.is_empty() {
        return 0;
    }
    let last = sorted.len() - 1;
    let idx = ((last as f64) * ratio).floor().clamp(0.0, last as f64) as usize;
    sorted[idx]
}

pub fn heatmap_level(total: u64, sorted_non_zero: &[u64]) -> u8 {
    if total == 0 || sorted_non_zero.is_empty() {
        return 0;
    }
    let max = *sorted_non_zero.last().unwrap_or(&0);
    if sorted_non_zero.len() < 4 || max == sorted_non_zero[0] {
        let ratio = total as f64 / max as f64;
        return if ratio >= 0.75 {
            4
        } else if ratio >= 0.5 {
            3
        } else if ratio >= 0.25 {
            2
        } else {
            1
        };
    }
    let q1 = quantile(sorted_non_zero, 0.25);
    let q2 = quantile(sorted_non_zero, 0.5);
    let q3 = quantile(sorted_non_zero, 0.75);
    if total > q3 {
        4
    } else if total > q2 {
        3
    } else if total > q1 {
        2
    } else {
        1
    }
}

pub fn visible_heatmap_weeks(container_width: u32) -> usize {
    if container_width == 0 {
        return MAX_HEATMAP_WEEKS;
    }
    let fit = ((container_width as usize) + 3) / 10;
    fit.clamp(MIN_HEATMAP_WEEKS, MAX_HEATMAP_WEEKS)
}

pub fn build_heatmap_grid(
    days: &[TokenHistoryDay],
    today_key: &str,
    weeks: usize,
) -> HeatmapGrid {
    let safe_weeks = weeks.clamp(1, MAX_HEATMAP_WEEKS);
    let today_dow = i32::from(weekday_sun0(today_key));
    let this_week_sunday = shift_date(today_key, -today_dow);
    let start_key = shift_date(&this_week_sunday, -((safe_weeks as i32 - 1) * 7));

    let by_date: BTreeMap<&str, &TokenHistoryDay> =
        days.iter().map(|day| (day.date.as_str(), day)).collect();
    let mut non_zero = Vec::new();
    let mut raw_cells = Vec::with_capacity(safe_weeks * 7);

    for col in 0..safe_weeks {
        for row in 0..7 {
            let offset = (col * 7 + row) as i32;
            let date = shift_date(&start_key, offset);
            let future = date.as_str() > today_key;
            let found = (!future).then(|| by_date.get(date.as_str()).copied()).flatten();
            let total = found.map_or(0, TokenHistoryDay::total);
            if total > 0 {
                non_zero.push(total);
            }
            raw_cells.push((date, found, total, future));
        }
    }

    non_zero.sort_unstable();
    let max_total = non_zero.last().copied().unwrap_or(0);

    let cells: Vec<HeatmapCell> = raw_cells
        .into_iter()
        .map(|(date, found, total, future)| HeatmapCell {
            date,
            total,
            level: if future {
                0
            } else {
                heatmap_level(total, &non_zero)
            },
            claude: found.map(|day| day.claude).unwrap_or_default(),
            codex: found.map(|day| day.codex).unwrap_or_default(),
            future,
        })
        .collect();

    let mut month_labels: Vec<MonthLabel> = Vec::new();
    let mut prev_month: Option<u32> = None;
    for col in 0..safe_weeks {
        let slice = &cells[col * 7..(col + 1) * 7];
        let Some(rep) = slice.iter().find(|cell| !cell.future) else {
            continue;
        };
        let Some((_, month, _)) = parse_date_parts(&rep.date) else {
            continue;
        };
        if prev_month != Some(month) {
            if month_labels.last().is_none_or(|last| col - last.column >= 3) {
                month_labels.push(MonthLabel { column: col, month });
            } else if month_labels.len() == 1 {
                month_labels[0] = MonthLabel { column: col, month };
            }
            prev_month = Some(month);
        }
    }

    HeatmapGrid {
        weeks: safe_weeks,
        first_day: start_key,
        cells,
        month_labels,
        max_total,
    }
}
