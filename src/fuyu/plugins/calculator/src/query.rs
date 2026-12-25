use std::collections::BTreeMap;
use std::sync::OnceLock;

use crate::currency::{CURRENCIES, currency_pair};
use crate::expr::try_evaluate;
use crate::units::{UNIT_CATEGORIES, UnitCategory};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    Unit { category: UnitCategory, id: &'static str },
    Currency { code: &'static str },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Query {
    pub value: f64,
    pub from: Target,
    pub to: Target,
}

const EXTRA: &[(&str, Target)] = &[
    ("公里", Target::Unit { category: UnitCategory::Length, id: "km" }),
    ("英寸", Target::Unit { category: UnitCategory::Length, id: "in" }),
    ("inch", Target::Unit { category: UnitCategory::Length, id: "in" }),
    ("inches", Target::Unit { category: UnitCategory::Length, id: "in" }),
    ("feet", Target::Unit { category: UnitCategory::Length, id: "ft" }),
    ("公分", Target::Unit { category: UnitCategory::Length, id: "cm" }),
    ("平米", Target::Unit { category: UnitCategory::Area, id: "m2" }),
    ("平方", Target::Unit { category: UnitCategory::Area, id: "m2" }),
    ("sqm", Target::Unit { category: UnitCategory::Area, id: "m2" }),
    ("公斤", Target::Unit { category: UnitCategory::Weight, id: "kg" }),
    ("千克", Target::Unit { category: UnitCategory::Weight, id: "kg" }),
    ("kilo", Target::Unit { category: UnitCategory::Weight, id: "kg" }),
    ("℃", Target::Unit { category: UnitCategory::Temperature, id: "c" }),
    ("°c", Target::Unit { category: UnitCategory::Temperature, id: "c" }),
    ("摄氏", Target::Unit { category: UnitCategory::Temperature, id: "c" }),
    ("℉", Target::Unit { category: UnitCategory::Temperature, id: "f" }),
    ("°f", Target::Unit { category: UnitCategory::Temperature, id: "f" }),
    ("华氏", Target::Unit { category: UnitCategory::Temperature, id: "f" }),
    ("km/h", Target::Unit { category: UnitCategory::Speed, id: "kmh" }),
    ("kph", Target::Unit { category: UnitCategory::Speed, id: "kmh" }),
    ("m/s", Target::Unit { category: UnitCategory::Speed, id: "mps" }),
    ("度", Target::Unit { category: UnitCategory::Angle, id: "deg" }),
    ("°", Target::Unit { category: UnitCategory::Angle, id: "deg" }),
    ("kw·h", Target::Unit { category: UnitCategory::Energy, id: "kWh" }),
    ("$", Target::Currency { code: "USD" }),
    ("¥", Target::Currency { code: "CNY" }),
    ("￥", Target::Currency { code: "CNY" }),
    ("€", Target::Currency { code: "EUR" }),
    ("£", Target::Currency { code: "GBP" }),
    ("元", Target::Currency { code: "CNY" }),
    ("块", Target::Currency { code: "CNY" }),
    ("rmb", Target::Currency { code: "CNY" }),
    ("美金", Target::Currency { code: "USD" }),
    ("刀", Target::Currency { code: "USD" }),
    ("港元", Target::Currency { code: "HKD" }),
    ("台币", Target::Currency { code: "TWD" }),
    ("韩币", Target::Currency { code: "KRW" }),
    ("日币", Target::Currency { code: "JPY" }),
];

const CONNECTORS: &[(&str, bool)] = &[
    ("换成", false),
    ("换算成", false),
    ("转成", false),
    ("转换成", false),
    ("转为", false),
    ("等于多少", false),
    ("等于", false),
    ("是多少", false),
    ("合多少", false),
    ("是", false),
    ("->", false),
    ("→", false),
    ("=", false),
    ("into", true),
    ("to", true),
    ("in", true),
    ("as", true),
];

fn norm_key(text: &str) -> String {
    text.chars()
        .filter(|ch| !ch.is_whitespace())
        .flat_map(char::to_lowercase)
        .collect()
}

fn is_skipped(category: UnitCategory, id: &str) -> bool {
    matches!(
        (category, id),
        (UnitCategory::Speed, "c")
            | (UnitCategory::Temperature, "r" | "re")
            | (UnitCategory::Length, "in")
    )
}

fn add_alias(map: &mut BTreeMap<String, Target>, alias: &str, target: Target) {
    let k = norm_key(alias);
    if !k.is_empty() && !map.contains_key(&k) {
        map.insert(k, target);
    }
}

fn build_aliases() -> BTreeMap<String, Target> {
    let mut map = BTreeMap::new();
    let mut words = Vec::new();
    for category in UNIT_CATEGORIES {
        for unit in category.units() {
            if is_skipped(category, unit.id) {
                continue;
            }
            let target = Target::Unit { category, id: unit.id };
            add_alias(&mut map, unit.id, target.clone());
            for name in [unit.zh, unit.en] {
                for part in name.split(['（', '）', '(', ')']) {
                    let piece = part.trim();
                    if piece.is_empty() {
                        continue;
                    }
                    add_alias(&mut map, piece, target.clone());
                    for word in piece.split_whitespace() {
                        if !word.is_ascii() || word.len() > 2 {
                            words.push((word.to_owned(), target.clone()));
                        }
                    }
                }
            }
        }
    }
    for (word, target) in words {
        let base = norm_key(&word);
        let singular = base.strip_suffix('s').unwrap_or(&base);
        if !map.contains_key(singular) && !map.contains_key(&base) {
            map.insert(base, target);
        }
    }
    for &code in CURRENCIES {
        let target = Target::Currency { code };
        add_alias(&mut map, code, target.clone());
        let (zh, en) = currency_pair(code);
        add_alias(&mut map, zh, target.clone());
        add_alias(&mut map, en, target);
    }
    for (alias, target) in EXTRA {
        map.insert(norm_key(alias), target.clone());
    }
    map.insert(
        "in".to_owned(),
        Target::Unit { category: UnitCategory::Length, id: "in" },
    );
    map
}

fn alias_map() -> &'static BTreeMap<String, Target> {
    static ALIASES: OnceLock<BTreeMap<String, Target>> = OnceLock::new();
    ALIASES.get_or_init(build_aliases)
}

pub fn resolve_unit(text: &str) -> Option<Target> {
    let k = norm_key(text);
    let map = alias_map();
    if let Some(found) = map.get(&k) {
        return Some(found.clone());
    }
    if k.len() > 3
        && let Some(singular) = k.strip_suffix('s')
    {
        return map.get(singular).cloned();
    }
    None
}

fn is_cjk(ch: char) -> bool {
    ('\u{4e00}'..='\u{9fff}').contains(&ch)
}

fn is_currency_symbol(ch: char) -> bool {
    matches!(ch, '$' | '€' | '£' | '¥' | '￥')
}

fn is_unit_start(ch: char) -> bool {
    ch.is_ascii_alphabetic() || matches!(ch, '°' | '℃' | '℉') || is_currency_symbol(ch) || is_cjk(ch)
}

fn is_unit_continue(ch: char) -> bool {
    ch.is_ascii_alphanumeric()
        || matches!(ch, '_' | '°' | '²' | '³' | '/' | '·')
        || is_cjk(ch)
}

fn amount_ends_valid(amount: &str) -> bool {
    let trimmed = amount.trim_end();
    let Some(last) = trimmed.chars().next_back() else {
        return false;
    };
    if last.is_ascii_digit() || matches!(last, ')' | 'π' | 'e' | 'E' | '.' | '%' | '!') {
        return true;
    }
    let lower = trimmed.to_ascii_lowercase();
    if let Some(prefix) = lower.strip_suffix("ans") {
        let boundary = prefix
            .chars()
            .next_back()
            .is_none_or(|ch| !ch.is_ascii_alphanumeric());
        let had_space = amount.len() > trimmed.len();
        return boundary && had_space;
    }
    false
}

fn split_amount(text: &str) -> Option<(&str, &str)> {
    let trimmed = text.trim();
    let mut chars = trimmed.chars();
    let first = chars.next()?;
    if is_currency_symbol(first) {
        let rest = trimmed[first.len_utf8()..].trim();
        if !rest.is_empty() {
            return Some((rest, &trimmed[..first.len_utf8()]));
        }
    }
    let indices: Vec<(usize, char)> = trimmed.char_indices().collect();
    for &(idx, ch) in &indices {
        if !is_unit_start(ch) {
            continue;
        }
        let unit = &trimmed[idx..];
        let valid_unit = is_currency_symbol(ch) && unit.chars().count() == 1
            || unit.chars().skip(1).all(is_unit_continue);
        if !valid_unit {
            continue;
        }
        let before = &trimmed[..idx];
        if amount_ends_valid(before) {
            return Some((before.trim(), unit));
        }
    }
    None
}

fn same_kind(a: &Target, b: &Target) -> bool {
    match (a, b) {
        (Target::Currency { .. }, Target::Currency { .. }) => true,
        (Target::Unit { category: ca, .. }, Target::Unit { category: cb, .. }) => ca == cb,
        _ => false,
    }
}

fn is_bare_degree(raw: &str) -> bool {
    matches!(norm_key(raw).as_str(), "度" | "°")
}

fn try_parse_pair(left_text: &str, right_text: &str, vars: &BTreeMap<String, f64>) -> Option<Query> {
    let (amount, left_unit) = split_amount(left_text)?;
    let right_unit = right_text.trim();
    let mut from = resolve_unit(left_unit)?;
    let mut to = resolve_unit(right_unit)?;
    if !same_kind(&from, &to) {
        if is_bare_degree(left_unit)
            && matches!(to, Target::Unit { category: UnitCategory::Temperature, .. })
        {
            from = Target::Unit { category: UnitCategory::Temperature, id: "c" };
        } else if is_bare_degree(right_unit)
            && matches!(from, Target::Unit { category: UnitCategory::Temperature, .. })
        {
            to = Target::Unit { category: UnitCategory::Temperature, id: "c" };
        }
    }
    if !same_kind(&from, &to) {
        return None;
    }
    let value = try_evaluate(amount, vars)?;
    Some(Query { value, from, to })
}

fn is_word_boundary(text: &str, byte_idx: usize) -> bool {
    let prev = text[..byte_idx].chars().next_back();
    let next = text[byte_idx..].chars().next();
    match (prev, next) {
        (Some(a), Some(b)) => !(a.is_ascii_alphanumeric() && b.is_ascii_alphanumeric()),
        _ => true,
    }
}

pub fn parse_query(input: &str, vars: &BTreeMap<String, f64>) -> Option<Query> {
    let trimmed = input.trim().trim_end_matches(['?', '？']).trim();
    if trimmed.is_empty() {
        return None;
    }
    let lower = trimmed.to_lowercase();
    if lower.len() != trimmed.len() {
        return parse_query_unicode(trimmed, vars);
    }
    let mut hits = Vec::new();
    for &(pat, word_only) in CONNECTORS {
        for (idx, _) in lower.match_indices(pat) {
            let end = idx + pat.len();
            if word_only && (!is_word_boundary(trimmed, idx) || !is_word_boundary(trimmed, end)) {
                continue;
            }
            hits.push((idx, end));
        }
    }
    hits.sort_by_key(|&(start, end)| (start, std::cmp::Reverse(end)));
    for (start, end) in hits {
        if let Some(query) = try_parse_pair(&trimmed[..start], &trimmed[end..], vars) {
            return Some(query);
        }
    }
    None
}

fn parse_query_unicode(trimmed: &str, vars: &BTreeMap<String, f64>) -> Option<Query> {
    let mut hits = Vec::new();
    for (idx, _) in trimmed.char_indices() {
        let rest = &trimmed[idx..];
        for &(pat, word_only) in CONNECTORS {
            let matched = if pat.is_ascii() {
                rest.get(..pat.len())
                    .is_some_and(|head| head.eq_ignore_ascii_case(pat))
            } else {
                rest.starts_with(pat)
            };
            if !matched {
                continue;
            }
            let end = idx + pat.len();
            if word_only && (!is_word_boundary(trimmed, idx) || !is_word_boundary(trimmed, end)) {
                continue;
            }
            hits.push((idx, end));
        }
    }
    hits.sort_by_key(|&(start, end)| (start, std::cmp::Reverse(end)));
    for (start, end) in hits {
        if let Some(query) = try_parse_pair(&trimmed[..start], &trimmed[end..], vars) {
            return Some(query);
        }
    }
    None
}
