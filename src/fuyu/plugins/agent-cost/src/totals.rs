use std::collections::{BTreeMap, BTreeSet};

use crate::{
    day::{HOUR_MS, Periods},
    entries::CostEntry,
    prices::{Price, PriceTable, lookup, strip_date},
};

pub const BLOCK_MS: i64 = 5 * HOUR_MS;
pub const DEFAULT_BREAKDOWN_LIMIT: usize = 8;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct CostTotals {
    pub five_hour: f64,
    pub block_start: Option<i64>,
    pub block_end: Option<i64>,
    pub today: f64,
    pub week: f64,
    pub unpriced: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct CostBreakdownItem {
    pub key: String,
    pub label: String,
    pub path: Option<String>,
    pub today: f64,
    pub week: f64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct CostBreakdown {
    pub by_project: Vec<CostBreakdownItem>,
    pub by_model: Vec<CostBreakdownItem>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct CostReport {
    pub claude: CostTotals,
    pub codex: CostTotals,
    pub breakdown: CostBreakdown,
    pub day_start: i64,
    pub week_start: i64,
    pub read_at: i64,
    pub prices_updated_at: Option<i64>,
}

impl CostReport {
    pub fn today_total(&self) -> f64 {
        round_cents(self.claude.today + self.codex.today)
    }

    pub fn week_total(&self) -> f64 {
        round_cents(self.claude.week + self.codex.week)
    }

    pub fn five_hour_total(&self) -> f64 {
        round_cents(self.claude.five_hour + self.codex.five_hour)
    }

    pub fn unpriced_models(&self) -> Vec<String> {
        let mut all = BTreeSet::new();
        for model in self.claude.unpriced.iter().chain(&self.codex.unpriced) {
            all.insert(model.clone());
        }
        all.into_iter().collect()
    }

    pub fn is_empty(&self) -> bool {
        self.today_total() <= 0.0
            && self.week_total() <= 0.0
            && self.five_hour_total() <= 0.0
            && self.claude.unpriced.is_empty()
            && self.codex.unpriced.is_empty()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BreakdownTab {
    #[default]
    Overview,
    Project,
    Model,
}

impl BreakdownTab {
    pub fn id(self) -> &'static str {
        match self {
            Self::Overview => "overview",
            Self::Project => "project",
            Self::Model => "model",
        }
    }

    pub fn parse(id: &str) -> Self {
        match id {
            "project" => Self::Project,
            "model" => Self::Model,
            _ => Self::Overview,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BreakdownPeriod {
    #[default]
    Day,
    Week,
}

impl BreakdownPeriod {
    pub fn id(self) -> &'static str {
        match self {
            Self::Day => "day",
            Self::Week => "week",
        }
    }

    pub fn parse(id: &str) -> Self {
        match id {
            "week" => Self::Week,
            _ => Self::Day,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct RankedRow {
    pub key: String,
    pub label: String,
    pub path: Option<String>,
    pub today: f64,
    pub week: f64,
    pub amount: f64,
    pub share: f64,
    pub is_other: bool,
    pub other_count: usize,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct RankedBreakdown {
    pub total: f64,
    pub today_total: f64,
    pub week_total: f64,
    pub rows: Vec<RankedRow>,
}

pub fn entry_cost(entry: &CostEntry, price: Option<&Price>) -> Option<f64> {
    if let Some(cost) = entry.cost_usd {
        return Some(cost);
    }
    let price = price?;
    let tokens = &entry.tokens;
    let cache_write = price.cache_write.unwrap_or(0.0);
    let base = tokens.input as f64 * price.input
        + tokens.output as f64 * price.output
        + tokens.cache_write as f64 * cache_write
        + tokens.cache_write_hour as f64 * price.cache_write_hour.unwrap_or(cache_write)
        + tokens.cache_read as f64 * price.cache_read.unwrap_or(0.0);
    Some(if entry.fast {
        base * price.fast_multiplier()
    } else {
        base
    })
}

fn floor_hour(at_ms: i64) -> i64 {
    at_ms.div_euclid(HOUR_MS) * HOUR_MS
}

pub fn active_block(times: &[i64], now_ms: i64) -> Option<(i64, i64)> {
    let mut start: Option<i64> = None;
    let mut last = i64::MIN;
    for &at in times {
        match start {
            Some(begun) if at - begun <= BLOCK_MS && at - last <= BLOCK_MS => {}
            _ => start = Some(floor_hour(at)),
        }
        last = at;
    }
    let start = start?;
    (now_ms - last < BLOCK_MS && now_ms < start + BLOCK_MS).then_some((start, start + BLOCK_MS))
}

pub fn round_cents(value: f64) -> f64 {
    (value * 10_000.0).round() / 10_000.0
}

pub fn totals(entries: &[&CostEntry], table: &PriceTable, periods: Periods) -> CostTotals {
    let mut seen = BTreeSet::new();
    let mut unique = Vec::with_capacity(entries.len());
    for entry in entries {
        if entry.key.as_ref().is_none_or(|key| seen.insert(key.as_str())) {
            unique.push(*entry);
        }
    }
    let mut times: Vec<i64> = unique
        .iter()
        .filter(|entry| entry.at_ms <= periods.now_ms)
        .map(|entry| entry.at_ms)
        .collect();
    times.sort_unstable();
    let block = active_block(&times, periods.now_ms);
    let mut result = CostTotals {
        block_start: block.map(|(start, _)| start),
        block_end: block.map(|(_, end)| end),
        ..CostTotals::default()
    };
    let mut unpriced = BTreeSet::new();
    for entry in unique {
        let cost = match entry_cost(entry, lookup(table, &entry.model)) {
            Some(cost) => cost,
            None => {
                if !entry.tokens.is_empty() && !entry.model.is_empty() && !entry.model.starts_with('<') {
                    unpriced.insert(entry.model.clone());
                }
                continue;
            }
        };
        if entry.at_ms >= periods.week_start {
            result.week += cost;
        }
        if entry.at_ms >= periods.day_start {
            result.today += cost;
        }
        if block.is_some_and(|(start, end)| entry.at_ms >= start && entry.at_ms < end) {
            result.five_hour += cost;
        }
    }
    result.five_hour = round_cents(result.five_hour);
    result.today = round_cents(result.today);
    result.week = round_cents(result.week);
    result.unpriced = unpriced.into_iter().collect();
    result
}

pub fn normalize_model(model: &str) -> String {
    let trimmed = model.trim();
    let bare = trimmed
        .split('[')
        .next()
        .unwrap_or(trimmed)
        .trim()
        .to_ascii_lowercase();
    let bare = bare.rsplit('/').next().unwrap_or(&bare);
    strip_date(bare).unwrap_or(bare).to_owned()
}

fn is_windows_drive_path(path: &str) -> bool {
    let bytes = path.as_bytes();
    bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':'
}

fn strip_lane_suffix(segment: &str) -> Option<&str> {
    let (prefix, digits) = segment.rsplit_once("-lane-")?;
    (!prefix.is_empty() && !digits.is_empty() && digits.chars().all(|ch| ch.is_ascii_digit()))
        .then_some(prefix)
}

pub fn normalize_project(cwd: Option<&str>) -> (String, String, Option<String>) {
    let Some(raw) = cwd.map(str::trim).filter(|value| !value.is_empty()) else {
        return (String::new(), String::new(), None);
    };
    let leading_slash = raw.starts_with('/') && !raw.starts_with("//");
    let mut parts: Vec<String> = raw
        .trim_end_matches(['/', '\\'])
        .split(['/', '\\'])
        .filter(|part| !part.is_empty())
        .map(str::to_owned)
        .collect();
    if parts.is_empty() {
        return (String::new(), String::new(), None);
    }
    let len = parts.len();
    if len >= 2
        && parts[len - 1].chars().all(|ch| ch.is_ascii_digit())
        && let Some(root) = parts[len - 2]
            .strip_suffix("-lanes")
            .filter(|name| !name.is_empty())
            .map(str::to_owned)
    {
        parts.pop();
        if let Some(slot) = parts.last_mut() {
            *slot = root;
        }
    } else if len >= 4 && parts[len - 2] == "worktrees" && parts[len - 3] == ".claude" {
        parts.truncate(len - 3);
    } else if let Some(last) = parts.last_mut()
        && let Some(prefix) = strip_lane_suffix(last).map(str::to_owned)
    {
        *last = prefix;
    }
    let label = parts.last().cloned().unwrap_or_default();
    let joined = parts.join("/");
    let path = if leading_slash {
        format!("/{joined}")
    } else {
        joined
    };
    let key = if is_windows_drive_path(&path) {
        path.to_ascii_lowercase()
    } else {
        path.clone()
    };
    (key, label, Some(path))
}

struct Bucket {
    label: String,
    path: Option<String>,
    today: f64,
    week: f64,
}

fn add_entries(
    entries: &[&CostEntry],
    table: &PriceTable,
    periods: Periods,
    projects: &mut BTreeMap<String, Bucket>,
    models: &mut BTreeMap<String, Bucket>,
) {
    let mut seen = BTreeSet::new();
    for entry in entries {
        if entry.key.as_deref().is_some_and(|key| !seen.insert(key)) {
            continue;
        }
        if entry.at_ms < periods.week_start && entry.at_ms < periods.day_start {
            continue;
        }
        let Some(cost) = entry_cost(entry, lookup(table, &entry.model)) else {
            continue;
        };
        if cost <= 0.0 {
            continue;
        }
        let in_week = entry.at_ms >= periods.week_start;
        let in_day = entry.at_ms >= periods.day_start;

        let (project_key, project_label, project_path) = normalize_project(entry.cwd.as_deref());
        let project = projects.entry(project_key).or_insert_with(|| Bucket {
            label: project_label,
            path: project_path,
            today: 0.0,
            week: 0.0,
        });
        if in_week {
            project.week += cost;
        }
        if in_day {
            project.today += cost;
        }

        let model_key = normalize_model(&entry.model);
        if !model_key.is_empty() && !model_key.starts_with('<') {
            let model = models.entry(model_key.clone()).or_insert_with(|| Bucket {
                label: model_key,
                path: None,
                today: 0.0,
                week: 0.0,
            });
            if in_week {
                model.week += cost;
            }
            if in_day {
                model.today += cost;
            }
        }
    }
}

fn finish_buckets(buckets: BTreeMap<String, Bucket>) -> Vec<CostBreakdownItem> {
    let mut items: Vec<CostBreakdownItem> = buckets
        .into_iter()
        .map(|(key, bucket)| CostBreakdownItem {
            key,
            label: bucket.label,
            path: bucket.path,
            today: round_cents(bucket.today),
            week: round_cents(bucket.week),
        })
        .filter(|item| item.week > 0.0 || item.today > 0.0)
        .collect();
    items.sort_by(|a, b| {
        b.week
            .total_cmp(&a.week)
            .then_with(|| b.today.total_cmp(&a.today))
            .then_with(|| a.label.cmp(&b.label))
            .then_with(|| a.key.cmp(&b.key))
    });
    items
}

pub fn breakdown(
    claude: &[&CostEntry],
    codex: &[&CostEntry],
    table: &PriceTable,
    periods: Periods,
) -> CostBreakdown {
    let mut projects = BTreeMap::new();
    let mut models = BTreeMap::new();
    add_entries(claude, table, periods, &mut projects, &mut models);
    add_entries(codex, table, periods, &mut projects, &mut models);
    CostBreakdown {
        by_project: finish_buckets(projects),
        by_model: finish_buckets(models),
    }
}

fn amount_for(today: f64, week: f64, period: BreakdownPeriod) -> f64 {
    let value = match period {
        BreakdownPeriod::Day => today,
        BreakdownPeriod::Week => week,
    };
    if value.is_finite() && value > 0.0 {
        value
    } else {
        0.0
    }
}

pub fn overview_rows(
    report: &CostReport,
    period: BreakdownPeriod,
    claude_label: &str,
    codex_label: &str,
) -> RankedBreakdown {
    let mut raw = [
        (
            "claude",
            claude_label,
            report.claude.today,
            report.claude.week,
            amount_for(report.claude.today, report.claude.week, period),
        ),
        (
            "codex",
            codex_label,
            report.codex.today,
            report.codex.week,
            amount_for(report.codex.today, report.codex.week, period),
        ),
    ]
    .into_iter()
    .filter(|(_, _, _, _, amount)| *amount > 0.0)
    .collect::<Vec<_>>();
    raw.sort_by(|a, b| b.4.total_cmp(&a.4).then_with(|| a.1.cmp(b.1)));
    let total: f64 = raw.iter().map(|entry| entry.4).sum();
    let today_total: f64 = raw.iter().map(|entry| entry.2.max(0.0)).sum();
    let week_total: f64 = raw.iter().map(|entry| entry.3.max(0.0)).sum();
    let rows = raw
        .into_iter()
        .map(|(key, label, today, week, amount)| RankedRow {
            key: key.to_owned(),
            label: label.to_owned(),
            path: None,
            today,
            week,
            amount,
            share: if total > 0.0 { amount / total } else { 0.0 },
            is_other: false,
            other_count: 0,
        })
        .collect();
    RankedBreakdown {
        total: round_cents(total),
        today_total: round_cents(today_total),
        week_total: round_cents(week_total),
        rows,
    }
}

pub fn ranked_rows(
    items: &[CostBreakdownItem],
    period: BreakdownPeriod,
    no_project_label: &str,
    other_label: impl FnOnce(usize) -> String,
    limit: usize,
) -> RankedBreakdown {
    if items.is_empty() {
        return RankedBreakdown::default();
    }
    struct Priced<'a> {
        item: &'a CostBreakdownItem,
        label: String,
        amount: f64,
    }

    let limit = limit.max(1);
    let mut priced: Vec<Priced<'_>> = items
        .iter()
        .filter_map(|item| {
            let amount = amount_for(item.today, item.week, period);
            (amount > 0.0).then(|| {
                let trimmed = item.label.trim();
                let label = if trimmed.is_empty() {
                    no_project_label.to_owned()
                } else {
                    trimmed.to_owned()
                };
                Priced {
                    item,
                    label,
                    amount,
                }
            })
        })
        .collect();
    priced.sort_by(|a, b| {
        b.amount
            .total_cmp(&a.amount)
            .then_with(|| a.label.cmp(&b.label))
            .then_with(|| a.item.key.cmp(&b.item.key))
    });
    let total: f64 = priced.iter().map(|entry| entry.amount).sum();
    if total <= 0.0 {
        return RankedBreakdown::default();
    }
    let today_total: f64 = priced.iter().map(|entry| entry.item.today.max(0.0)).sum();
    let week_total: f64 = priced.iter().map(|entry| entry.item.week.max(0.0)).sum();
    let split = priced.len().min(limit);
    let mut rows: Vec<RankedRow> = priced[..split]
        .iter()
        .map(|entry| RankedRow {
            key: if entry.item.key.is_empty() {
                "__none__".to_owned()
            } else {
                entry.item.key.clone()
            },
            label: entry.label.clone(),
            path: entry.item.path.clone(),
            today: entry.item.today,
            week: entry.item.week,
            amount: entry.amount,
            share: entry.amount / total,
            is_other: false,
            other_count: 0,
        })
        .collect();
    if split < priced.len() {
        let rest = &priced[split..];
        let amount: f64 = rest.iter().map(|entry| entry.amount).sum();
        let today: f64 = rest.iter().map(|entry| entry.item.today.max(0.0)).sum();
        let week: f64 = rest.iter().map(|entry| entry.item.week.max(0.0)).sum();
        let count = rest.len();
        rows.push(RankedRow {
            key: "__other__".to_owned(),
            label: other_label(count),
            path: None,
            today: round_cents(today),
            week: round_cents(week),
            amount: round_cents(amount),
            share: amount / total,
            is_other: true,
            other_count: count,
        });
    }
    RankedBreakdown {
        total: round_cents(total),
        today_total: round_cents(today_total),
        week_total: round_cents(week_total),
        rows,
    }
}

pub fn format_usd(value: f64) -> String {
    let safe = if value.is_finite() && value > 0.0 {
        value
    } else {
        0.0
    };
    if safe >= 100.0 {
        format!("${safe:.0}")
    } else {
        format!("${safe:.2}")
    }
}

pub fn format_share(share: f64) -> String {
    if !share.is_finite() || share <= 0.0 {
        return "0%".to_owned();
    }
    if share < 0.01 {
        return "<1%".to_owned();
    }
    format!("{}%", (share * 100.0).round() as i64)
}
