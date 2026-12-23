use serde_json::Value;

use super::Fail;

const MAX_PLAN_CHARS: usize = 40;
const PARTS_TOLERANCE: f64 = 0.5;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Parts {
    pub(super) base: f64,
    pub(super) gift: f64,
    pub(super) purchased: f64,
    pub(super) reward: f64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Reading {
    pub(super) remaining: Option<f64>,
    pub(super) total: Option<f64>,
    pub(super) used: Option<f64>,
    pub(super) unlimited: bool,
    pub(super) parts: Option<Parts>,
    pub(super) plan: Option<String>,
}

fn round2(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

fn number(value: &Value) -> Option<f64> {
    let parsed = match value {
        Value::Number(number) => number.as_f64(),
        Value::String(text) => text.trim().parse::<f64>().ok(),
        _ => None,
    };
    parsed.filter(|number| number.is_finite())
}

fn amount(value: &Value) -> Option<f64> {
    number(value).filter(|number| *number >= 0.0)
}

fn business_data(body: &[u8]) -> Result<Value, Fail> {
    let mut document: Value = serde_json::from_slice(body).map_err(|_| Fail::Unrecognized)?;
    match number(&document["code"]) {
        Some(0.0) => {}
        Some(_) => return Err(Fail::Failed),
        None => return Err(Fail::Unrecognized),
    }
    let data = document["data"].take();
    if data.is_object() {
        Ok(data)
    } else {
        Err(Fail::Unrecognized)
    }
}

fn counts_credits(item: &Value) -> bool {
    match &item["CapacityUnit"] {
        Value::Null => true,
        unit => unit.as_str().is_some_and(|unit| unit.trim().is_empty() || unit.trim().eq_ignore_ascii_case("credits")),
    }
}

fn below_zero(item: &Value) -> bool {
    ["CycleRemainCapacity", "CycleTotalCapacity", "CycleUsedCapacity"].iter().any(|key| number(&item[*key]).is_some_and(|number| number < 0.0))
}

fn remaining_of(item: &Value) -> Option<f64> {
    amount(&item["CycleRemainCapacity"]).or_else(|| Some(amount(&item["CycleTotalCapacity"])? - amount(&item["CycleUsedCapacity"])?)).filter(|left| *left >= 0.0)
}

fn parts_of(data: &Value, remaining: f64) -> Option<Parts> {
    let mut parts = Parts::default();
    for group in data["CreditGroups"].as_array()? {
        let left = remaining_of(group).filter(|_| counts_credits(group) && !below_zero(group))?;
        match group["Kind"].as_str()? {
            "plan_base" => parts.base += left,
            "plan_bonus" => parts.gift += left,
            "addon" => parts.purchased += left,
            "benefit" => parts.reward += left,
            _ => return None,
        }
    }
    let sum = parts.base + parts.gift + parts.purchased + parts.reward;
    ((sum - remaining).abs() <= PARTS_TOLERANCE).then(|| Parts {
        base: round2(parts.base),
        gift: round2(parts.gift),
        purchased: round2(parts.purchased),
        reward: round2(parts.reward),
    })
}

fn plan_name(data: &Value) -> Option<String> {
    let name = data["SubscriptionPackageName"].as_str()?.trim();
    (!name.is_empty() && name.chars().count() <= MAX_PLAN_CHARS && !name.chars().any(char::is_control)).then(|| name.to_string())
}

pub(super) fn summary(body: &[u8]) -> Result<Option<Reading>, Fail> {
    let data = business_data(body)?;
    let packages = data["Packages"].as_array().ok_or(Fail::Unrecognized)?;
    if packages.is_empty() {
        return Ok(None);
    }
    if packages.iter().any(|package| !counts_credits(package) || below_zero(package)) {
        return Err(Fail::Unrecognized);
    }
    let remaining = packages.iter().map(remaining_of).sum::<Option<f64>>().ok_or(Fail::Unrecognized)?;
    let total = packages.iter().map(|package| amount(&package["CycleTotalCapacity"])).sum::<Option<f64>>();
    Ok(Some(Reading {
        remaining: Some(round2(remaining)),
        total: total.map(round2),
        used: total.map(|total| round2((total - remaining).max(0.0))),
        unlimited: false,
        parts: parts_of(&data, remaining),
        plan: plan_name(&data),
    }))
}

fn either<'a>(data: &'a Value, names: [&str; 2]) -> &'a Value {
    let first = &data[names[0]];
    if first.is_null() {
        &data[names[1]]
    } else {
        first
    }
}

pub(super) fn enterprise(body: &[u8]) -> Result<Reading, Fail> {
    let data = business_data(body).map_err(|fail| if fail == Fail::Failed { Fail::Unreported } else { fail })?;
    let limit = number(either(&data, ["limitNum", "limit_num"])).ok_or(Fail::Unrecognized)?;
    let used = amount(either(&data, ["credit", "used_num"])).map(round2);
    if limit < 0.0 {
        return Ok(Reading { used, unlimited: true, ..Reading::default() });
    }
    if limit == 0.0 {
        return Err(Fail::Unreported);
    }
    let spent = used.ok_or(Fail::Unrecognized)?;
    Ok(Reading {
        remaining: Some(round2((limit - spent).max(0.0))),
        total: Some(round2(limit)),
        used,
        ..Reading::default()
    })
}
