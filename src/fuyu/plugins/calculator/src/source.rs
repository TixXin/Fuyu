use std::collections::BTreeMap;

use fuyu_contracts_search::source::{
    Action, Answer, Asks, Found, Item, Ran, Source,
};
use fuyu_plugin::Cx;

use crate::Act;
use crate::currency::convert_currency;
use crate::dates::is_iso_date_literal;
use crate::expr::try_eval;
use crate::format::{format_amount, format_plain, is_plain_number};
use crate::model::cut_chars;
use crate::query::{Target, parse_query};
use crate::services::SearchSourceV1;
use crate::units::{UnitCategory, convert_unit};

pub const SOURCE: &str = "calculator";
pub const ORDER: i32 = 20;
pub const WAIT_MS: u32 = 2_500;
const TITLE_LIMIT: usize = 200;
const ID_LIMIT: usize = 200;
const MAX_QUERY_BYTES: usize = 1_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchKind {
    Calc,
    Unit,
    Currency,
}

impl SearchKind {
    pub const fn prefix(self) -> &'static str {
        match self {
            Self::Calc => "calc",
            Self::Unit => "unit",
            Self::Currency => "currency",
        }
    }

    pub const fn subtitle_key(self) -> &'static str {
        match self {
            Self::Calc => "search.calcSub",
            Self::Unit => "search.unitSub",
            Self::Currency => "search.currencySub",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchHit {
    pub id: String,
    pub title: String,
    pub kind: SearchKind,
    pub copy: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SearchOutcome {
    None,
    NeedsRates,
    Hit(SearchHit),
}

fn has_digit(text: &str) -> bool {
    text.bytes().any(|b| b.is_ascii_digit())
}

fn has_operator_or_fn(text: &str) -> bool {
    if text.chars().any(|ch| {
        matches!(
            ch,
            '+' | '-'
                | '*'
                | '/'
                | '^'
                | '%'
                | '!'
                | '('
                | ')'
                | '×'
                | '＊'
                | '✕'
                | '·'
                | '÷'
                | '／'
                | '＋'
                | '－'
                | '−'
                | '—'
                | '（'
                | '）'
                | '√'
                | 'π'
        )
    }) {
        return true;
    }
    let lower = text.to_ascii_lowercase();
    let mut word = String::new();
    for ch in lower.chars() {
        if ch.is_ascii_alphanumeric() {
            word.push(ch);
        } else {
            if is_calc_word(&word) {
                return true;
            }
            word.clear();
        }
    }
    is_calc_word(&word)
}

fn is_calc_word(word: &str) -> bool {
    matches!(
        word,
        "sqrt"
            | "cbrt"
            | "abs"
            | "ln"
            | "log"
            | "lg"
            | "log2"
            | "exp"
            | "sin"
            | "cos"
            | "tan"
            | "asin"
            | "acos"
            | "atan"
            | "round"
            | "floor"
            | "ceil"
            | "min"
            | "max"
            | "pi"
    )
}

pub fn extract_pinned_expr(item_id: &str) -> Option<&str> {
    for prefix in ["calc:", "unit:", "currency:"] {
        if let Some(rest) = item_id.strip_prefix(prefix) {
            let trimmed = rest.trim();
            if !trimmed.is_empty() {
                return Some(trimmed);
            }
        }
    }
    None
}

fn make_hit(text: &str, shown: &str, copy: String, kind: SearchKind) -> SearchHit {
    SearchHit {
        id: cut_chars(&format!("{}:{text}", kind.prefix()), ID_LIMIT),
        title: cut_chars(&format!("{text} = {shown}"), TITLE_LIMIT),
        kind,
        copy,
    }
}

pub fn evaluate_search(
    raw: &str,
    digits: usize,
    rates: &BTreeMap<String, f64>,
    unit_name: &dyn Fn(UnitCategory, &str) -> String,
) -> SearchOutcome {
    let text = raw.trim();
    if text.is_empty() || text.len() > MAX_QUERY_BYTES || !has_digit(text) || is_plain_number(text) {
        return SearchOutcome::None;
    }
    if let Some(query) = parse_query(text, &BTreeMap::new()) {
        return match (query.from, query.to) {
            (Target::Currency { code: from }, Target::Currency { code: to }) => {
                match convert_currency(rates, query.value, from, to) {
                    Some(value) if value.is_finite() => {
                        let amount = format_amount(value);
                        let copy = amount.replace(',', "");
                        SearchOutcome::Hit(make_hit(
                            text,
                            &format!("{amount} {to}"),
                            copy,
                            SearchKind::Currency,
                        ))
                    }
                    _ => SearchOutcome::NeedsRates,
                }
            }
            (
                Target::Unit { category: cat_from, id: from },
                Target::Unit { category: cat_to, id: to },
            ) if cat_from == cat_to => match convert_unit(cat_from, query.value, from, to) {
                Some(value) if value.is_finite() => {
                    let plain = format_plain(value, digits);
                    let shown = format!("{plain} {}", unit_name(cat_to, to));
                    SearchOutcome::Hit(make_hit(text, &shown, plain, SearchKind::Unit))
                }
                _ => SearchOutcome::None,
            },
            _ => SearchOutcome::None,
        };
    }
    if is_iso_date_literal(text) || !has_operator_or_fn(text) {
        return SearchOutcome::None;
    }
    let Some(value) = try_eval(text) else {
        return SearchOutcome::None;
    };
    if !value.is_finite() {
        return SearchOutcome::None;
    }
    let plain = format_plain(value, digits);
    if plain == text {
        return SearchOutcome::None;
    }
    let shown = plain.clone();
    SearchOutcome::Hit(make_hit(text, &shown, plain, SearchKind::Calc))
}

pub fn hit_to_found(hit: SearchHit, subtitle: &str) -> Found {
    let mut item = Item::new(hit.id, hit.title);
    item.subtitle = subtitle.to_owned();
    item.icon = "calculator".to_owned();
    Found::new(item, 1.0)
}

pub fn register(cx: &mut Cx<Act>) {
    let open_action = Action {
        id: "open".to_owned(),
        title: cx.t("search.open").to_owned(),
        icon: "calculator".to_owned(),
    };
    let source = Source {
        id: SOURCE.to_owned(),
        title: cx.t("search.title").to_owned(),
        icon: "calculator".to_owned(),
        order: ORDER,
        asks: Some(Asks { min_chars: 1, wait_ms: WAIT_MS }),
        actions: vec![open_action],
        ..Source::default()
    };
    let search = cx.service::<SearchSourceV1>();
    cx.send(async move { search.register(Default::default(), source).await.map(drop) });
}

pub fn send_answer(query: u64, items: Vec<Found>, cx: &mut Cx<Act>) {
    let answer = Answer {
        query,
        source: SOURCE.to_owned(),
        items,
        problem: None,
    };
    let search = cx.service::<SearchSourceV1>();
    cx.send(async move { search.answer(Default::default(), answer).await.map(drop) });
}

pub fn send_ran(ran: Ran, cx: &mut Cx<Act>) {
    let search = cx.service::<SearchSourceV1>();
    cx.send(async move { search.ran(Default::default(), ran).await.map(drop) });
}
