pub mod budget;
pub mod day;
pub mod entries;
pub mod history;
pub mod index;
pub mod old;
pub mod page;
pub mod prices;
pub mod scan;
pub mod services;
pub mod store;
pub mod totals;

use std::collections::BTreeMap;

use fuyu_plugin::{
    Closed, Cx, Env, Failure, Node, Plugin, Surface, Texts,
    api::Caller,
    view::{Banner, Level, Tone, button},
};
use fuyu_system_base::timer::{After, At, Due, Now, TimerV1, retry_after};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{
    budget::{BudgetAlert, BudgetPeriod, BudgetWatch, Budgets},
    day::{local_date_key, next_midnight_ms, periods},
    history::{SCAN_INTERVAL_MS, TokenRange},
    index::Index,
    old::ImportedOld,
    page::{ViewState, heatmap_for, render_page},
    prices::{PriceTable, merged, needs_refresh},
    scan::{ScanOptions, ScanOutcome, run_scan},
    services::{BeforeV1, DiskV1, HttpV1, RunnerV1, StoreDbV1, TreeScanV1},
    store::{Loaded, Saved},
    totals::{BreakdownPeriod, BreakdownTab, format_usd},
};

pub const PAGE_MAIN: &str = "main";
pub const BANNER_BUDGET: &str = "budget";
const TIMER_TICK: &str = "tick";
const TIMER_MIDNIGHT: &str = "midnight";
const TIMER_PRICES: &str = "prices";
const TIMER_SAVE_RETRY: &str = "save-retry";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PageTab {
    #[default]
    Cost,
    Tokens,
}

impl PageTab {
    pub fn id(self) -> &'static str {
        match self {
            Self::Cost => "cost",
            Self::Tokens => "tokens",
        }
    }

    pub fn parse(id: &str) -> Self {
        match id {
            "tokens" => Self::Tokens,
            _ => Self::Cost,
        }
    }
}

#[derive(Serialize, Deserialize)]
pub enum Act {
    Refresh,
    SwitchTab,
    Dimension,
    Period,
    TokenRange,
    PickDay,
    SortTable,
    ResizeColumn,
    DismissBudget,
    #[serde(skip)]
    DbOpened(Result<Loaded, Failure>),
    #[serde(skip)]
    OldImported(Result<ImportedOld, Failure>),
    #[serde(skip)]
    Scanned(u64, Box<ScanOutcome>),
    #[serde(skip)]
    SavedDb(Result<Saved, Failure>),
    #[serde(skip)]
    PricesFetched(i64, Result<PriceTable, Failure>),
    #[serde(skip)]
    Due(Due),
    #[serde(skip)]
    Clock(Now),
}

#[derive(Default)]
struct RuntimeState {
    db: Option<u64>,
    saved: Saved,
    index: Index,
    prices: PriceTable,
    loaded: bool,
    opening: bool,
    importing: bool,
    scanning: bool,
    saving: bool,
    save_dirty: bool,
    save_failures: u32,
    fetching_prices: bool,
    last_price_try_ms: Option<i64>,
    last_scan_ms: Option<i64>,
    scan_seq: u64,
    pending_manual_scan: bool,
    problem: Option<String>,
    skipped_compressed: bool,
    db_reset: bool,
    budget_watch: BudgetWatch,
    banner_lines: Vec<String>,
    offset_override: Option<i32>,
    visible: Vec<Surface>,
    adopted: BTreeMap<String, Value>,
    brought_substantial_old: bool,
    afresh_asked: bool,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AgentCost {
    pub tab: String,
    pub dimension: String,
    pub period: String,
    pub token_range: String,
    pub picked_day: Option<String>,
    pub sort_col: Option<String>,
    pub sort_down: bool,
    pub widths: Vec<(String, f32)>,
    #[serde(skip)]
    rt: RuntimeState,
}

fn now_i64(env: &Env) -> i64 {
    i64::try_from(env.now_ms()).unwrap_or(i64::MAX)
}

fn env_offset_min(env: &Env) -> i32 {
    let diff = (env.local_ms() as i128) - (env.now_ms() as i128);
    i32::try_from(diff / 60_000).unwrap_or(0)
}

impl AgentCost {
    pub fn offset_min(&self, env: &Env) -> i32 {
        self.rt.offset_override.unwrap_or_else(|| env_offset_min(env))
    }

    fn setting_bool(&self, env: &Env, key: &str) -> bool {
        if let Some(val) = self.rt.adopted.get(key).and_then(Value::as_bool) {
            return val;
        }
        env.setting::<bool>(key)
    }

    fn setting_f64(&self, env: &Env, key: &str) -> f64 {
        if let Some(val) = self.rt.adopted.get(key).and_then(Value::as_f64) {
            return val;
        }
        env.setting::<f64>(key)
    }

    fn setting_str(&self, env: &Env, key: &str) -> String {
        if let Some(val) = self.rt.adopted.get(key).and_then(Value::as_str) {
            return val.to_owned();
        }
        env.setting::<String>(key)
    }

    fn effective_prices(&self) -> PriceTable {
        if self.rt.prices.is_empty() {
            merged(&self.rt.index.prices)
        } else {
            self.rt.prices.clone()
        }
    }

    fn schedule_midnight(&self, cx: &mut Cx<Act>) {
        let now = now_i64(cx);
        let at_ms = next_midnight_ms(now, self.offset_min(cx));
        let timer = cx.service::<TimerV1>();
        let request = At {
            id: TIMER_MIDNIGHT.to_owned(),
            at_ms,
            notice: None,
        };
        cx.send(async move { timer.at(Caller::default(), request).await });
    }

    fn schedule_tick(&self, cx: &mut Cx<Act>) {
        let timer = cx.service::<TimerV1>();
        let request = After {
            id: TIMER_TICK.to_owned(),
            millis: SCAN_INTERVAL_MS as u64,
            notice: None,
        };
        cx.send(async move { timer.after(Caller::default(), request).await });
    }

    fn schedule_prices(&self, cx: &mut Cx<Act>, millis: u64) {
        let timer = cx.service::<TimerV1>();
        let request = After {
            id: TIMER_PRICES.to_owned(),
            millis,
            notice: None,
        };
        cx.send(async move { timer.after(Caller::default(), request).await });
    }

    fn open_db(&mut self, cx: &mut Cx<Act>) {
        if self.rt.opening || self.rt.db.is_some() {
            return;
        }
        self.rt.opening = true;
        self.rt.prices = prices::built_in();
        cx.run(store::open(cx.service::<StoreDbV1>()), Act::DbOpened);
    }

    fn maybe_import_old(&mut self, cx: &mut Cx<Act>) {
        if self.rt.index.imported || self.rt.importing {
            return;
        }
        self.rt.importing = true;
        let today = local_date_key(now_i64(cx), self.offset_min(cx));
        let work = old::import_old(
            cx.service::<BeforeV1>(),
            cx.service::<DiskV1>(),
            cx.service::<TimerV1>(),
            today,
        );
        cx.run(work, Act::OldImported);
    }

    fn trigger_scan(&mut self, cx: &mut Cx<Act>, manual: bool) {
        if !self.rt.loaded {
            if manual {
                self.rt.pending_manual_scan = true;
            }
            self.open_db(cx);
            return;
        }
        if self.rt.importing || self.rt.scanning {
            if manual {
                self.rt.pending_manual_scan = true;
            }
            return;
        }
        let now = now_i64(cx);
        if !manual
            && let Some(last) = self.rt.last_scan_ms
            && now.saturating_sub(last) < SCAN_INTERVAL_MS
        {
            return;
        }
        self.rt.scanning = true;
        self.rt.scan_seq = self.rt.scan_seq.wrapping_add(1);
        let seq = self.rt.scan_seq;
        let options = ScanOptions {
            claude_on: self.setting_bool(cx, "claude"),
            codex_on: self.setting_bool(cx, "codex"),
            claude_dir: self.setting_str(cx, "claudeDir"),
            codex_dir: self.setting_str(cx, "codexDir"),
            now_ms: now,
            offset_min: self.offset_min(cx),
        };
        let work = run_scan(
            cx.service::<DiskV1>(),
            cx.service::<TreeScanV1>(),
            cx.service::<RunnerV1>(),
            cx.service::<TimerV1>(),
            self.rt.index.clone(),
            options,
        );
        cx.run(work, move |outcome| Act::Scanned(seq, Box::new(outcome)));
    }

    fn maybe_refresh_prices(&mut self, cx: &mut Cx<Act>, force_retry: bool) {
        if !self.setting_bool(cx, "autoRefreshPrices") || self.rt.fetching_prices {
            return;
        }
        let now = now_i64(cx);
        let last_try = if force_retry {
            None
        } else {
            self.rt.last_price_try_ms
        };
        if !needs_refresh(self.rt.index.prices_updated_at, last_try, now) {
            return;
        }
        self.rt.fetching_prices = true;
        self.rt.last_price_try_ms = Some(now);
        let work = prices::download(cx.service::<HttpV1>(), cx.service::<TimerV1>());
        cx.run(work, move |res| Act::PricesFetched(now, res));
    }

    fn flush_db(&mut self, cx: &mut Cx<Act>) {
        let Some(handle) = self.rt.db else {
            return;
        };
        if self.rt.saving {
            self.rt.save_dirty = true;
            return;
        }
        let diff = self.rt.saved.diff(&self.rt.index);
        if diff.statements.is_empty() {
            self.rt.save_failures = 0;
            self.update_afresh(cx);
            return;
        }
        self.rt.saving = true;
        self.rt.save_dirty = false;
        cx.run(
            store::persist(cx.service::<StoreDbV1>(), handle, diff),
            Act::SavedDb,
        );
    }

    fn update_afresh(&mut self, cx: &mut Cx<Act>) {
        let wanted = self.rt.brought_substantial_old
            && !self.rt.saving
            && !self.rt.save_dirty
            && self.rt.save_failures == 0;
        if wanted != self.rt.afresh_asked {
            self.rt.afresh_asked = wanted;
            cx.start_afresh(wanted);
        }
    }

    fn format_budget_alert(env: &Env, alert: &BudgetAlert) -> String {
        let spent = format_usd(alert.spent);
        let limit = format_usd(alert.budget);
        let key = match alert.period {
            BudgetPeriod::Day => "budget.dayOver",
            BudgetPeriod::Week => "budget.weekOver",
        };
        env.tf(key, &[("spent", &spent), ("limit", &limit)])
    }

    fn check_budgets(&mut self, cx: &mut Cx<Act>) {
        if !self.rt.loaded {
            return;
        }
        let claude_on = self.setting_bool(cx, "claude");
        let codex_on = self.setting_bool(cx, "codex");
        if !claude_on && !codex_on {
            return;
        }
        let now = now_i64(cx);
        let current_periods = periods(now, self.offset_min(cx));
        let table = self.effective_prices();
        let report = self
            .rt
            .index
            .cost_report(&table, current_periods, claude_on, codex_on);
        let budgets = Budgets::sanitize(
            self.setting_f64(cx, "dailyBudget"),
            self.setting_f64(cx, "weeklyBudget"),
        );
        let alerts = self.rt.budget_watch.take(&report, budgets);
        if alerts.is_empty() {
            return;
        }
        for alert in &alerts {
            self.rt
                .banner_lines
                .push(Self::format_budget_alert(cx, alert));
        }
        let excess = self.rt.banner_lines.len().saturating_sub(4);
        self.rt.banner_lines.drain(..excess);
        let mut rev = self.rt.banner_lines.iter().rev();
        let title = rev.next().cloned().unwrap_or_default();
        let body = rev.cloned().collect::<Vec<_>>().join("\n");
        let banner = Banner {
            title,
            body,
            tone: Tone::Warn,
            level: Level::Active,
            buttons: vec![button(cx.t("budget.gotIt")).on(Act::DismissBudget)],
            ..Banner::default()
        };
        cx.banner(BANNER_BUDGET, &banner);
    }
}

impl Plugin for AgentCost {
    type Act = Act;

    const TEXT: Texts = Texts {
        zh: include_str!("../text/zh.toml"),
        en: include_str!("../text/en.toml"),
    };

    fn start(&mut self, cx: &mut Cx<Act>) {
        self.rt.prices = prices::built_in();
        cx.watch(TimerV1::due(), (), Act::Due);
        cx.watch(TimerV1::clock(), (), Act::Clock);
        self.schedule_midnight(cx);
        self.schedule_tick(cx);
        self.open_db(cx);
    }

    fn in_memory(&self) -> Option<Value> {
        let alerted = self.rt.budget_watch.alerted();
        (!alerted.is_empty()).then(|| serde_json::to_value(alerted).ok()).flatten()
    }

    fn bring_back(&mut self, kept: Value) {
        self.rt.budget_watch.recall(serde_json::from_value(kept).unwrap_or_default());
    }

    fn view(&self, _surface: &Surface, env: &Env) -> Node {
        let now = now_i64(env);
        let offset_min = self.offset_min(env);
        let current_periods = periods(now, offset_min);
        let claude_on = self.setting_bool(env, "claude");
        let codex_on = self.setting_bool(env, "codex");
        let daily_budget = self.setting_f64(env, "dailyBudget");
        let weekly_budget = self.setting_f64(env, "weeklyBudget");
        let table = self.effective_prices();
        let report = self
            .rt
            .index
            .cost_report(&table, current_periods, claude_on, codex_on);
        let days = self.rt.index.history_days(claude_on, codex_on);
        let state = ViewState {
            tab: PageTab::parse(&self.tab),
            dimension: BreakdownTab::parse(&self.dimension),
            period: BreakdownPeriod::parse(&self.period),
            token_range: TokenRange::parse(&self.token_range),
            picked_day: self.picked_day.as_deref(),
            sort: self.sort_col.as_deref().map(|col| (col, self.sort_down)),
            widths: &self.widths,
            report: &report,
            days: &days,
            claude_on,
            codex_on,
            daily_budget,
            weekly_budget,
            scanning: self.rt.scanning || self.rt.opening || self.rt.importing,
            loaded: self.rt.loaded,
            problem: self.rt.problem.as_deref(),
            db_reset: self.rt.db_reset,
            skipped_compressed: self.rt.skipped_compressed,
            write_failed: self.rt.save_failures > 0,
            offset_min,
        };
        render_page(env, &state)
    }

    fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
        match act {
            Act::Refresh => {
                self.maybe_refresh_prices(cx, true);
                self.trigger_scan(cx, true);
            }
            Act::SwitchTab => {
                if let Some(id) = cx.value::<String>() {
                    self.tab = PageTab::parse(&id).id().to_owned();
                }
            }
            Act::Dimension => {
                if let Some(id) = cx.value::<String>() {
                    self.dimension = BreakdownTab::parse(&id).id().to_owned();
                }
            }
            Act::Period => {
                if let Some(id) = cx.value::<String>() {
                    self.period = BreakdownPeriod::parse(&id).id().to_owned();
                }
            }
            Act::TokenRange => {
                if let Some(id) = cx.value::<String>() {
                    self.token_range = TokenRange::parse(&id).id().to_owned();
                }
            }
            Act::PickDay => {
                if let Some(idx) = cx.value::<usize>() {
                    let claude_on = self.setting_bool(cx, "claude");
                    let codex_on = self.setting_bool(cx, "codex");
                    let days = self.rt.index.history_days(claude_on, codex_on);
                    let today = local_date_key(now_i64(cx), self.offset_min(cx));
                    let grid = heatmap_for(cx, &days, &today);
                    if let Some(cell) = grid.cells.get(idx).filter(|cell| !cell.future) {
                        self.picked_day = Some(cell.date.clone());
                    }
                }
            }
            Act::SortTable => {
                if let Some(val) = cx.value::<Value>() {
                    self.sort_col = val["column"].as_str().map(str::to_owned);
                    self.sort_down = val["down"].as_bool().unwrap_or(false);
                } else {
                    self.sort_col = None;
                }
            }
            Act::ResizeColumn => {
                if let Some(val) = cx.value::<Value>()
                    && let Some(col) = val["column"].as_str()
                {
                    self.widths.retain(|(k, _)| k != col);
                    if let Some(wide) = val["wide"].as_f64() {
                        self.widths.push((col.to_owned(), wide as f32));
                    }
                }
            }
            Act::DismissBudget => {
                self.rt.banner_lines.clear();
                self.rt.budget_watch.acknowledged();
                cx.hide_banner(BANNER_BUDGET);
            }
            Act::DbOpened(result) => {
                self.rt.opening = false;
                match result {
                    Ok(loaded) => {
                        self.rt.db = Some(loaded.db);
                        self.rt.db_reset = loaded.set_aside.is_some();
                        self.rt.saved = loaded.saved;
                        self.rt.index = loaded.index;
                        self.rt.prices = merged(&self.rt.index.prices);
                        self.rt.loaded = true;
                        self.rt.problem = None;
                        self.maybe_import_old(cx);
                        self.maybe_refresh_prices(cx, false);
                        if !self.rt.importing {
                            let manual = std::mem::take(&mut self.rt.pending_manual_scan);
                            self.trigger_scan(cx, manual);
                            self.check_budgets(cx);
                        }
                    }
                    Err(failure) => {
                        self.rt.loaded = true;
                        self.rt.problem = Some(failure.message);
                    }
                }
            }
            Act::OldImported(result) => {
                self.rt.importing = false;
                if let Ok(imported) = result
                    && imported.complete
                {
                    for (day, counts) in imported.frozen {
                        self.rt.index.frozen.entry(day).or_insert(counts);
                    }
                    if let Some(old_prices) = imported.prices
                        && self.rt.index.prices.is_empty()
                    {
                        self.rt.index.prices = old_prices;
                        self.rt.prices = merged(&self.rt.index.prices);
                    }
                    if self.rt.index.updated_at == 0
                        && let Some(at) = imported.updated_at
                    {
                        self.rt.index.updated_at = at;
                    }
                    self.rt.adopted = imported.adopted;
                    self.rt.index.imported = true;
                    self.rt.index.rebuild_days();
                    self.rt.brought_substantial_old = imported.substantial;
                    self.flush_db(cx);
                }
                let manual = std::mem::take(&mut self.rt.pending_manual_scan);
                self.trigger_scan(cx, manual);
            }
            Act::Scanned(seq, outcome) => {
                if seq != self.rt.scan_seq {
                    return;
                }
                let ScanOutcome {
                    index,
                    changed,
                    problem,
                    skipped_compressed,
                    ..
                } = *outcome;
                self.rt.skipped_compressed = skipped_compressed;
                self.rt.index = index;
                self.rt.problem = problem;
                if changed {
                    self.flush_db(cx);
                }
                self.rt.last_scan_ms = Some(now_i64(cx));
                self.rt.scanning = false;
                self.check_budgets(cx);
                if std::mem::take(&mut self.rt.pending_manual_scan) {
                    self.trigger_scan(cx, true);
                }
            }
            Act::SavedDb(result) => {
                self.rt.saving = false;
                match result {
                    Ok(next_saved) => {
                        self.rt.saved.commit(next_saved);
                        self.rt.save_failures = 0;
                        if self.rt.save_dirty {
                            self.flush_db(cx);
                        } else {
                            self.update_afresh(cx);
                        }
                    }
                    Err(_) => {
                        self.rt.save_failures = self.rt.save_failures.saturating_add(1);
                        self.update_afresh(cx);
                        let wait = retry_after(self.rt.save_failures);
                        let timer = cx.service::<TimerV1>();
                        let request = After {
                            id: TIMER_SAVE_RETRY.to_owned(),
                            millis: wait,
                            notice: None,
                        };
                        cx.send(async move { timer.after(Caller::default(), request).await });
                    }
                }
            }
            Act::PricesFetched(at_ms, result) => {
                self.rt.fetching_prices = false;
                match result {
                    Ok(table) => {
                        self.rt.index.prices = table;
                        self.rt.index.prices_updated_at = Some(at_ms);
                        self.rt.prices = merged(&self.rt.index.prices);
                        self.flush_db(cx);
                        self.check_budgets(cx);
                        self.schedule_prices(cx, prices::REFRESH_AFTER_MS as u64);
                    }
                    Err(_) => {
                        self.schedule_prices(cx, prices::RETRY_AFTER_MS as u64);
                    }
                }
            }
            Act::Due(due) => match due.id.as_str() {
                TIMER_TICK => {
                    self.schedule_tick(cx);
                    self.maybe_refresh_prices(cx, false);
                    if !self.rt.visible.is_empty() {
                        self.trigger_scan(cx, false);
                    }
                }
                TIMER_MIDNIGHT => {
                    self.schedule_midnight(cx);
                    let now = now_i64(cx);
                    let offset = self.offset_min(cx);
                    let today = local_date_key(now, offset);
                    if self.rt.index.prune_defaults(&today, periods(now, offset)) {
                        self.flush_db(cx);
                    }
                    self.maybe_refresh_prices(cx, false);
                }
                TIMER_PRICES => {
                    self.maybe_refresh_prices(cx, false);
                }
                TIMER_SAVE_RETRY => {
                    self.flush_db(cx);
                }
                _ => {}
            },
            Act::Clock(now) => {
                self.rt.offset_override = Some(now.utc_offset_minutes);
                self.schedule_midnight(cx);
                self.check_budgets(cx);
            }
        }
    }

    fn visible(&mut self, surface: &Surface, visible: bool, cx: &mut Cx<Act>) {
        self.rt.visible.retain(|known| known != surface);
        if visible {
            self.rt.visible.push(surface.clone());
            self.maybe_refresh_prices(cx, false);
            self.trigger_scan(cx, false);
        }
    }

    fn settings_changed(&mut self, cx: &mut Cx<Act>) {
        self.rt.adopted.clear();
        self.maybe_refresh_prices(cx, false);
        self.check_budgets(cx);
        self.trigger_scan(cx, true);
    }

    fn command(&mut self, command: &str, cx: &mut Cx<Act>) {
        if command == "refresh" {
            self.maybe_refresh_prices(cx, true);
            self.trigger_scan(cx, true);
        }
    }

    fn banner_closed(&mut self, id: &str, why: Closed, _cx: &mut Cx<Act>) {
        if id == BANNER_BUDGET {
            self.rt.banner_lines.clear();
            if why == Closed::HandedBack {
                self.rt.budget_watch.handed_back();
            } else if why != Closed::Withdrawn {
                self.rt.budget_watch.acknowledged();
            }
        }
    }
}

fuyu_plugin::export!(AgentCost);
