use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};

use crate::{
    day::{Periods, cutoff_date_key, is_valid_date, local_date_key},
    entries::{
        AgentSource, ClaudeState, CodexState, CodexTotals, CostEntry, Tokens, claude_entry,
        codex_entry,
    },
    history::{
        DayTokens, KEEP_DAYS, MAX_FILE_ENTRIES, MAX_HISTORY_BYTES, TokenCounts, TokenHistoryDay,
    },
    prices::PriceTable,
    totals::{BLOCK_MS, CostReport, CostTotals, breakdown, totals},
};

const MAX_SEEN_KEYS_PER_FILE: usize = 4_096;

pub fn counts_to_val(counts: TokenCounts) -> Value {
    json!({
        "input": counts.input,
        "output": counts.output,
        "cacheWrite": counts.cache_write,
        "cacheRead": counts.cache_read
    })
}

pub fn counts_from_val(val: &Value) -> TokenCounts {
    TokenCounts {
        input: val["input"].as_u64().unwrap_or(0),
        output: val["output"].as_u64().unwrap_or(0),
        cache_write: val["cacheWrite"].as_u64().unwrap_or(0),
        cache_read: val["cacheRead"].as_u64().unwrap_or(0),
    }
}

pub fn day_tokens_to_val(day: &DayTokens) -> Value {
    json!({
        "claude": counts_to_val(day.claude),
        "codex": counts_to_val(day.codex)
    })
}

pub fn day_tokens_from_val(val: &Value) -> Option<DayTokens> {
    val.as_object()?;
    Some(DayTokens {
        claude: counts_from_val(&val["claude"]),
        codex: counts_from_val(&val["codex"]),
    })
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TrackedFile {
    pub source: AgentSource,
    pub offset: u64,
    pub size: u64,
    pub mtime_ms: i64,
    pub claude: ClaudeState,
    pub codex: CodexState,
    pub seen_keys: BTreeSet<String>,
    pub days: BTreeMap<String, TokenCounts>,
    pub recent: Vec<CostEntry>,
}

impl TrackedFile {
    pub fn to_json(&self) -> String {
        let days: serde_json::Map<String, Value> = self
            .days
            .iter()
            .map(|(k, v)| (k.clone(), counts_to_val(*v)))
            .collect();
        let recent: Vec<Value> = self
            .recent
            .iter()
            .map(|entry| {
                json!({
                    "atMs": entry.at_ms,
                    "model": entry.model,
                    "cwd": entry.cwd,
                    "tokens": {
                        "input": entry.tokens.input,
                        "output": entry.tokens.output,
                        "cacheWrite": entry.tokens.cache_write,
                        "cacheWriteHour": entry.tokens.cache_write_hour,
                        "cacheRead": entry.tokens.cache_read
                    },
                    "fast": entry.fast,
                    "costUsd": entry.cost_usd,
                    "key": entry.key
                })
            })
            .collect();
        let codex_totals = self.codex.totals.map(|t| {
            json!({
                "input": t.input,
                "cached": t.cached,
                "written": t.written,
                "output": t.output
            })
        });
        let seen: Vec<&str> = self.seen_keys.iter().map(String::as_str).collect();
        json!({
            "source": self.source.as_str(),
            "offset": self.offset,
            "size": self.size,
            "mtimeMs": self.mtime_ms,
            "claude": { "cwd": self.claude.cwd },
            "codex": {
                "model": self.codex.model,
                "cwd": self.codex.cwd,
                "totals": codex_totals
            },
            "seenKeys": seen,
            "days": days,
            "recent": recent
        })
        .to_string()
    }

    pub fn from_json(data: &str) -> Option<Self> {
        let val: Value = serde_json::from_str(data).ok()?;
        val.as_object()?;
        let mut days = BTreeMap::new();
        if let Some(map) = val["days"].as_object() {
            for (date, raw_counts) in map {
                days.insert(date.clone(), counts_from_val(raw_counts));
            }
        }
        let mut seen_keys = BTreeSet::new();
        if let Some(arr) = val["seenKeys"].as_array() {
            for item in arr {
                if let Some(s) = item.as_str() {
                    seen_keys.insert(s.to_owned());
                }
            }
        }
        let mut recent = Vec::new();
        if let Some(arr) = val["recent"].as_array() {
            for item in arr {
                let tok = &item["tokens"];
                recent.push(CostEntry {
                    at_ms: item["atMs"].as_i64().unwrap_or(0),
                    model: item["model"].as_str().unwrap_or_default().to_owned(),
                    cwd: item["cwd"].as_str().map(str::to_owned),
                    tokens: Tokens {
                        input: tok["input"].as_u64().unwrap_or(0),
                        output: tok["output"].as_u64().unwrap_or(0),
                        cache_write: tok["cacheWrite"].as_u64().unwrap_or(0),
                        cache_write_hour: tok["cacheWriteHour"].as_u64().unwrap_or(0),
                        cache_read: tok["cacheRead"].as_u64().unwrap_or(0),
                    },
                    fast: item["fast"].as_bool().unwrap_or(false),
                    cost_usd: item["costUsd"].as_f64(),
                    key: item["key"].as_str().map(str::to_owned),
                });
            }
        }
        let codex_obj = &val["codex"];
        let totals = codex_obj["totals"].as_object().map(|t| CodexTotals {
            input: t.get("input").and_then(Value::as_u64).unwrap_or(0),
            cached: t.get("cached").and_then(Value::as_u64).unwrap_or(0),
            written: t.get("written").and_then(Value::as_u64).unwrap_or(0),
            output: t.get("output").and_then(Value::as_u64).unwrap_or(0),
        });
        let mut out = Self {
            source: AgentSource::parse(val["source"].as_str()),
            offset: val["offset"].as_u64().unwrap_or(0),
            size: val["size"].as_u64().unwrap_or(0),
            mtime_ms: val["mtimeMs"].as_i64().unwrap_or(0),
            claude: ClaudeState {
                cwd: val["claude"]["cwd"].as_str().map(str::to_owned),
            },
            codex: CodexState {
                model: codex_obj["model"].as_str().map(str::to_owned),
                cwd: codex_obj["cwd"].as_str().map(str::to_owned),
                totals,
            },
            seen_keys,
            days,
            recent,
        };
        out.sanitize();
        Some(out)
    }

    pub fn sanitize(&mut self) {
        self.days
            .retain(|date, counts| is_valid_date(date) && !counts.is_empty());
    }

    pub fn feed_line(
        &mut self,
        line: &str,
        cutoff_date: &str,
        keep_recent_after_ms: i64,
        offset_min: i32,
    ) {
        let entry = match self.source {
            AgentSource::Claude => claude_entry(&mut self.claude, line),
            AgentSource::Codex => codex_entry(&mut self.codex, line),
        };
        let Some(entry) = entry else {
            return;
        };
        if let Some(key) = &entry.key {
            if !self.seen_keys.insert(key.clone()) {
                return;
            }
            if self.seen_keys.len() > MAX_SEEN_KEYS_PER_FILE {
                let keep: BTreeSet<String> = self
                    .recent
                    .iter()
                    .filter_map(|item| item.key.clone())
                    .chain(std::iter::once(key.clone()))
                    .collect();
                self.seen_keys = keep;
            }
        }
        let date = local_date_key(entry.at_ms, offset_min);
        if date.as_str() >= cutoff_date {
            let counts = TokenCounts {
                input: entry.tokens.input,
                output: entry.tokens.output,
                cache_write: entry
                    .tokens
                    .cache_write
                    .saturating_add(entry.tokens.cache_write_hour),
                cache_read: entry.tokens.cache_read,
            };
            if !counts.is_empty() {
                self.days.entry(date).or_default().add_assign(counts);
            }
        }
        if entry.at_ms >= keep_recent_after_ms {
            self.recent.push(entry);
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Index {
    pub updated_at: i64,
    pub days: BTreeMap<String, DayTokens>,
    pub frozen: BTreeMap<String, DayTokens>,
    pub files: BTreeMap<String, TrackedFile>,
    pub prices: PriceTable,
    pub prices_updated_at: Option<i64>,
    pub imported: bool,
}

pub fn keep_recent_cutoff(periods: Periods) -> i64 {
    periods.week_start.min(periods.day_start - BLOCK_MS) - BLOCK_MS
}

impl Index {
    pub fn sanitize(&mut self) {
        self.frozen
            .retain(|date, counts| is_valid_date(date) && !counts.is_empty());
        for file in self.files.values_mut() {
            file.sanitize();
        }
        self.rebuild_days();
    }

    pub fn rebuild_days(&mut self) {
        let mut combined: BTreeMap<String, DayTokens> = BTreeMap::new();
        for (date, frozen) in &self.frozen {
            if !frozen.is_empty() {
                combined.entry(date.clone()).or_default().add_assign(frozen);
            }
        }
        for file in self.files.values() {
            for (date, counts) in &file.days {
                if !counts.is_empty() {
                    combined
                        .entry(date.clone())
                        .or_default()
                        .add_source(file.source, *counts);
                }
            }
        }
        combined.retain(|_, day| !day.is_empty());
        self.days = combined;
    }

    pub fn upsert_file(&mut self, key: String, mut tracked: TrackedFile) {
        tracked.sanitize();
        self.files.insert(key, tracked);
    }

    pub fn remove_missing_files(&mut self, active: &BTreeSet<String>, today: &str) -> bool {
        let missing: Vec<String> = self
            .files
            .keys()
            .filter(|key| !active.contains(*key))
            .cloned()
            .collect();
        if missing.is_empty() {
            return false;
        }
        for key in missing {
            if let Some(removed) = self.files.remove(&key) {
                for (date, counts) in removed.days {
                    if date.as_str() < today && !counts.is_empty() {
                        self.frozen
                            .entry(date)
                            .or_default()
                            .add_source(removed.source, counts);
                    }
                }
            }
        }
        true
    }

    fn evict_oldest_files(&mut self, count: usize, cutoff: Option<&str>) {
        if count == 0 || self.files.is_empty() {
            return;
        }
        let mut order: Vec<(i64, String)> = self
            .files
            .iter()
            .map(|(key, file)| (file.mtime_ms, key.clone()))
            .collect();
        order.sort();
        for (_, key) in order.into_iter().take(count) {
            if let Some(removed) = self.files.remove(&key) {
                for (date, counts) in removed.days {
                    if !counts.is_empty() && cutoff.is_none_or(|min| date.as_str() >= min) {
                        self.frozen
                            .entry(date)
                            .or_default()
                            .add_source(removed.source, counts);
                    }
                }
            }
        }
    }

    pub fn prune(
        &mut self,
        today: &str,
        keep_recent_after_ms: i64,
        max_files: usize,
        max_bytes: usize,
    ) -> bool {
        let before_days = self.days.len();
        let before_files = self.files.len();
        let before_frozen = self.frozen.len();
        let cutoff = cutoff_date_key(today, KEEP_DAYS);
        self.frozen
            .retain(|date, counts| date.as_str() >= cutoff.as_str() && !counts.is_empty());
        for file in self.files.values_mut() {
            file.days
                .retain(|date, counts| date.as_str() >= cutoff.as_str() && !counts.is_empty());
            file.recent
                .retain(|entry| entry.at_ms >= keep_recent_after_ms);
        }
        if self.files.len() > max_files {
            let excess = self.files.len() - max_files;
            self.evict_oldest_files(excess, Some(&cutoff));
        }
        self.rebuild_days();
        self.enforce_byte_cap(max_bytes);
        self.days.len() != before_days
            || self.files.len() != before_files
            || self.frozen.len() != before_frozen
    }

    pub fn serialized_history_len(&self) -> usize {
        let files_bytes: usize = self
            .files
            .iter()
            .map(|(key, file)| key.len() + 64 + file.days.len() * 68)
            .sum();
        48 + self.days.len() * 116 + self.frozen.len() * 116 + files_bytes
    }

    pub fn enforce_byte_cap(&mut self, max_bytes: usize) {
        if max_bytes == 0 {
            return;
        }
        let mut size = self.serialized_history_len();
        while size > max_bytes && !self.files.is_empty() {
            let drop_count = (self.files.len() / 4).max(1);
            self.evict_oldest_files(drop_count, None);
            self.rebuild_days();
            size = self.serialized_history_len();
        }
        while size > max_bytes && !self.frozen.is_empty() {
            if let Some(oldest) = self.frozen.keys().next().cloned() {
                self.frozen.remove(&oldest);
            }
            self.rebuild_days();
            size = self.serialized_history_len();
        }
    }

    pub fn prune_defaults(&mut self, today: &str, periods: Periods) -> bool {
        self.prune(
            today,
            keep_recent_cutoff(periods),
            MAX_FILE_ENTRIES,
            MAX_HISTORY_BYTES,
        )
    }

    pub fn cost_report(
        &self,
        table: &PriceTable,
        periods: Periods,
        claude_on: bool,
        codex_on: bool,
    ) -> CostReport {
        let mut claude_entries: Vec<&CostEntry> = Vec::new();
        let mut codex_entries: Vec<&CostEntry> = Vec::new();
        for file in self.files.values() {
            match file.source {
                AgentSource::Claude if claude_on => claude_entries.extend(file.recent.iter()),
                AgentSource::Codex if codex_on => codex_entries.extend(file.recent.iter()),
                _ => {}
            }
        }
        claude_entries.sort_by_key(|entry| entry.at_ms);
        codex_entries.sort_by_key(|entry| entry.at_ms);
        let claude = if claude_on {
            totals(&claude_entries, table, periods)
        } else {
            CostTotals::default()
        };
        let codex = if codex_on {
            totals(&codex_entries, table, periods)
        } else {
            CostTotals::default()
        };
        let split = breakdown(&claude_entries, &codex_entries, table, periods);
        CostReport {
            claude,
            codex,
            breakdown: split,
            day_start: periods.day_start,
            week_start: periods.week_start,
            read_at: periods.now_ms,
            prices_updated_at: self.prices_updated_at,
        }
    }

    pub fn history_days(&self, claude_on: bool, codex_on: bool) -> Vec<TokenHistoryDay> {
        self.days
            .iter()
            .filter_map(|(date, day)| {
                let filtered = day.filtered(claude_on, codex_on);
                (!filtered.is_empty()).then(|| TokenHistoryDay {
                    date: date.clone(),
                    claude: filtered.claude,
                    codex: filtered.codex,
                })
            })
            .collect()
    }
}
