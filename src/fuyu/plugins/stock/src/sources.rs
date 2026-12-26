use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::sync::Arc;

use fuyu_plugin::api::Caller;
use fuyu_plugin::{Failure, collect};
use fuyu_system_base::pieces::{fields, items};
use fuyu_system_base::timer::Pace;
use serde_json::Value;

use crate::market::{exchange_zone, zoned_to_utc};
use crate::model::{
    MAX_TREND_POINTS, Market, Quote, SourceId, StockItem, TrendSeries, clip_str, cn_exchange,
    code_from_id, is_quote_id, market_of,
};
use crate::services::{HttpChunk, HttpRequest, Net, Timer, pace_of};

const TIMEOUT_MS: u32 = 8_000;
const MAX_BODY_BYTES: usize = 4 << 20;
const SEARCH_TOKEN: &str = "D43BF722C8E33BDC906FB84D85E326E8";
const EASTMONEY_FIELDS: &str = "f2,f3,f4,f12,f13,f14,f15,f16,f17,f18,f124";

pub const QUOTE_URL: &str = "https://push2.eastmoney.com/api/qt/ulist.np/get";
pub const TREND_URL: &str = "https://push2.eastmoney.com/api/qt/stock/trends2/get";
pub const SEARCH_URL: &str = "https://searchapi.eastmoney.com/api/suggest/get";
pub const TENCENT_URL: &str = "https://qt.gtimg.cn/q=";
pub const TENCENT_MIN_URL: &str = "https://web.ifzq.gtimg.cn/appstock/app/minute/query?code=";
pub const TENCENT_US_MIN_URL: &str = "https://web.ifzq.gtimg.cn/appstock/app/UsMinute/query?code=";

#[derive(Clone, Debug, PartialEq)]
pub struct FetchResult {
    pub quotes: Vec<Quote>,
    pub source: SourceId,
}

pub fn encode_component(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for byte in input.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(char::from(byte));
        } else {
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

pub fn eastmoney_quote_url(ids: &[String]) -> String {
    let secids: Vec<String> = ids.iter().map(|id| encode_component(id)).collect();
    format!(
        "{QUOTE_URL}?fltt=2&invt=2&fields={EASTMONEY_FIELDS}&secids={}",
        secids.join(",")
    )
}

pub fn search_url(keyword: &str) -> String {
    format!(
        "{SEARCH_URL}?input={}&type=14&token={SEARCH_TOKEN}&count=10",
        encode_component(keyword)
    )
}

fn num_json(value: Option<&Value>) -> Option<f64> {
    match value? {
        Value::Number(n) => n.as_f64().filter(|v| v.is_finite()),
        Value::String(s) => num_str(s),
        _ => None,
    }
}

fn num_str(raw: &str) -> Option<f64> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed == "-" {
        return None;
    }
    let clean = trimmed.strip_prefix('+').unwrap_or(trimmed);
    clean
        .parse::<serde_json::Number>()
        .ok()?
        .as_f64()
        .filter(|v| v.is_finite())
}

fn positive_json(value: Option<&Value>) -> Option<f64> {
    num_json(value).filter(|v| *v > 0.0)
}

fn positive_str(raw: &str) -> Option<f64> {
    num_str(raw).filter(|v| *v > 0.0)
}

fn string_or_num(value: Option<&Value>) -> Option<String> {
    match value? {
        Value::String(s) if !s.is_empty() => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

fn find_part<'a>(parts: &[ (String, &'a str) ], name: &str) -> Option<&'a str> {
    parts.iter().rfind(|(known, _)| known == name).map(|(_, value)| *value)
}

fn parse_eastmoney_row(row: &Value) -> Option<Quote> {
    let obj = row.as_object()?;
    let f12 = string_or_num(obj.get("f12"))?;
    let f13 = string_or_num(obj.get("f13"))?;
    let price = num_json(obj.get("f2"));
    let time = num_json(obj.get("f124"))
        .filter(|t| *t > 0.0)
        .map(|t| (t * 1_000.0) as i64);
    Some(Quote {
        id: format!("{f13}.{f12}"),
        price,
        change: if price.is_some() { num_json(obj.get("f4")) } else { None },
        percent: if price.is_some() { num_json(obj.get("f3")) } else { None },
        time,
        open: positive_json(obj.get("f17")),
        high: positive_json(obj.get("f15")),
        low: positive_json(obj.get("f16")),
        pre_close: positive_json(obj.get("f18")),
    })
}

pub async fn parse_eastmoney(body: &str, pace: &mut Pace) -> Result<Vec<Quote>, Failure> {
    let trimmed = body.trim_start_matches('\u{feff}');
    let top = fields(trimmed, pace)
        .await
        .ok_or_else(|| Failure::new(Failure::BAD_PARAMS, "invalid eastmoney json"))?;
    let Some(data_raw) = find_part(&top, "data") else {
        return Ok(Vec::new());
    };
    if data_raw.trim() == "null" {
        return Ok(Vec::new());
    }
    let Some(data_fields) = fields(data_raw, pace).await else {
        return Ok(Vec::new());
    };
    let Some(diff_raw) = find_part(&data_fields, "diff") else {
        return Ok(Vec::new());
    };
    let mut quotes = Vec::new();
    if let Some(arr) = items(diff_raw, pace).await {
        for raw in arr {
            if let Ok(val) = serde_json::from_str::<Value>(raw)
                && let Some(quote) = parse_eastmoney_row(&val)
            {
                quotes.push(quote);
            }
            pace.spend(raw.len()).await;
        }
    } else if let Some(map_entries) = fields(diff_raw, pace).await {
        for (_, raw) in map_entries {
            if let Ok(val) = serde_json::from_str::<Value>(raw)
                && let Some(quote) = parse_eastmoney_row(&val)
            {
                quotes.push(quote);
            }
            pace.spend(raw.len()).await;
        }
    }
    Ok(quotes)
}

pub fn tencent_symbol(id: &str) -> Option<String> {
    let code = code_from_id(id);
    match market_of(id) {
        Market::Cn => Some(format!("{}{code}", cn_exchange(id))),
        Market::Hk if id.starts_with("116.") => Some(format!("hk{code}")),
        Market::Us => Some(format!("us{}", code.replace('_', "."))),
        _ => None,
    }
}

pub fn tencent_minute_code(id: &str) -> Option<(String, bool)> {
    let raw = code_from_id(id);
    match market_of(id) {
        Market::Cn => Some((format!("{}{raw}", cn_exchange(id)), false)),
        Market::Hk if id.starts_with("116.") => Some((format!("hk{raw}"), false)),
        Market::Us => {
            let clean = raw.replace('_', ".");
            let suffix = if id.starts_with("105.") {
                ".OQ"
            } else if id.starts_with("106.") {
                ".N"
            } else {
                ".AM"
            };
            Some((format!("us{clean}{suffix}"), true))
        }
        _ => None,
    }
}

fn parse_tencent_timestamp(text: &str, id: &str) -> Option<i64> {
    let s = text.trim().as_bytes();
    let mut pos = 0usize;
    let take_digits = |pos: &mut usize, len: usize| -> Option<u32> {
        let slice = s.get(*pos..*pos + len)?;
        if !slice.iter().all(u8::is_ascii_digit) {
            return None;
        }
        *pos += len;
        std::str::from_utf8(slice).ok()?.parse().ok()
    };
    let eat_opt = |pos: &mut usize, allowed: &[u8]| {
        if let Some(b) = s.get(*pos)
            && allowed.contains(b)
        {
            *pos += 1;
        }
    };
    let year = i32::try_from(take_digits(&mut pos, 4)?).ok()?;
    eat_opt(&mut pos, b"-/");
    let month = take_digits(&mut pos, 2)?;
    eat_opt(&mut pos, b"-/");
    let day = take_digits(&mut pos, 2)?;
    eat_opt(&mut pos, b" ");
    let hour = take_digits(&mut pos, 2)?;
    eat_opt(&mut pos, b":");
    let minute = take_digits(&mut pos, 2)?;
    eat_opt(&mut pos, b":");
    let second = take_digits(&mut pos, 2)?;
    if pos != s.len() || !(1..=12).contains(&month) || !(1..=31).contains(&day) || hour >= 24 || minute >= 60 || second >= 60 {
        return None;
    }
    Some(zoned_to_utc(
        year,
        month,
        day,
        hour,
        minute,
        second,
        exchange_zone(market_of(id)),
    ))
}

pub async fn parse_tencent(body: &str, ids: &[String], pace: &mut Pace) -> Vec<Quote> {
    let mut by_symbol = BTreeMap::new();
    for id in ids {
        if let Some(sym) = tencent_symbol(id) {
            by_symbol.insert(sym.to_ascii_lowercase(), id.as_str());
        }
    }
    let mut quotes = Vec::new();
    let mut rest = body;
    while let Some(v_idx) = rest.find("v_") {
        let after_v = &rest[v_idx + 2..];
        let sym_len = after_v
            .bytes()
            .take_while(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.'))
            .count();
        if sym_len == 0 {
            rest = after_v;
            continue;
        }
        let symbol = &after_v[..sym_len];
        let after_sym = &after_v[sym_len..];
        let Some(after_eq) = after_sym.strip_prefix("=\"") else {
            rest = after_sym;
            continue;
        };
        let Some(end_quote) = after_eq.find('"') else {
            break;
        };
        let payload = &after_eq[..end_quote];
        rest = &after_eq[end_quote + 1..];
        pace.spend(payload.len() + sym_len + 4).await;

        let Some(&id) = by_symbol.get(&symbol.to_ascii_lowercase()) else {
            continue;
        };
        let parts: Vec<&str> = payload.split('~').collect();
        let code = code_from_id(id).replace('_', ".").to_ascii_uppercase();
        let code_dot = format!("{code}.");
        let Some(at) = parts.iter().enumerate().skip(2).find_map(|(index, part)| {
            let upper = part.to_ascii_uppercase();
            (upper == code || upper.starts_with(&code_dot)).then_some(index)
        }) else {
            continue;
        };
        let price = parts.get(at + 1).copied().and_then(num_str);
        let live = price.is_some_and(|p| p > 0.0);
        let pre_close = parts.get(at + 2).copied().and_then(positive_str);
        let open = parts.get(at + 3).copied().and_then(positive_str);
        let time = parts
            .get(at + 28)
            .copied()
            .and_then(|raw| parse_tencent_timestamp(raw, id));
        let change = if live { parts.get(at + 29).copied().and_then(num_str) } else { None };
        let percent = if live { parts.get(at + 30).copied().and_then(num_str) } else { None };
        let high = parts.get(at + 31).copied().and_then(positive_str);
        let low = parts.get(at + 32).copied().and_then(positive_str);
        quotes.push(Quote {
            id: id.to_owned(),
            price: if live { price } else { None },
            change,
            percent,
            time,
            open,
            high,
            low,
            pre_close,
        });
    }
    quotes
}

pub fn downsample(points: &[f64], max: usize) -> Vec<f64> {
    if points.len() <= max || max < 2 {
        return points.to_vec();
    }
    let mut out = Vec::with_capacity(max);
    let last_in = (points.len() - 1) as f64;
    let last_out = (max - 1) as f64;
    for i in 0..max {
        let pos = (i as f64) * last_in / last_out;
        let idx = ((pos + 0.5).floor() as usize).min(points.len() - 1);
        out.push(points[idx]);
    }
    out
}

pub async fn parse_tencent_minute(
    body: &str,
    id: &str,
    code: &str,
    now_ms: i64,
    pace: &mut Pace,
) -> Option<TrendSeries> {
    let top = fields(body.trim_start_matches('\u{feff}'), pace).await?;
    let data_raw = find_part(&top, "data")?;
    let buckets = fields(data_raw, pace).await?;
    let bucket_raw = find_part(&buckets, code)
        .or_else(|| buckets.first().map(|(_, value)| *value))?;
    let bucket_fields = fields(bucket_raw, pace).await?;
    let inner_data_raw = find_part(&bucket_fields, "data")?;
    let inner_fields = fields(inner_data_raw, pace).await?;
    let rows_raw = find_part(&inner_fields, "data")?;
    let rows = items(rows_raw, pace).await?;
    if rows.len() < 2 {
        return None;
    }
    let mut raw_points = Vec::with_capacity(rows.len());
    for raw in rows {
        if let Ok(line) = serde_json::from_str::<String>(raw)
            && let Some(price_token) = line.split_whitespace().nth(1)
            && let Some(val) = positive_str(price_token)
        {
            raw_points.push(val);
        }
        pace.spend(raw.len()).await;
    }
    if raw_points.len() < 2 {
        return None;
    }
    let pre_close = async {
        let qt_raw = find_part(&bucket_fields, "qt")?;
        let qt_map = fields(qt_raw, pace).await?;
        let qt_row_raw = find_part(&qt_map, code)
            .or_else(|| qt_map.first().map(|(_, value)| *value))?;
        let qt_arr: Vec<Value> = serde_json::from_str(qt_row_raw).ok()?;
        positive_json(qt_arr.get(4))
    }
    .await;
    Some(TrendSeries {
        id: id.to_owned(),
        pre_close,
        points: downsample(&raw_points, MAX_TREND_POINTS),
        updated_at: now_ms,
    })
}

pub async fn parse_eastmoney_trend(
    body: &str,
    id: &str,
    now_ms: i64,
    pace: &mut Pace,
) -> Option<TrendSeries> {
    let top = fields(body.trim_start_matches('\u{feff}'), pace).await?;
    let data_raw = find_part(&top, "data")?;
    let data_fields = fields(data_raw, pace).await?;
    let trends_raw = find_part(&data_fields, "trends")?;
    let rows = items(trends_raw, pace).await?;
    if rows.len() < 2 {
        return None;
    }
    let mut raw_points = Vec::with_capacity(rows.len());
    for raw in rows {
        if let Ok(line) = serde_json::from_str::<String>(raw)
            && let Some(price_token) = line.split(',').nth(1)
            && let Some(val) = positive_str(price_token)
        {
            raw_points.push(val);
        }
        pace.spend(raw.len()).await;
    }
    if raw_points.len() < 2 {
        return None;
    }
    let pre_close = find_part(&data_fields, "preClose")
        .and_then(|raw| serde_json::from_str::<Value>(raw).ok())
        .and_then(|val| positive_json(Some(&val)));
    Some(TrendSeries {
        id: id.to_owned(),
        pre_close,
        points: downsample(&raw_points, MAX_TREND_POINTS),
        updated_at: now_ms,
    })
}

pub async fn parse_search(body: &str, pace: &mut Pace) -> Result<Vec<StockItem>, Failure> {
    let top = fields(body.trim_start_matches('\u{feff}'), pace)
        .await
        .ok_or_else(|| Failure::new(Failure::BAD_PARAMS, "invalid search json"))?;
    let Some(table_raw) = find_part(&top, "QuotationCodeTable") else {
        return Ok(Vec::new());
    };
    let Some(table_fields) = fields(table_raw, pace).await else {
        return Ok(Vec::new());
    };
    let Some(data_raw) = find_part(&table_fields, "Data") else {
        return Ok(Vec::new());
    };
    let Some(rows) = items(data_raw, pace).await else {
        return Ok(Vec::new());
    };
    let mut found = Vec::new();
    let mut seen = BTreeSet::new();
    for raw in rows {
        pace.spend(raw.len()).await;
        let Ok(Value::Object(item)) = serde_json::from_str::<Value>(raw) else {
            continue;
        };
        let id = item
            .get("QuoteID")
            .and_then(Value::as_str)
            .unwrap_or_default();
        if !is_quote_id(id) || !seen.insert(id.to_owned()) {
            continue;
        }
        let code = item
            .get("Code")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map_or_else(|| code_from_id(id).to_owned(), |s| clip_str(s, 16));
        let name = item
            .get("Name")
            .and_then(Value::as_str)
            .map(|s| clip_str(s, 32))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| id.to_owned());
        let kind = item
            .get("SecurityTypeName")
            .and_then(Value::as_str)
            .map(|s| clip_str(s, 16))
            .unwrap_or_default();
        found.push(StockItem {
            id: id.to_owned(),
            code,
            name,
            kind,
        });
        if found.len() >= 8 {
            break;
        }
    }
    Ok(found)
}

async fn get_text(net: &dyn Net, url: String, pace: &mut Pace) -> Result<String, Failure> {
    let request = HttpRequest {
        url,
        total_timeout_ms: TIMEOUT_MS,
    };
    let (out, heard) = collect::<HttpChunk>();
    net.request(Caller::default(), request, out).await?;
    let mut body = String::new();
    for chunk in heard.take()? {
        match chunk {
            HttpChunk::Head { status } if status / 100 != 2 => {
                return Err(Failure::new("http", format!("HTTP {status}")));
            }
            HttpChunk::Text { text } => {
                if body.len() + text.len() > MAX_BODY_BYTES {
                    return Err(Failure::new("too-large", "response exceeded limit"));
                }
                pace.spend(text.len() / 4).await;
                body.push_str(&text);
            }
            HttpChunk::Head { .. } | HttpChunk::Other => {}
        }
    }
    Ok(body)
}

pub async fn fetch_quotes(
    net: Arc<dyn Net>,
    timer: Arc<dyn Timer>,
    ids: Vec<String>,
) -> Result<FetchResult, Failure> {
    let mut pace = pace_of(timer);
    let mut first_error: Option<Failure> = None;
    match get_text(&*net, eastmoney_quote_url(&ids), &mut pace).await {
        Ok(body) => match parse_eastmoney(&body, &mut pace).await {
            Ok(quotes) if !quotes.is_empty() => {
                return Ok(FetchResult {
                    quotes,
                    source: SourceId::Eastmoney,
                });
            }
            Ok(_) => {}
            Err(err) => first_error = Some(err),
        },
        Err(err) => first_error = Some(err),
    }

    let symbols: Vec<String> = ids.iter().filter_map(|id| tencent_symbol(id)).collect();
    if symbols.is_empty() {
        return Err(first_error.unwrap_or_else(|| Failure::new("empty", "no quotes")));
    }
    match get_text(&*net, format!("{TENCENT_URL}{}", symbols.join(",")), &mut pace).await {
        Ok(body) => {
            let quotes = parse_tencent(&body, &ids, &mut pace).await;
            if !quotes.is_empty() {
                return Ok(FetchResult {
                    quotes,
                    source: SourceId::Tencent,
                });
            }
        }
        Err(err) => {
            if first_error.is_none() {
                first_error = Some(err);
            }
        }
    }
    Err(first_error.unwrap_or_else(|| Failure::new("empty", "no quotes")))
}

pub async fn fetch_trend(
    net: Arc<dyn Net>,
    timer: Arc<dyn Timer>,
    id: String,
    now_ms: i64,
) -> Option<TrendSeries> {
    let mut pace = pace_of(timer);
    if let Some((code, us)) = tencent_minute_code(&id) {
        let base = if us { TENCENT_US_MIN_URL } else { TENCENT_MIN_URL };
        let url = format!("{base}{}", encode_component(&code));
        if let Ok(body) = get_text(&*net, url, &mut pace).await
            && let Some(series) = parse_tencent_minute(&body, &id, &code, now_ms, &mut pace).await
        {
            return Some(series);
        }
    }
    let url = format!(
        "{TREND_URL}?fields1=f1,f2,f3,f5,f8,f10&fields2=f51,f53&secid={}&ndays=1&iscr=0",
        encode_component(&id)
    );
    let body = get_text(&*net, url, &mut pace).await.ok()?;
    parse_eastmoney_trend(&body, &id, now_ms, &mut pace).await
}

pub async fn search_stocks(
    net: Arc<dyn Net>,
    timer: Arc<dyn Timer>,
    keyword: String,
) -> Result<Vec<StockItem>, Failure> {
    let trimmed = clip_str(&keyword, 32);
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    let mut pace = pace_of(timer);
    let body = get_text(&*net, search_url(&trimmed), &mut pace).await?;
    parse_search(&body, &mut pace).await
}
