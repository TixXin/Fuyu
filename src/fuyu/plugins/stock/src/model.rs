use std::collections::{BTreeMap, BTreeSet};

use fuyu_plugin::view::Tone;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const MAX_STOCKS: usize = 20;
pub const SOFT_REFRESH_MS: i64 = 10_000;
pub const TREND_TTL_MS: i64 = 2 * 60_000;
pub const PREFETCH_TRENDS: usize = 8;
pub const MAX_TREND_POINTS: usize = 64;
pub const REFRESH_OPTIONS: [u64; 5] = [15, 30, 60, 120, 300];
pub const BAR_SECONDS_OPTIONS: [u64; 4] = [3, 5, 8, 10];

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Market {
    Cn,
    Hk,
    Us,
    Other,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ColorScheme {
    #[default]
    RedUp,
    GreenUp,
}

impl ColorScheme {
    pub fn from_setting(raw: &str) -> Self {
        if raw == "greenUp" { Self::GreenUp } else { Self::RedUp }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::RedUp => "redUp",
            Self::GreenUp => "greenUp",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BarMode {
    #[default]
    Rotate,
    Fixed,
}

impl BarMode {
    pub fn from_setting(raw: &str) -> Self {
        if raw == "fixed" { Self::Fixed } else { Self::Rotate }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LayoutMode {
    #[default]
    Split,
    Table,
}

impl LayoutMode {
    pub fn from_setting(raw: &str) -> Self {
        if raw == "table" { Self::Table } else { Self::Split }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Split => "split",
            Self::Table => "table",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MarketFilter {
    #[default]
    All,
    Cn,
    Hk,
    Us,
}

impl MarketFilter {
    pub fn from_id(raw: &str) -> Self {
        match raw {
            "cn" => Self::Cn,
            "hk" => Self::Hk,
            "us" => Self::Us,
            _ => Self::All,
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Cn => "cn",
            Self::Hk => "hk",
            Self::Us => "us",
        }
    }

    pub fn matches(self, market: Market) -> bool {
        match self {
            Self::All => true,
            Self::Cn => market == Market::Cn,
            Self::Hk => market == Market::Hk,
            Self::Us => market == Market::Us,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SourceId {
    Eastmoney,
    Tencent,
}

impl SourceId {
    pub fn text_key(self) -> &'static str {
        match self {
            Self::Eastmoney => "source.eastmoney",
            Self::Tencent => "source.tencent",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FeedStatus {
    #[default]
    Idle,
    Live,
    Closed,
    Holiday,
    Offline,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrendDir {
    Up,
    Down,
    Flat,
    None,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct StockItem {
    pub id: String,
    pub code: String,
    pub name: String,
    pub kind: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Quote {
    pub id: String,
    pub price: Option<f64>,
    pub change: Option<f64>,
    pub percent: Option<f64>,
    pub time: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub open: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub high: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub low: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pre_close: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct TrendSeries {
    pub id: String,
    pub pre_close: Option<f64>,
    pub points: Vec<f64>,
    pub updated_at: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AddReason {
    Invalid,
    Duplicate,
    Full,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WidgetMode {
    Compact,
    Wide,
    Strip,
    List,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WidgetPlan {
    pub mode: WidgetMode,
    pub side_rows: usize,
    pub strip_cards: usize,
    pub list_rows: usize,
    pub show_spark: bool,
    pub show_code: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WatchlistTally {
    pub up: usize,
    pub down: usize,
}

pub fn is_quote_id(value: &str) -> bool {
    let Some((market, code)) = value.split_once('.') else {
        return false;
    };
    let market_ok = (1..=3).contains(&market.len()) && market.bytes().all(|b| b.is_ascii_digit());
    let code_ok = (1..=16).contains(&code.len())
        && code
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-'));
    market_ok && code_ok
}

pub fn clip_str(value: &str, max_chars: usize) -> String {
    value.trim().chars().take(max_chars).collect()
}

pub fn code_from_id(id: &str) -> &str {
    id.split_once('.').map_or(id, |(_, code)| code)
}

pub fn normalize_stock(item: &StockItem) -> Option<StockItem> {
    if !is_quote_id(&item.id) {
        return None;
    }
    let clipped_code = clip_str(&item.code, 16);
    let code = if clipped_code.is_empty() {
        code_from_id(&item.id).to_owned()
    } else {
        clipped_code
    };
    let clipped_name = clip_str(&item.name, 32);
    let name = if clipped_name.is_empty() {
        code.clone()
    } else {
        clipped_name
    };
    let kind = clip_str(&item.kind, 16);
    Some(StockItem {
        id: item.id.clone(),
        code,
        name,
        kind,
    })
}

pub fn normalize_stock_json(raw: &Value) -> Option<StockItem> {
    let obj = raw.as_object()?;
    let id = obj.get("id")?.as_str()?;
    let code = obj.get("code").and_then(Value::as_str).unwrap_or_default();
    let name = obj.get("name").and_then(Value::as_str).unwrap_or_default();
    let kind = obj.get("kind").and_then(Value::as_str).unwrap_or_default();
    normalize_stock(&StockItem {
        id: id.to_owned(),
        code: code.to_owned(),
        name: name.to_owned(),
        kind: kind.to_owned(),
    })
}

pub fn normalize_stock_list(items: &[StockItem]) -> Vec<StockItem> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for raw in items {
        let Some(stock) = normalize_stock(raw) else {
            continue;
        };
        if out.len() >= MAX_STOCKS {
            break;
        }
        if seen.insert(stock.id.clone()) {
            out.push(stock);
        }
    }
    out
}

pub fn sample_stocks(zh: bool) -> Vec<StockItem> {
    let rows: [(&str, &str, &str, &str); 6] = if zh {
        [
            ("1.000001", "000001", "上证指数", "指数"),
            ("1.600519", "600519", "贵州茅台", "沪A"),
            ("116.00700", "00700", "腾讯控股", "港股"),
            ("105.AAPL", "AAPL", "苹果", "美股"),
            ("105.NVDA", "NVDA", "英伟达", "美股"),
            ("0.300750", "300750", "宁德时代", "深A"),
        ]
    } else {
        [
            ("1.000001", "000001", "SSE Composite", "Index"),
            ("1.600519", "600519", "Kweichow Moutai", "SSE"),
            ("116.00700", "00700", "Tencent", "HK"),
            ("105.AAPL", "AAPL", "Apple", "US"),
            ("105.NVDA", "NVDA", "NVIDIA", "US"),
            ("0.300750", "300750", "CATL", "SZSE"),
        ]
    };
    rows.into_iter()
        .map(|(id, code, name, kind)| StockItem {
            id: id.to_owned(),
            code: code.to_owned(),
            name: name.to_owned(),
            kind: kind.to_owned(),
        })
        .collect()
}

pub fn market_of(id: &str) -> Market {
    match id.split_once('.').map(|(prefix, _)| prefix) {
        Some("0" | "1") => Market::Cn,
        Some("116" | "124" | "128") => Market::Hk,
        Some("105" | "106" | "107") => Market::Us,
        _ => Market::Other,
    }
}

pub fn cn_exchange(id: &str) -> &'static str {
    if id.starts_with("1.") {
        return "sh";
    }
    let code = code_from_id(id);
    if code.starts_with('8') || code.starts_with('4') || code.starts_with("92") {
        "bj"
    } else {
        "sz"
    }
}

pub fn market_badge(stock: &StockItem) -> String {
    match market_of(&stock.id) {
        Market::Cn => cn_exchange(&stock.id).to_ascii_uppercase(),
        Market::Hk => "HK".to_owned(),
        Market::Us => "US".to_owned(),
        Market::Other => {
            let head: String = stock.kind.chars().take(4).collect();
            let upper = head.to_uppercase();
            if upper.is_empty() { "MKT".to_owned() } else { upper }
        }
    }
}

pub fn display_code(stock: &StockItem) -> String {
    match market_of(&stock.id) {
        Market::Cn => format!("{}{}", cn_exchange(&stock.id).to_ascii_uppercase(), stock.code),
        Market::Hk => format!("HK{}", stock.code),
        Market::Us | Market::Other => stock.code.replace('_', "."),
    }
}

pub fn move_item<T: Clone>(list: &[T], from: usize, to: usize) -> Vec<T> {
    let mut next = list.to_vec();
    if from >= next.len() || to >= next.len() || from == to {
        return next;
    }
    let item = next.remove(from);
    next.insert(to, item);
    next
}

pub fn reorder_by_id(stocks: &mut Vec<StockItem>, moved_id: &str, before_id: Option<&str>) -> bool {
    let Some(from) = stocks.iter().position(|item| item.id == moved_id) else {
        return false;
    };
    if before_id == Some(moved_id) {
        return false;
    }
    let item = stocks.remove(from);
    match before_id.and_then(|before| stocks.iter().position(|known| known.id == before)) {
        Some(at) => stocks.insert(at, item),
        None => stocks.push(item),
    }
    true
}

pub fn trend_of(quote: Option<&Quote>) -> TrendDir {
    let Some(quote) = quote else {
        return TrendDir::None;
    };
    let (Some(_price), Some(change)) = (quote.price, quote.change) else {
        return TrendDir::None;
    };
    if change > 0.0 {
        TrendDir::Up
    } else if change < 0.0 {
        TrendDir::Down
    } else {
        TrendDir::Flat
    }
}

pub fn tone_of(trend: TrendDir, scheme: ColorScheme) -> Tone {
    match (trend, scheme) {
        (TrendDir::Up, ColorScheme::RedUp) | (TrendDir::Down, ColorScheme::GreenUp) => Tone::Danger,
        (TrendDir::Down, ColorScheme::RedUp) | (TrendDir::Up, ColorScheme::GreenUp) => Tone::Good,
        (TrendDir::Flat | TrendDir::None, _) => Tone::Dim,
    }
}

pub fn chart_tone_of(trend: TrendDir, scheme: ColorScheme) -> Tone {
    match trend {
        TrendDir::Up | TrendDir::Down => tone_of(trend, scheme),
        TrendDir::Flat | TrendDir::None => Tone::Accent,
    }
}

pub fn decimals_for(price: f64) -> usize {
    if price.abs() >= 1.0 { 2 } else { 3 }
}

pub fn format_price(value: Option<f64>) -> String {
    match value {
        Some(v) if v.is_finite() => format!("{v:.prec$}", prec = decimals_for(v.abs())),
        _ => "--".to_owned(),
    }
}

pub fn format_percent(value: Option<f64>) -> String {
    match value {
        Some(v) if v.is_finite() => {
            let sign = if v > 0.0 { "+" } else if v < 0.0 { "−" } else { "" };
            format!("{sign}{:.2}%", v.abs())
        }
        _ => "--".to_owned(),
    }
}

pub fn format_change(value: Option<f64>, price: Option<f64>) -> String {
    match value {
        Some(v) if v.is_finite() => {
            let sign = if v > 0.0 { "+" } else if v < 0.0 { "−" } else { "" };
            let basis = price.filter(|p| p.is_finite()).unwrap_or(v);
            format!("{sign}{:.prec$}", v.abs(), prec = decimals_for(basis.abs()))
        }
        _ => "--".to_owned(),
    }
}

pub fn normalize_refresh_seconds(value: u64) -> u64 {
    if REFRESH_OPTIONS.contains(&value) { value } else { 30 }
}

pub fn normalize_bar_seconds(value: u64) -> u64 {
    if BAR_SECONDS_OPTIONS.contains(&value) { value } else { 5 }
}

pub fn widget_plan(width: i32, height: i32, stock_count: usize) -> WidgetPlan {
    let safe_w = if width > 0 { width } else { 112 };
    let safe_h = if height > 0 { height } else { 112 };
    let tall = safe_h >= 180;
    let mode = if tall {
        WidgetMode::List
    } else if safe_w >= 340 {
        WidgetMode::Strip
    } else if safe_w >= 190 {
        WidgetMode::Wide
    } else {
        WidgetMode::Compact
    };
    let others = stock_count.saturating_sub(1);
    let side_rows = if mode == WidgetMode::Wide {
        others.min(if safe_h >= 112 { 3 } else { 2 })
    } else {
        0
    };
    let strip_cards = if mode == WidgetMode::Strip {
        let slots = ((safe_w - 188).div_euclid(90)).clamp(1, 4) as usize;
        others.min(slots)
    } else {
        0
    };
    let list_rows = if mode == WidgetMode::List {
        let slots = ((safe_h - 34).div_euclid(31)).max(3) as usize;
        stock_count.min(slots)
    } else {
        0
    };
    WidgetPlan {
        mode,
        side_rows,
        strip_cards,
        list_rows,
        show_spark: (mode == WidgetMode::List && safe_w >= 240)
            || (mode == WidgetMode::Wide && others == 0)
            || mode == WidgetMode::Strip,
        show_code: safe_w >= 220,
    }
}

pub fn tally_quotes(stocks: &[StockItem], quotes: &BTreeMap<String, Quote>) -> WatchlistTally {
    let mut up = 0;
    let mut down = 0;
    for stock in stocks {
        match trend_of(quotes.get(&stock.id)) {
            TrendDir::Up => up += 1,
            TrendDir::Down => down += 1,
            TrendDir::Flat | TrendDir::None => {}
        }
    }
    WatchlistTally { up, down }
}
