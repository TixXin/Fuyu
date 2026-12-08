use std::collections::{HashMap, HashSet};

use serde::Serialize;

use super::entries::Entry;
use super::prices::{lookup, PriceTable};
use super::totals::{entry_cost, round_cents, Periods};

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CostBreakdownItem {
    pub(crate) key: String,
    pub(crate) label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) path: Option<String>,
    pub(crate) today: f64,
    pub(crate) week: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CostBreakdown {
    pub(crate) by_project: Vec<CostBreakdownItem>,
    pub(crate) by_model: Vec<CostBreakdownItem>,
}

fn strip_date(model: &str) -> Option<&str> {
    let (head, tail) = model.rsplit_once('-')?;
    (tail.len() == 8 && tail.chars().all(|ch| ch.is_ascii_digit())).then_some(head)
}

pub(super) fn normalize_model(model: &str) -> String {
    let trimmed = model.trim();
    let bare = trimmed.split('[').next().unwrap_or(trimmed).trim().to_ascii_lowercase();
    let bare = bare.rsplit('/').next().unwrap_or(&bare);
    strip_date(bare).unwrap_or(bare).to_string()
}

fn is_windows_drive_path(path: &str) -> bool {
    let bytes = path.as_bytes();
    bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':'
}

fn strip_lane_suffix(segment: &str) -> Option<&str> {
    let (prefix, digits) = segment.rsplit_once("-lane-")?;
    (!prefix.is_empty() && !digits.is_empty() && digits.chars().all(|ch| ch.is_ascii_digit())).then_some(prefix)
}

pub(super) fn normalize_project(cwd: Option<&str>) -> (String, String, Option<String>) {
    let Some(raw) = cwd.map(str::trim).filter(|value| !value.is_empty()) else {
        return (String::new(), String::new(), None);
    };
    let leading_slash = raw.starts_with('/') && !raw.starts_with("//");
    let mut parts: Vec<String> = raw
        .trim_end_matches(['/', '\\'])
        .split(['/', '\\'])
        .filter(|part| !part.is_empty())
        .map(str::to_string)
        .collect();
    if parts.is_empty() {
        return (String::new(), String::new(), None);
    }
    let len = parts.len();
    if len >= 2 && parts[len - 1].chars().all(|ch| ch.is_ascii_digit()) {
        if let Some(root) = parts[len - 2].strip_suffix("-lanes").filter(|name| !name.is_empty()).map(str::to_string) {
            parts.pop();
            if let Some(slot) = parts.last_mut() {
                *slot = root;
            }
        }
    } else if len >= 4 && parts[len - 2] == "worktrees" && parts[len - 3] == ".claude" {
        parts.truncate(len - 3);
    } else if let Some(last) = parts.last_mut() {
        if let Some(prefix) = strip_lane_suffix(last).map(str::to_string) {
            *last = prefix;
        }
    }
    let label = parts.last().cloned().unwrap_or_default();
    let joined = parts.join("/");
    let path = if leading_slash { format!("/{joined}") } else { joined };
    let key = if is_windows_drive_path(&path) { path.to_ascii_lowercase() } else { path.clone() };
    (key, label, Some(path))
}

struct Bucket {
    label: String,
    path: Option<String>,
    today: f64,
    week: f64,
}

fn add_entries(
    entries: &[&Entry],
    table: &PriceTable,
    periods: Periods,
    projects: &mut HashMap<String, Bucket>,
    models: &mut HashMap<String, Bucket>,
) {
    let mut seen = HashSet::new();
    for entry in entries {
        if !entry.key.as_ref().is_none_or(|key| seen.insert(key.as_str())) {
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

fn finish(buckets: HashMap<String, Bucket>) -> Vec<CostBreakdownItem> {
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

pub(super) fn breakdown(
    claude: &[&Entry],
    codex: &[&Entry],
    table: &PriceTable,
    periods: Periods,
) -> CostBreakdown {
    let mut projects = HashMap::new();
    let mut models = HashMap::new();
    add_entries(claude, table, periods, &mut projects, &mut models);
    add_entries(codex, table, periods, &mut projects, &mut models);
    CostBreakdown { by_project: finish(projects), by_model: finish(models) }
}
