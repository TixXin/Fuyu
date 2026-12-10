use std::collections::{BTreeSet, HashSet};

use serde::Serialize;

use super::entries::Entry;
use super::prices::{lookup, Price, PriceTable};

pub(super) const BLOCK_MS: i64 = 5 * 60 * 60 * 1000;
const HOUR_MS: i64 = 60 * 60 * 1000;

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CostTotals {
    pub(crate) five_hour: f64,
    pub(crate) block_start: Option<i64>,
    pub(crate) block_end: Option<i64>,
    pub(crate) today: f64,
    pub(crate) week: f64,
    pub(crate) unpriced: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Periods {
    pub(super) now_ms: i64,
    pub(super) day_start: i64,
    pub(super) week_start: i64,
}

pub(super) fn entry_cost(entry: &Entry, price: Option<&Price>) -> Option<f64> {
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
    Some(if entry.fast { base * price.fast_multiplier() } else { base })
}

fn floor_hour(at_ms: i64) -> i64 {
    at_ms.div_euclid(HOUR_MS) * HOUR_MS
}

pub(super) fn active_block(times: &[i64], now_ms: i64) -> Option<(i64, i64)> {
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

pub(super) fn round_cents(value: f64) -> f64 {
    (value * 10_000.0).round() / 10_000.0
}

pub(super) fn totals(entries: &[&Entry], table: &PriceTable, periods: Periods) -> CostTotals {
    let mut seen = HashSet::new();
    let mut unique = Vec::with_capacity(entries.len());
    for entry in entries {
        if entry.key.as_ref().is_none_or(|key| seen.insert(key.as_str())) {
            unique.push(*entry);
        }
    }
    let times: Vec<i64> = unique.iter().filter(|entry| entry.at_ms <= periods.now_ms).map(|entry| entry.at_ms).collect();
    let block = active_block(&times, periods.now_ms);
    let mut result = CostTotals { block_start: block.map(|(start, _)| start), block_end: block.map(|(_, end)| end), ..CostTotals::default() };
    let mut unpriced = BTreeSet::new();
    for entry in unique {
        let cost = match entry_cost(entry, lookup(table, &entry.model)) {
            Some(cost) => cost,
            None => {
                if !entry.tokens.is_empty() && !entry.model.starts_with('<') {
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
