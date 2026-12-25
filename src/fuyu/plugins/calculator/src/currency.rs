use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};

use fuyu_plugin::api::Caller;
use fuyu_plugin::{Env, Failure, each};
use fuyu_system_base::timer::{Pace, Timer};
use fuyu_system_net::net::{Chunk, Request};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::dates::parse_date;
use crate::services::Net;

pub const DEFAULT_FROM: &str = "CNY";
pub const RATES_URL: &str = "https://open.er-api.com/v6/latest/USD";
pub const FALLBACK_RATES_URL: &str =
    "https://cdn.jsdelivr.net/npm/@fawazahmed0/currency-api@latest/v1/currencies/usd.json";
pub const REQUEST_TIMEOUT_MS: u32 = 10_000;
const MAX_RESPONSE_BYTES: usize = 1024 * 1024;
const MAX_STORED_CODES: usize = 400;

pub const CURRENCIES: &[&str] = &[
    "CNY", "USD", "EUR", "JPY", "HKD", "GBP", "KRW", "TWD", "MOP", "SGD", "AUD", "CAD", "CHF",
    "NZD", "THB", "MYR", "RUB", "INR", "VND", "PHP", "IDR", "AED", "SAR", "SEK", "NOK", "DKK",
    "BRL", "MXN", "ZAR", "TRY",
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RateOrigin {
    #[default]
    Primary,
    Fallback,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct RatesState {
    pub rates: BTreeMap<String, f64>,
    pub updated_at: Option<u64>,
    pub fetched_at: Option<u64>,
    pub origin: RateOrigin,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ParsedRates {
    pub rates: BTreeMap<String, f64>,
    pub updated_at: u64,
    pub origin: RateOrigin,
}

pub fn currency_pair(code: &str) -> (&'static str, &'static str) {
    match code {
        "CNY" => ("人民币", "Chinese yuan"),
        "USD" => ("美元", "US dollar"),
        "EUR" => ("欧元", "Euro"),
        "JPY" => ("日元", "Japanese yen"),
        "HKD" => ("港币", "Hong Kong dollar"),
        "GBP" => ("英镑", "British pound"),
        "KRW" => ("韩元", "South Korean won"),
        "TWD" => ("新台币", "New Taiwan dollar"),
        "MOP" => ("澳门元", "Macanese pataca"),
        "SGD" => ("新加坡元", "Singapore dollar"),
        "AUD" => ("澳元", "Australian dollar"),
        "CAD" => ("加元", "Canadian dollar"),
        "CHF" => ("瑞士法郎", "Swiss franc"),
        "NZD" => ("新西兰元", "New Zealand dollar"),
        "THB" => ("泰铢", "Thai baht"),
        "MYR" => ("马来西亚林吉特", "Malaysian ringgit"),
        "RUB" => ("卢布", "Russian ruble"),
        "INR" => ("印度卢比", "Indian rupee"),
        "VND" => ("越南盾", "Vietnamese dong"),
        "PHP" => ("菲律宾比索", "Philippine peso"),
        "IDR" => ("印尼盾", "Indonesian rupiah"),
        "AED" => ("阿联酋迪拉姆", "UAE dirham"),
        "SAR" => ("沙特里亚尔", "Saudi riyal"),
        "SEK" => ("瑞典克朗", "Swedish krona"),
        "NOK" => ("挪威克朗", "Norwegian krone"),
        "DKK" => ("丹麦克朗", "Danish krone"),
        "BRL" => ("巴西雷亚尔", "Brazilian real"),
        "MXN" => ("墨西哥比索", "Mexican peso"),
        "ZAR" => ("南非兰特", "South African rand"),
        "TRY" => ("土耳其里拉", "Turkish lira"),
        _ => ("", ""),
    }
}

pub fn currency_label(code: &str, env: &Env) -> String {
    let key = format!("currencies.{code}");
    env.t(&key).to_owned()
}

pub fn is_three_letter_code(code: &str) -> bool {
    code.len() == 3 && code.bytes().all(|b| b.is_ascii_uppercase())
}

pub fn convert_currency(rates: &BTreeMap<String, f64>, value: f64, from: &str, to: &str) -> Option<f64> {
    let &source = rates.get(from)?;
    let &target = rates.get(to)?;
    if !source.is_finite() || !target.is_finite() || source <= 0.0 || target <= 0.0 {
        return None;
    }
    Some((value / source) * target)
}

fn collect_rate_map(obj: &serde_json::Map<String, Value>, uppercase: bool) -> BTreeMap<String, f64> {
    let mut rates = BTreeMap::new();
    for (raw_code, val) in obj {
        let code = if uppercase { raw_code.to_ascii_uppercase() } else { raw_code.clone() };
        if !is_three_letter_code(&code) {
            continue;
        }
        let Some(rate) = val.as_f64() else { continue };
        if rate > 0.0 && rate.is_finite() {
            let known = CURRENCIES.contains(&code.as_str());
            if known || rates.len() < MAX_STORED_CODES {
                rates.insert(code, rate);
            }
        }
    }
    rates
}

pub fn parse_rates_response(body: &str, now_ms: u64) -> Option<ParsedRates> {
    let data: Value = serde_json::from_str(body).ok()?;
    if data.get("result")?.as_str()? != "success" {
        return None;
    }
    let rates_obj = data.get("rates")?.as_object()?;
    let rates = collect_rate_map(rates_obj, false);
    if !rates.contains_key("USD") {
        return None;
    }
    let updated_at = data
        .get("time_last_update_unix")
        .and_then(Value::as_f64)
        .filter(|v| *v > 0.0 && v.is_finite())
        .map_or(now_ms, |sec| (sec * 1000.0) as u64);
    Some(ParsedRates { rates, updated_at, origin: RateOrigin::Primary })
}

pub fn parse_currency_api_response(body: &str, now_ms: u64) -> Option<ParsedRates> {
    let data: Value = serde_json::from_str(body).ok()?;
    let usd_obj = data.get("usd")?.as_object()?;
    let rates = collect_rate_map(usd_obj, true);
    if !rates.contains_key("USD") {
        return None;
    }
    let updated_at = data
        .get("date")
        .and_then(Value::as_str)
        .and_then(parse_date)
        .and_then(|ms| u64::try_from(ms).ok())
        .unwrap_or(now_ms);
    Some(ParsedRates { rates, updated_at, origin: RateOrigin::Fallback })
}

pub fn is_fresh(state: &RatesState, now_ms: u64, hours: u64) -> bool {
    let Some(fetched_at) = state.fetched_at else {
        return false;
    };
    if state.rates.is_empty() {
        return false;
    }
    let span_ms = hours.clamp(1, 24) * 3_600_000;
    now_ms.saturating_sub(fetched_at) < span_ms
}

async fn download_body(
    net: &dyn Net,
    pace: &mut Pace,
    url: &str,
) -> Result<String, Failure> {
    let request = Request {
        url: url.to_owned(),
        headers: vec![("Accept".into(), "application/json".into())],
        connect_timeout_ms: REQUEST_TIMEOUT_MS,
        idle_timeout_ms: REQUEST_TIMEOUT_MS,
        total_timeout_ms: REQUEST_TIMEOUT_MS,
        ..Request::default()
    };
    let acc: Arc<Mutex<Result<String, Failure>>> = Arc::new(Mutex::new(Ok(String::new())));
    let acc_chunk = Arc::clone(&acc);
    let (out, handled) = each::<Chunk>(move |chunk| {
        let mut guard = acc_chunk.lock().unwrap_or_else(PoisonError::into_inner);
        let Ok(buf) = guard.as_mut() else { return };
        match chunk {
            Chunk::Head { status, .. } if status / 100 != 2 => {
                *guard = Err(Failure::new("http", format!("HTTP {status}")));
            }
            Chunk::Text { text } => {
                if buf.len() + text.len() > MAX_RESPONSE_BYTES {
                    *guard = Err(Failure::new("too-large", "response too large"));
                } else {
                    buf.push_str(&text);
                }
            }
            _ => {}
        }
    });
    net.request(Caller::default(), request, out).await?;
    handled.done()?;
    let body = acc
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()?;
    pace.spend(body.len()).await;
    Ok(body)
}

pub async fn fetch_latest_rates(
    net: Arc<dyn Net>,
    timer: Arc<dyn Timer>,
    now_ms: u64,
) -> Result<ParsedRates, Failure> {
    let mut pace = Pace::new(timer);
    let primary_try = match download_body(&*net, &mut pace, RATES_URL).await {
        Ok(body) => parse_rates_response(&body, now_ms)
            .ok_or_else(|| Failure::new("bad-response", "bad response")),
        Err(err) => Err(err),
    };
    match primary_try {
        Ok(parsed) => Ok(parsed),
        Err(primary_err) => {
            if let Ok(body) = download_body(&*net, &mut pace, FALLBACK_RATES_URL).await
                && let Some(parsed) = parse_currency_api_response(&body, now_ms)
            {
                return Ok(parsed);
            }
            Err(primary_err)
        }
    }
}
