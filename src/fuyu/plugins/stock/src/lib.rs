mod manage;
pub mod market;
pub mod model;
mod old;
pub mod page;
pub mod services;
pub mod sources;
mod widget;

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use fuyu_plugin::api::{Caller, Edit};
use fuyu_plugin::view::{IconSource, Level, Resized, Sort, Trail};
use fuyu_plugin::{Cx, Env, Failure, Node, Plugin, Point, Surface, Texts};
use fuyu_system_base::timer::{After, Cancel, Due, Every, Now};
use serde::{Deserialize, Serialize};

use crate::market::{any_open, is_session_time, looks_like_holiday, next_open_at, watched_markets};
use crate::model::{
    AddReason, BarMode, ColorScheme, FeedStatus, LayoutMode, MAX_STOCKS, Market, MarketFilter,
    PREFETCH_TRENDS, Quote, SOFT_REFRESH_MS, SourceId, StockItem, TREND_TTL_MS, TrendDir,
    TrendSeries, display_code, format_percent, format_price, market_of, move_item,
    normalize_bar_seconds, normalize_refresh_seconds, normalize_stock, normalize_stock_list,
    reorder_by_id, sample_stocks, tone_of, trend_of,
};
use crate::old::OldOutcome;
use crate::services::{FsV1, IslandOpen, IslandSettings, IslandV1, LegacyV1, NetV1, TimerV1};
use crate::sources::FetchResult;

pub const PAGE: &str = "main";
pub const BAR: &str = "stock-bar";
pub const WIDGET: &str = "main";
pub const SETTINGS: &str = "watchlist";

const REFRESH_TIMER: &str = "refresh";
const BAR_TIMER: &str = "bar";
const BACKOFF_MS: [u64; 4] = [60_000, 120_000, 300_000, 600_000];
const HOLIDAY_RECHECK_MS: u64 = 30 * 60_000;
const MAX_SLEEP_MS: u64 = 6 * 3_600_000;
const MIN_SLEEP_MS: u64 = 60_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OldNotice {
    Damaged,
    Unread,
    TooLarge,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Stock {
    pub initialized: bool,
    pub imported: bool,
    pub user_touched: bool,
    pub stocks: Vec<StockItem>,
    pub sample: bool,
    pub quotes: BTreeMap<String, Quote>,
    pub source: Option<SourceId>,
    pub updated_at: Option<i64>,
    pub override_layout: Option<LayoutMode>,
    pub override_color: Option<ColorScheme>,
    pub last_host_layout: String,
    pub last_host_color: String,
    pub selected: String,
    pub table_filter: MarketFilter,
    pub table_sort: Option<(String, bool)>,
    pub column_widths: BTreeMap<String, f32>,

    #[serde(skip)]
    pub trends: BTreeMap<String, TrendSeries>,
    #[serde(skip)]
    trend_tried_at: BTreeMap<String, i64>,
    #[serde(skip)]
    trend_queue: VecDeque<String>,
    #[serde(skip)]
    fetching_trend: Option<String>,
    #[serde(skip)]
    pub loading: bool,
    #[serde(skip)]
    asked_ids: BTreeSet<String>,
    #[serde(skip)]
    pub failures: u32,
    #[serde(skip)]
    pub next_at: Option<i64>,
    #[serde(skip)]
    armed_while_live: bool,
    #[serde(skip)]
    timer_armed: bool,
    #[serde(skip)]
    bar_index: usize,
    #[serde(skip)]
    bar_millis: u64,
    #[serde(skip)]
    on_bar: bool,
    #[serde(skip)]
    clock_offset_min: Option<i32>,
    #[serde(skip)]
    pub search_query: String,
    #[serde(skip)]
    pub searching: bool,
    #[serde(skip)]
    search_seq: u64,
    #[serde(skip)]
    pub search_results: Vec<StockItem>,
    #[serde(skip)]
    pub search_problem: String,
    #[serde(skip)]
    pub old_notice: Option<OldNotice>,
    #[serde(skip)]
    afresh_asked: bool,
}

#[derive(Serialize, Deserialize)]
pub enum Act {
    Refresh,
    Select(String),
    SetLayout(LayoutMode),
    SetColor(ColorScheme),
    TableFilter,
    TablePick,
    TableSort,
    TableResize,
    OpenSettings,
    OpenPage,
    RestoreSample,
    SearchInput,
    SearchSubmit,
    AddStock(StockItem),
    RemoveStock(String),
    MoveStock(usize, usize),
    ReorderStock,
    #[serde(skip)]
    Due(Due),
    #[serde(skip)]
    Clock(Now),
    #[serde(skip)]
    QuotesFetched(Result<FetchResult, Failure>),
    #[serde(skip)]
    TrendFetched(String, i64, Option<TrendSeries>),
    #[serde(skip)]
    SearchDone(u64, Result<Vec<StockItem>, Failure>),
    #[serde(skip)]
    Imported(Result<OldOutcome, Failure>),
}

fn setting_bool(env: &Env, key: &str, default: bool) -> bool {
    env.setting::<Option<bool>>(key).unwrap_or(default)
}

fn setting_u64(env: &Env, key: &str, default: u64) -> u64 {
    env.setting::<Option<u64>>(key).unwrap_or(default)
}

fn setting_string(env: &Env, key: &str, default: &str) -> String {
    env.setting::<Option<String>>(key).filter(|s| !s.is_empty()).unwrap_or_else(|| default.to_owned())
}

impl Stock {
    pub fn effective_layout(&self, env: &Env) -> LayoutMode {
        self.override_layout.unwrap_or_else(|| LayoutMode::from_setting(&setting_string(env, "layout", "split")))
    }

    pub fn effective_color(&self, env: &Env) -> ColorScheme {
        self.override_color.unwrap_or_else(|| ColorScheme::from_setting(&setting_string(env, "colorScheme", "redUp")))
    }

    pub fn refresh_seconds(&self, env: &Env) -> u64 {
        normalize_refresh_seconds(setting_u64(env, "refreshSeconds", 30))
    }

    pub fn bar_seconds(&self, env: &Env) -> u64 {
        normalize_bar_seconds(setting_u64(env, "barSeconds", 5))
    }

    pub fn show_in_bar(&self, env: &Env) -> bool {
        setting_bool(env, "showInBar", true)
    }

    pub fn bar_mode(&self, env: &Env) -> BarMode {
        BarMode::from_setting(&setting_string(env, "barMode", "rotate"))
    }

    pub fn bar_price(&self, env: &Env) -> bool {
        setting_bool(env, "barPrice", false)
    }

    pub fn refresh_on_open(&self, env: &Env) -> bool {
        setting_bool(env, "refreshOnOpen", true)
    }

    pub fn utc_offset_minutes(&self, env: &Env) -> i32 {
        if let Some(min) = self.clock_offset_min {
            return min;
        }
        let delta = (env.local_ms() as i64) - (env.now_ms() as i64);
        i32::try_from(delta.div_euclid(60_000)).unwrap_or(0)
    }

    pub fn active_stock(&self) -> Option<&StockItem> {
        self.stocks.iter().find(|item| item.id == self.selected).or_else(|| self.stocks.first())
    }

    pub fn feed_plan(&self, at_ms: i64, env: &Env) -> (FeedStatus, Option<u64>) {
        if self.stocks.is_empty() {
            return (FeedStatus::Idle, None);
        }
        let markets = watched_markets(&self.stocks);
        let in_session: Vec<Market> = markets
            .iter()
            .copied()
            .filter(|m| *m != Market::Other && is_session_time(*m, at_ms))
            .collect();
        let other_open = markets.contains(&Market::Other)
            && [Market::Cn, Market::Hk, Market::Us].into_iter().any(|m| is_session_time(m, at_ms));

        let retry = (self.failures > 0).then(|| BACKOFF_MS[(self.failures as usize - 1).min(BACKOFF_MS.len() - 1)]);
        if let Some(retry_ms) = retry
            && (!in_session.is_empty() || other_open || self.quotes.is_empty())
        {
            return (FeedStatus::Offline, Some(retry_ms));
        }

        let quotes_of = |market: Market| {
            self.stocks.iter().filter(move |item| market_of(&item.id) == market).map(|item| self.quotes.get(&item.id))
        };
        let active = in_session.iter().any(|m| !looks_like_holiday(*m, at_ms, quotes_of(*m))) || other_open;
        if active {
            return (FeedStatus::Live, Some(self.refresh_seconds(env) * 1_000));
        }
        if !in_session.is_empty() {
            return (FeedStatus::Holiday, Some(retry.unwrap_or(HOLIDAY_RECHECK_MS)));
        }
        let open_delay = next_open_at(&markets, at_ms).map_or(MAX_SLEEP_MS, |open| {
            (u64::try_from(open.saturating_sub(at_ms)).unwrap_or(0) + 5_000).clamp(MIN_SLEEP_MS, MAX_SLEEP_MS)
        });
        (FeedStatus::Closed, Some(retry.unwrap_or(open_delay)))
    }

    pub fn current_status(&self, env: &Env) -> FeedStatus {
        self.feed_plan(env.now_ms() as i64, env).0
    }

    fn sync_host_choices(&mut self, env: &Env) {
        let host_layout = setting_string(env, "layout", "split");
        if host_layout != self.last_host_layout {
            if !self.last_host_layout.is_empty() {
                self.override_layout = None;
            }
            self.last_host_layout = host_layout;
        }
        let host_color = setting_string(env, "colorScheme", "redUp");
        if host_color != self.last_host_color {
            if !self.last_host_color.is_empty() {
                self.override_color = None;
            }
            self.last_host_color = host_color;
        }
    }

    fn arm_refresh(&mut self, cx: &mut Cx<Act>) {
        let now_ms = cx.now_ms() as i64;
        let (status, delay) = self.feed_plan(now_ms, cx);
        let timer = cx.service::<TimerV1>();
        match delay {
            Some(millis) => {
                self.next_at = Some(now_ms + millis as i64);
                self.armed_while_live = status == FeedStatus::Live;
                self.timer_armed = true;
                let request = After { id: REFRESH_TIMER.to_owned(), millis, notice: None };
                cx.send(async move { timer.after(Caller::default(), request).await });
            }
            None => {
                self.next_at = None;
                self.armed_while_live = false;
                if std::mem::take(&mut self.timer_armed) {
                    let request = Cancel { id: REFRESH_TIMER.to_owned() };
                    cx.send(async move { timer.cancel(Caller::default(), request).await.map(drop) });
                }
            }
        }
    }

    fn sync_bar(&mut self, cx: &mut Cx<Act>) {
        let count = self.stocks.len();
        let show = self.show_in_bar(cx) && count > 0;
        let rotate = show && self.bar_mode(cx) == BarMode::Rotate && count > 1;
        let wanted_millis = if rotate { self.bar_seconds(cx) * 1_000 } else { 0 };
        if wanted_millis != self.bar_millis {
            self.bar_millis = wanted_millis;
            let timer = cx.service::<TimerV1>();
            if wanted_millis == 0 {
                let request = Cancel { id: BAR_TIMER.to_owned() };
                cx.send(async move { timer.cancel(Caller::default(), request).await.map(drop) });
            } else {
                let request = Every { id: BAR_TIMER.to_owned(), millis: wanted_millis };
                cx.send(async move { timer.every(Caller::default(), request).await });
            }
        }
        if !show {
            if std::mem::take(&mut self.on_bar) {
                cx.hide_trail(BAR);
            }
            return;
        }
        let idx = if rotate { self.bar_index % count } else { 0 };
        let stock = &self.stocks[idx];
        let quote = self.quotes.get(&stock.id);
        let trend = trend_of(quote);
        let arrow = match trend {
            TrendDir::Up => "↑",
            TrendDir::Down => "↓",
            TrendDir::Flat | TrendDir::None => "",
        };
        let pct = if quote.is_some_and(|q| q.price.is_some()) {
            format_percent(quote.and_then(|q| q.percent))
        } else {
            "--".to_owned()
        };
        let text = match quote.and_then(|q| q.price).filter(|_| self.bar_price(cx)) {
            Some(price) => format!("{} {} {arrow}{pct}", stock.name, format_price(Some(price))),
            None => format!("{} {arrow}{pct}", stock.name),
        };
        let trail = Trail {
            icon: Some(IconSource::Name("trending-up".to_owned())),
            text,
            name: format!("{} {}", stock.name, display_code(stock)),
            tone: tone_of(trend, self.effective_color(cx)),
            level: Level::Ambient,
            ..Trail::default()
        };
        cx.trail(BAR, &trail);
        self.on_bar = true;
    }

    fn refresh(&mut self, cx: &mut Cx<Act>, soft: bool) {
        if self.loading {
            return;
        }
        if self.stocks.is_empty() {
            self.arm_refresh(cx);
            self.sync_bar(cx);
            return;
        }
        let now_ms = cx.now_ms() as i64;
        if soft && self.updated_at.is_some_and(|at| now_ms.saturating_sub(at) < SOFT_REFRESH_MS) {
            return;
        }
        let ids: Vec<String> = self.stocks.iter().map(|s| s.id.clone()).collect();
        self.asked_ids = ids.iter().cloned().collect();
        self.loading = true;
        cx.run(sources::fetch_quotes(cx.service::<NetV1>(), cx.service::<TimerV1>(), ids), Act::QuotesFetched);
    }

    fn enqueue_trend(&mut self, id: &str, now_ms: i64, cx: &mut Cx<Act>) {
        if id.is_empty() || !self.stocks.iter().any(|s| s.id == id) {
            return;
        }
        if self.trends.get(id).is_some_and(|s| now_ms.saturating_sub(s.updated_at) < TREND_TTL_MS) {
            return;
        }
        let stamp = self.updated_at.unwrap_or(0);
        if self.trend_tried_at.get(id).copied() == Some(stamp) {
            return;
        }
        if self.fetching_trend.as_deref() == Some(id) || self.trend_queue.iter().any(|q| q == id) {
            return;
        }
        self.trend_queue.push_back(id.to_owned());
        self.pump_trends(cx);
    }

    fn pump_trends(&mut self, cx: &mut Cx<Act>) {
        if self.fetching_trend.is_some() {
            return;
        }
        let now_ms = cx.now_ms() as i64;
        let stamp = self.updated_at.unwrap_or(0);
        while let Some(id) = self.trend_queue.pop_front() {
            if !self.stocks.iter().any(|s| s.id == id) {
                continue;
            }
            if self.trends.get(&id).is_some_and(|s| now_ms.saturating_sub(s.updated_at) < TREND_TTL_MS) {
                continue;
            }
            if self.trend_tried_at.get(&id).copied() == Some(stamp) {
                continue;
            }
            self.fetching_trend = Some(id.clone());
            self.trend_tried_at.insert(id.clone(), stamp);
            let (net, timer) = (cx.service::<NetV1>(), cx.service::<TimerV1>());
            cx.run(sources::fetch_trend(net, timer, id.clone(), now_ms), move |s| Act::TrendFetched(id, stamp, s));
            return;
        }
    }

    fn prefetch_trends(&mut self, cx: &mut Cx<Act>) {
        let now_ms = cx.now_ms() as i64;
        let mut wanted: Vec<String> = self.stocks.iter().take(PREFETCH_TRENDS).map(|s| s.id.clone()).collect();
        if let Some(active) = self.active_stock().map(|s| s.id.clone())
            && !wanted.contains(&active)
            && cx.is_visible(&Surface::page(PAGE))
        {
            wanted.push(active);
        }
        for id in wanted {
            self.enqueue_trend(&id, now_ms, cx);
        }
    }

    pub fn try_add(&mut self, raw: &StockItem) -> Result<StockItem, AddReason> {
        let Some(stock) = normalize_stock(raw) else { return Err(AddReason::Invalid) };
        if self.stocks.iter().any(|item| item.id == stock.id) {
            return Err(AddReason::Duplicate);
        }
        if self.stocks.len() >= MAX_STOCKS {
            return Err(AddReason::Full);
        }
        self.stocks.push(stock.clone());
        self.sample = false;
        self.user_touched = true;
        Ok(stock)
    }

    fn handle_due(&mut self, due: Due, cx: &mut Cx<Act>) {
        if due.id == BAR_TIMER {
            if !self.stocks.is_empty() {
                self.bar_index = (self.bar_index + 1) % self.stocks.len();
                self.sync_bar(cx);
            }
            return;
        }
        if due.id != REFRESH_TIMER {
            return;
        }
        self.timer_armed = false;
        if self.stocks.is_empty() {
            return;
        }
        let now_ms = cx.now_ms() as i64;
        let markets = watched_markets(&self.stocks);
        if any_open(&markets, now_ms) || self.failures > 0 || self.updated_at.is_none() || self.armed_while_live {
            self.refresh(cx, false);
        } else {
            self.arm_refresh(cx);
        }
    }

    fn handle_imported(&mut self, outcome: Result<OldOutcome, Failure>, cx: &mut Cx<Act>) {
        let mut trigger_afresh = false;
        match outcome {
            Ok(OldOutcome::Clean | OldOutcome::SettingsOnly) => self.imported = true,
            Ok(OldOutcome::TooLarge) => {
                self.imported = true;
                self.old_notice = Some(OldNotice::TooLarge);
            }
            Ok(OldOutcome::Damaged) => {
                self.imported = true;
                if !self.user_touched {
                    self.stocks.clear();
                    self.quotes.clear();
                    self.sample = false;
                }
                self.old_notice = Some(OldNotice::Damaged);
            }
            Ok(OldOutcome::Loaded { stocks, sample, quotes, large }) => {
                self.imported = true;
                trigger_afresh = large;
                if !self.user_touched {
                    self.stocks = stocks;
                    self.sample = sample;
                    for (id, quote) in quotes {
                        self.quotes.entry(id).or_insert(quote);
                    }
                    let allowed: BTreeSet<&str> = self.stocks.iter().map(|s| s.id.as_str()).collect();
                    self.quotes.retain(|id, _| allowed.contains(id.as_str()));
                }
            }
            Err(failure) => {
                if failure.code != Failure::NOT_READY {
                    eprintln!("old stock settings could not be read: {}", failure.code);
                    self.old_notice = Some(OldNotice::Unread);
                }
            }
        }
        self.sync_bar(cx);
        self.arm_refresh(cx);
        if !self.stocks.is_empty() {
            self.refresh(cx, false);
        }
        if trigger_afresh && !self.afresh_asked {
            self.afresh_asked = true;
            cx.start_afresh(true);
        }
    }
}

impl Plugin for Stock {
    type Act = Act;

    const TEXT: Texts = Texts {
        zh: include_str!("../text/zh.toml"),
        en: include_str!("../text/en.toml"),
    };

    fn view(&self, surface: &Surface, env: &Env) -> Node {
        match surface.point {
            Point::Widget => widget::widget_view(self, env),
            Point::Settings => manage::settings_page(self, env),
            _ => page::island_page(self, env),
        }
    }

    fn start(&mut self, cx: &mut Cx<Act>) {
        if !self.initialized {
            self.initialized = true;
            self.stocks = sample_stocks(cx.locale().starts_with("zh"));
            self.sample = true;
        } else {
            self.stocks = normalize_stock_list(&self.stocks);
            if self.stocks.is_empty() {
                self.sample = false;
            }
        }
        self.sync_host_choices(cx);
        cx.watch(TimerV1::due(), (), Act::Due);
        cx.watch(TimerV1::clock(), (), Act::Clock);
        self.sync_bar(cx);
        self.arm_refresh(cx);
        if !self.imported {
            let work = old::fetch(cx.service::<LegacyV1>(), cx.service::<FsV1>(), cx.service::<TimerV1>());
            cx.run(work, Act::Imported);
        } else if !self.stocks.is_empty() {
            self.refresh(cx, false);
        }
    }

    fn visible(&mut self, surface: &Surface, visible: bool, cx: &mut Cx<Act>) {
        if !visible {
            return;
        }
        if surface.point == Point::IslandPage {
            if self.refresh_on_open(cx) && !self.stocks.is_empty() {
                self.refresh(cx, true);
            }
            if let Some(active) = self.active_stock().map(|s| s.id.clone()) {
                self.enqueue_trend(&active, cx.now_ms() as i64, cx);
            }
        } else if surface.point == Point::Widget
            && let Some(lead) = self.stocks.first().map(|s| s.id.clone())
        {
            self.enqueue_trend(&lead, cx.now_ms() as i64, cx);
        }
    }

    fn settings_changed(&mut self, cx: &mut Cx<Act>) {
        self.sync_host_choices(cx);
        self.arm_refresh(cx);
        self.sync_bar(cx);
    }

    fn command(&mut self, command: &str, cx: &mut Cx<Act>) {
        if command == "refresh" {
            self.refresh(cx, false);
        }
    }

    fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
        match act {
            Act::Refresh => self.refresh(cx, false),
            Act::Select(id) => {
                self.selected = id.clone();
                self.enqueue_trend(&id, cx.now_ms() as i64, cx);
            }
            Act::SetLayout(mode) => self.override_layout = Some(mode),
            Act::SetColor(scheme) => {
                self.override_color = Some(scheme);
                self.sync_bar(cx);
            }
            Act::TableFilter => self.table_filter = MarketFilter::from_id(&cx.value::<String>().unwrap_or_default()),
            Act::TablePick => {
                if let Some(first) = cx.value::<Vec<String>>().and_then(|ids| ids.into_iter().next()) {
                    self.selected = first.clone();
                    self.enqueue_trend(&first, cx.now_ms() as i64, cx);
                }
            }
            Act::TableSort => {
                if let Some(sort) = cx.value::<Sort>() {
                    self.table_sort = Some((sort.column, sort.down));
                }
            }
            Act::TableResize => {
                if let Some(resized) = cx.value::<Resized>() {
                    match resized.wide {
                        Some(w) => drop(self.column_widths.insert(resized.column, w)),
                        None => drop(self.column_widths.remove(&resized.column)),
                    }
                }
            }
            Act::OpenSettings => {
                let island = cx.service::<IslandV1>();
                cx.send(async move { island.settings(Caller::default(), IslandSettings { plugin: String::new() }).await });
            }
            Act::OpenPage => {
                let island = cx.service::<IslandV1>();
                cx.send(async move { island.open(Caller::default(), IslandOpen { page: PAGE.to_owned() }).await });
            }
            Act::RestoreSample => {
                if !self.stocks.is_empty() && !self.sample {
                    return;
                }
                self.stocks = sample_stocks(cx.locale().starts_with("zh"));
                self.sample = true;
                self.user_touched = true;
                self.old_notice = None;
                self.sync_bar(cx);
                self.arm_refresh(cx);
                self.refresh(cx, false);
            }
            Act::SearchInput => {
                self.search_query = cx.value().unwrap_or_default();
                self.search_problem.clear();
                self.search_seq += 1;
                self.searching = false;
                if self.search_query.trim().is_empty() {
                    self.search_results.clear();
                }
            }
            Act::SearchSubmit => {
                if let Some(typed) = cx.value::<String>() {
                    self.search_query = typed;
                }
                let keyword = self.search_query.trim().to_owned();
                if keyword.is_empty() || self.searching {
                    return;
                }
                self.searching = true;
                self.search_problem.clear();
                self.search_seq += 1;
                let seq = self.search_seq;
                let (net, timer) = (cx.service::<NetV1>(), cx.service::<TimerV1>());
                cx.run(sources::search_stocks(net, timer, keyword), move |res| Act::SearchDone(seq, res));
            }
            Act::SearchDone(seq, result) => {
                if seq != self.search_seq {
                    return;
                }
                self.searching = false;
                if self.search_query.trim().is_empty() {
                    self.search_results.clear();
                    return;
                }
                match result {
                    Ok(found) => {
                        if found.is_empty() {
                            self.search_problem = cx.t("settings.noResults").to_owned();
                        }
                        self.search_results = found;
                    }
                    Err(_) => {
                        self.search_results.clear();
                        self.search_problem = cx.t("settings.searchFailed").to_owned();
                    }
                }
            }
            Act::AddStock(item) => {
                self.search_problem.clear();
                match self.try_add(&item) {
                    Ok(_) => {
                        self.old_notice = None;
                        if let Some(surface) = cx.surface().cloned()
                            && self.stocks.len() >= MAX_STOCKS
                        {
                            cx.edit(&surface, page::SEARCH_INPUT, Edit::Clear);
                            self.search_query.clear();
                            self.search_results.clear();
                        }
                        self.sync_bar(cx);
                        self.arm_refresh(cx);
                        self.refresh(cx, false);
                    }
                    Err(AddReason::Invalid) => self.search_problem = cx.t("settings.invalid").to_owned(),
                    Err(AddReason::Duplicate) => self.search_problem = cx.t("settings.duplicate").to_owned(),
                    Err(AddReason::Full) => self.search_problem = cx.t("settings.full").to_owned(),
                }
            }
            Act::RemoveStock(id) => {
                self.stocks.retain(|item| item.id != id);
                self.quotes.remove(&id);
                self.trends.remove(&id);
                self.trend_tried_at.remove(&id);
                self.sample = false;
                self.user_touched = true;
                if self.selected == id {
                    self.selected.clear();
                }
                self.sync_bar(cx);
                self.arm_refresh(cx);
            }
            Act::MoveStock(from, to) => {
                if from < self.stocks.len() && to < self.stocks.len() && from != to {
                    self.stocks = move_item(&self.stocks, from, to);
                    self.sample = false;
                    self.user_touched = true;
                    self.sync_bar(cx);
                }
            }
            Act::ReorderStock => {
                let Some(moved) = cx.row().map(str::to_owned) else { return };
                let before = cx.value::<String>();
                if reorder_by_id(&mut self.stocks, &moved, before.as_deref()) {
                    self.sample = false;
                    self.user_touched = true;
                    self.sync_bar(cx);
                }
            }
            Act::Due(due) => self.handle_due(due, cx),
            Act::Clock(now) => {
                self.clock_offset_min = Some(now.utc_offset_minutes);
                self.arm_refresh(cx);
            }
            Act::QuotesFetched(result) => {
                self.loading = false;
                match result {
                    Ok(fetched) => {
                        for quote in fetched.quotes {
                            self.quotes.insert(quote.id.clone(), quote);
                        }
                        let valid: BTreeSet<&str> = self.stocks.iter().map(|s| s.id.as_str()).collect();
                        self.quotes.retain(|id, _| valid.contains(id.as_str()));
                        self.trends.retain(|id, _| valid.contains(id.as_str()));
                        self.source = Some(fetched.source);
                        self.updated_at = Some(cx.now_ms() as i64);
                        self.failures = 0;
                        self.prefetch_trends(cx);
                    }
                    Err(_) => self.failures = self.failures.saturating_add(1),
                }
                self.arm_refresh(cx);
                self.sync_bar(cx);
                if self.stocks.iter().any(|s| !self.asked_ids.contains(&s.id)) {
                    self.refresh(cx, false);
                }
            }
            Act::TrendFetched(id, _stamp, series) => {
                if self.fetching_trend.as_deref() == Some(id.as_str()) {
                    self.fetching_trend = None;
                }
                if let Some(found) = series
                    && self.stocks.iter().any(|s| s.id == id)
                {
                    self.trends.insert(id, found);
                }
                self.pump_trends(cx);
            }
            Act::Imported(outcome) => self.handle_imported(outcome, cx),
        }
    }
}

fuyu_plugin::export!(Stock);
