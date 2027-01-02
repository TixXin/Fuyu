use std::collections::BTreeMap;

use fuyu_plugin::view::{
    Align, Button, EmptyKind, List, Opt, Row, SendWhen, Size, Tone, button, column, empty, input,
    row, row_item, select, text,
};
use fuyu_plugin::{Env, Node};

use crate::currency::{CURRENCIES, RateOrigin, convert_currency, currency_label};
use crate::dates::format_timestamp_short;
use crate::expr::try_evaluate;
use crate::format::{format_amount, format_number, format_plain, is_plain_number, parse_value};
use crate::model::{MAX_VALUE_CHARS, Tab, visible_tabs};
use crate::panels;
use crate::query::{Query, Target, parse_query};
use crate::units::{UnitCategory, convert_all, convert_unit, unit_label};
use crate::{Act, Calculator, KeypadOp, NARROW_WIDTH};

const KEYPAD_BESIDE_WIDTH: u32 = 448;

pub fn digits_of(env: &Env) -> usize {
    match env.setting::<u64>("digits") {
        6 => 6,
        8 => 8,
        12 => 12,
        _ => 10,
    }
}

pub fn nav_sidebar(tabs: &[Tab], active: Tab, env: &Env) -> Node {
    let mut rows = Vec::new();
    for pair in tabs.chunks(2) {
        let mut line = Vec::new();
        for &tab in pair {
            let label = env.t(&tab.nav_key()).to_owned();
            let full = env.t(&tab.text_key()).to_owned();
            let mut item = button(label).on(Act::PickTab(tab));
            item.name = full;
            item = if tab == active { item.primary() } else { item.ghost() };
            line.push(Node::from(item));
        }
        rows.push(Node::from(row(line).gap(Size::Xs)));
    }
    column(rows).gap(Size::Xs).into()
}

pub fn nav_compact(tabs: &[Tab], active: Tab, env: &Env) -> Node {
    let options = tabs.iter().map(|&tab| Opt::new(tab.id(), env.t(&tab.text_key())));
    let picker = select(env.t("page.category"), options)
        .value(active.id())
        .on(Act::SelectTab);
    let mut prev = button("‹").ghost().on(Act::StepTab(-1));
    prev.name = env.t("page.prev").to_owned();
    let mut next = button("›").ghost().on(Act::StepTab(1));
    next.name = env.t("page.next").to_owned();
    row([Node::from(prev), picker.into(), next.into()]).gap(Size::Xs).into()
}

pub fn math_field(
    key: &str,
    label: &str,
    value: &str,
    placeholder: &str,
    math: bool,
    env: &Env,
) -> Node {
    let trimmed = value.trim();
    let computed = if math && !trimmed.is_empty() && !is_plain_number(value) {
        parse_value(value)
    } else {
        None
    };
    let invalid = math && !trimmed.is_empty() && parse_value(value).is_none();
    let mut box_input = input(key, label)
        .value(value)
        .send(SendWhen::Every)
        .on(Act::FieldChanged(key.to_owned()));
    box_input.max_chars = MAX_VALUE_CHARS as u32;
    if !placeholder.is_empty() {
        box_input = box_input.placeholder(placeholder);
    }
    let mut parts = vec![
        Node::from(text(label).dim().size(Size::S)),
        box_input.into(),
    ];
    if let Some(num) = computed {
        parts.push(
            text(format!("= {}", format_number(num, 8)))
                .tone(Tone::Accent)
                .size(Size::S)
                .into(),
        );
    } else if invalid {
        parts.push(text(env.t("page.invalid")).tone(Tone::Danger).size(Size::S).into());
    }
    column(parts).gap(Size::Xs).grow().into()
}

pub fn beside(label: &str, picker: impl Into<Node>) -> Node {
    column([Node::from(text(label).dim().size(Size::S)), picker.into()]).gap(Size::Xs).grow().into()
}

pub fn focused(mut node: Node) -> Node {
    if let Node::Stack(stack) = &mut node {
        for child in &mut stack.children {
            if let Node::Input(input) = child {
                input.autofocus = true;
            }
        }
    }
    node
}

pub fn segmented(field_key: &str, current: &str, options: &[(&str, &str)]) -> Node {
    let items = options.iter().map(|&(val, label)| {
        let btn = button(label).on(Act::SetField(field_key.to_owned(), val.to_owned()));
        Node::from(if val == current { btn.primary() } else { btn.ghost() })
    });
    row(items).wrap().gap(Size::Xs).into()
}

pub fn result_item(
    id: impl Into<String>,
    label: &str,
    value: &str,
    copy_value: Option<String>,
    sub: Option<String>,
    pick: Option<(String, Act)>,
) -> Row {
    let mut item = if label.is_empty() {
        row_item(id, value)
    } else {
        row_item(id, label).trail(text(value).bold())
    };
    if let Some(sub_text) = sub.filter(|s| !s.is_empty()) {
        item = item.meta(text(sub_text).dim().size(Size::S));
    }
    if let Some((pick_name, pick_act)) = pick {
        item = item.trail(Button::icon_only("arrow-up-down", pick_name).on(pick_act));
    }
    if let Some(copy) = copy_value.filter(|c| !c.is_empty()) {
        item = item.on(Act::Copy(copy));
    }
    item
}

fn target_label(target: &Target, env: &Env) -> String {
    match target {
        Target::Currency { code } => (*code).to_owned(),
        Target::Unit { category, id } => unit_label(*category, id, env),
    }
}

pub fn convert_query(query: &Query, rates: &BTreeMap<String, f64>) -> Option<f64> {
    match (&query.from, &query.to) {
        (Target::Currency { code: from }, Target::Currency { code: to }) => {
            convert_currency(rates, query.value, from, to)
        }
        (
            Target::Unit { category: cat_a, id: from },
            Target::Unit { category: cat_b, id: to },
        ) if cat_a == cat_b => convert_unit(*cat_a, query.value, from, to),
        _ => None,
    }
}

type Key = (&'static str, Option<&'static str>, Option<KeypadOp>, Option<&'static str>);

fn keypad_node(env: &Env) -> Node {
    let keys: &[Key] = &[
        ("C", None, Some(KeypadOp::Clear), Some("calc.clearInput")),
        ("(", Some("("), None, None),
        (")", Some(")"), None, None),
        ("%", Some("%"), None, None),
        ("⌫", None, Some(KeypadOp::Backspace), Some("calc.backspace")),
        ("7", Some("7"), None, None),
        ("8", Some("8"), None, None),
        ("9", Some("9"), None, None),
        ("÷", Some("÷"), None, None),
        ("√", Some("√("), None, Some("calc.sqrtKey")),
        ("4", Some("4"), None, None),
        ("5", Some("5"), None, None),
        ("6", Some("6"), None, None),
        ("×", Some("×"), None, None),
        ("xʸ", Some("^"), None, Some("calc.powerKey")),
        ("1", Some("1"), None, None),
        ("2", Some("2"), None, None),
        ("3", Some("3"), None, None),
        ("−", Some("-"), None, None),
        ("ans", Some("ans"), None, None),
        ("0", Some("0"), None, None),
        (".", Some("."), None, None),
        ("±", None, Some(KeypadOp::Negate), Some("calc.negate")),
        ("+", Some("+"), None, None),
        ("=", None, Some(KeypadOp::Equals), Some("calc.equals")),
    ];
    let mut rows = Vec::new();
    for line in keys.chunks(5) {
        let btns = line.iter().map(|&(label, ins, op, name_key)| {
            let mut btn = match (ins, op) {
                (Some(piece), _) => button(label).on(Act::KeypadInsert(piece.to_owned())),
                (_, Some(action)) => button(label).on(Act::KeypadAction(action)),
                _ => button(label),
            };
            if label == "=" {
                btn = btn.primary();
            }
            if let Some(key) = name_key {
                btn.name = env.t(key).to_owned();
            }
            Node::from(column([Node::from(btn)]).grow())
        });
        rows.push(Node::from(row(btns).gap(Size::Xs)));
    }
    column(rows).gap(Size::Xs).grow().into()
}

fn calc_panel(state: &Calculator, narrow: bool, env: &Env) -> Node {
    let expr = state.field("calc.expr", "");
    let digits = digits_of(env);
    let vars = state.ans_vars();
    let trimmed = expr.trim();
    let query = if trimmed.is_empty() { None } else { parse_query(trimmed, &vars) };
    let converted = query.as_ref().and_then(|q| convert_query(q, &state.rates.rates));
    let evaluated = if query.is_none() && !trimmed.is_empty() {
        try_evaluate(trimmed, &vars)
    } else {
        None
    };

    let mut expr_input = input("calc.expr", env.t("tabs.calc"))
        .value(expr)
        .placeholder(env.t("calc.placeholder"))
        .send(SendWhen::Every)
        .autofocus()
        .on(Act::FieldChanged("calc.expr".to_owned()))
        .submit(Act::CalcSubmit);
    expr_input.history = true;
    expr_input.max_chars = MAX_VALUE_CHARS as u32;
    if !expr.is_empty() {
        expr_input = expr_input.after(
            Button::icon_only("x", env.t("calc.clearInput")).on(Act::KeypadAction(KeypadOp::Clear)),
        );
    }

    let mut left_parts: Vec<Node> = vec![expr_input.into()];

    if let (Some(q), Some(conv)) = (&query, converted) {
        let is_fx = matches!(q.to, Target::Currency { .. });
        let amount = if is_fx { format_amount(conv) } else { format_number(conv, digits) };
        let copy = if is_fx {
            format_amount(conv).replace(',', "")
        } else {
            format_plain(conv, digits)
        };
        let sub = match q.to {
            Target::Currency { code } => Some(currency_label(code, env)),
            Target::Unit { .. } => None,
        };
        let label = format!("{} {} =", format_number(q.value, digits), target_label(&q.from, env));
        let shown = format!("{amount} {}", target_label(&q.to, env));
        let list = List::of(
            "calc.answer",
            [result_item("ans", &label, &shown, Some(copy), sub, None)],
        );
        left_parts.push(list.into());
    } else if query.is_some() {
        if state.screen.fetching_rates {
            left_parts.push(
                empty(env.t("currency.loading")).kind(EmptyKind::Loading).into(),
            );
        } else if state.screen.rates_error.is_some() {
            left_parts.push(text(env.t("currency.failed")).tone(Tone::Danger).into());
        } else {
            left_parts.push(text(env.t("currency.never")).dim().into());
        }
    } else if !trimmed.is_empty() {
        match evaluated {
            Some(val) => {
                let shown = format_number(val, digits);
                let copy = if val.is_finite() { Some(format_plain(val, digits)) } else { None };
                let list = List::of(
                    "calc.answer",
                    [result_item("ans", "=", &shown, copy, None, None)],
                );
                left_parts.push(list.into());
            }
            None => left_parts.push(text(env.t("calc.error")).tone(Tone::Danger).into()),
        }
    } else if state.history.is_empty() {
        left_parts.push(
            empty(env.t("calc.empty"))
                .icon("calculator")
                .hint(env.t("calc.hint"))
                .into(),
        );
    }

    if !state.history.is_empty() {
        let mut up = Button::icon_only("chevron-up", env.t("calc.prevHistory"))
            .on(Act::BrowseHistory(1));
        up.disabled = state.screen.history_cursor == Some(state.history.len() - 1);
        let mut down = Button::icon_only("chevron-down", env.t("calc.nextHistory"))
            .on(Act::BrowseHistory(-1));
        down.disabled = state.screen.history_cursor.is_none();
        let head = row([
            Node::from(text(env.t("calc.history")).dim().size(Size::S).grow()),
            up.into(),
            down.into(),
            button(env.t("calc.clear")).ghost().on(Act::ClearHistory).into(),
        ])
        .align(Align::Center)
        .gap(Size::Xs);
        left_parts.push(head.into());
        let rows = state.history.iter().enumerate().map(|(idx, entry)| {
            row_item(format!("hist:{idx}"), entry.as_str()).on(Act::PickHistory(entry.clone()))
        });
        left_parts.push(List::of("calc.history", rows).name(env.t("calc.history")).into());
    }
    if !trimmed.is_empty() || !state.history.is_empty() {
        left_parts.push(text(env.t("calc.hint")).dim().size(Size::S).into());
    }

    let left = column(left_parts).gap(Size::S).grow();
    if env.setting::<bool>("keypad") {
        if narrow {
            column([left.into(), keypad_node(env)]).gap(Size::S).into()
        } else {
            let mut split = row([left.into(), keypad_node(env)]).gap(Size::M).align(Align::Start);
            split.narrow = KEYPAD_BESIDE_WIDTH;
            split.into()
        }
    } else {
        left.into()
    }
}

fn unit_panel(state: &Calculator, category: UnitCategory, narrow: bool, env: &Env) -> Node {
    let field_key = format!("{}.value", category.id());
    let raw = state.field(&field_key, "1");
    let from = state.unit_of(category);
    let digits = digits_of(env);
    let options = category
        .units()
        .iter()
        .map(|u| Opt::new(u.id, unit_label(category, u.id, env)));
    let unit_picker = select(env.t("page.unit"), options)
        .value(from)
        .on(Act::SetUnit(category));
    let val_field = focused(math_field(&field_key, env.t("page.value"), raw, "", true, env));
    let inputs = if narrow {
        column([val_field, unit_picker.into()]).gap(Size::Xs)
    } else {
        let mut r = row([val_field, beside(env.t("page.unit"), unit_picker)]).gap(Size::S);
        r.narrow = NARROW_WIDTH;
        r
    };
    let mut parts: Vec<Node> = vec![inputs.into()];
    if raw.trim().is_empty() {
        parts.push(empty(env.t("page.emptyValue")).icon("calculator").into());
    } else if let Some(val) = parse_value(raw) {
        let rows = convert_all(category, val, from).into_iter().map(|(id, num)| {
            let label = unit_label(category, id, env);
            let shown = format_number(num, digits);
            let plain = format_plain(num, digits);
            let pick_name = format!("{} · {label}", env.t("page.useAsBase"));
            let pick_act = Act::UseUnit {
                category,
                unit: id.to_owned(),
                value: plain.clone(),
            };
            result_item(id, &label, &shown, Some(plain), None, Some((pick_name, pick_act)))
        });
        parts.push(List::of(format!("units:{}", category.id()), rows).into());
    }
    column(parts).gap(Size::S).into()
}

fn currency_panel(state: &Calculator, narrow: bool, env: &Env) -> Node {
    let raw = state.field("currency.value", "100");
    let from = state.currency_from();
    let options = CURRENCIES
        .iter()
        .map(|&code| Opt::new(code, format!("{code} {}", currency_label(code, env))));
    let picker = select(env.t("currency.from"), options)
        .value(from)
        .on(Act::SelectCurrencyFrom);
    let val_field = focused(math_field("currency.value", env.t("page.value"), raw, "100", true, env));
    let inputs = if narrow {
        column([val_field, picker.into()]).gap(Size::Xs)
    } else {
        let mut r = row([val_field, beside(env.t("currency.from"), picker)]).gap(Size::S);
        r.narrow = NARROW_WIDTH;
        r
    };

    let offset_ms = i64::try_from(env.local_ms()).unwrap_or(0)
        .saturating_sub(i64::try_from(env.now_ms()).unwrap_or(0));
    let updated_str = state
        .rates
        .updated_at
        .map(|ts| format_timestamp_short(ts, offset_ms));

    let status_node: Node = if state.screen.fetching_rates {
        text(env.t("currency.loading")).dim().size(Size::S).grow().into()
    } else if state.screen.rates_error.is_some() {
        let msg = match &updated_str {
            Some(time) => env.tf("currency.failedWithOld", &[("time", time)]),
            None => env.t("currency.failed").to_owned(),
        };
        text(msg).tone(Tone::Danger).size(Size::S).grow().into()
    } else if let Some(time) = &updated_str {
        text(env.tf("currency.updated", &[("time", time)]))
            .dim()
            .size(Size::S)
            .grow()
            .into()
    } else {
        text(env.t("currency.never")).dim().size(Size::S).grow().into()
    };

    let refresh_btn = button(env.t("currency.refresh"))
        .icon("refresh-cw")
        .ghost()
        .busy(state.screen.fetching_rates)
        .disabled(state.screen.fetching_rates)
        .on(Act::RefreshRates);
    let status_bar = row([status_node, refresh_btn.into()])
        .align(Align::Center)
        .gap(Size::S);

    let mut parts: Vec<Node> = vec![inputs.into(), status_bar.into()];

    if raw.trim().is_empty() {
        parts.push(empty(env.t("page.emptyValue")).icon("coins").into());
    } else if let Some(val) = parse_value(raw) {
        if state.rates.rates.is_empty() && !state.screen.fetching_rates && state.screen.rates_error.is_none() {
            parts.push(
                empty(env.t("currency.never"))
                    .icon("coins")
                    .hint(env.t("currency.neverHint"))
                    .action(button(env.t("currency.refresh")).on(Act::RefreshRates))
                    .into(),
            );
        }
        let rows = CURRENCIES.iter().filter(|&&code| code != from).map(|&code| {
            let label = format!("{code} {}", currency_label(code, env));
            let result = convert_currency(&state.rates.rates, val, from, code);
            let unit = convert_currency(&state.rates.rates, 1.0, from, code);
            let shown = result.map_or_else(|| "—".to_owned(), format_amount);
            let copy = result.map(|r| format_amount(r).replace(',', ""));
            let sub = unit.map(|u| format!("1 {from} = {}", format_number(u, 5)));
            let pick = copy.as_ref().map(|plain| {
                (
                    format!("{} · {label}", env.t("page.useAsBase")),
                    Act::UseCurrency { code: code.to_owned(), value: plain.clone() },
                )
            });
            result_item(code, &label, &shown, copy, sub, pick)
        });
        parts.push(List::of("currency.list", rows).into());
    }

    let source_key = match state.rates.origin {
        RateOrigin::Fallback if !state.rates.rates.is_empty() => "currency.sourceFallback",
        _ => "currency.source",
    };
    parts.push(text(env.t(source_key)).dim().size(Size::S).into());
    column(parts).gap(Size::S).into()
}

pub fn render(state: &Calculator, env: &Env) -> Node {
    let hidden: Vec<String> = env.setting("hidden");
    let tabs = visible_tabs(&hidden);
    let active = state.current_tab(env);
    let narrow = env.frame().width > 0 && env.frame().width < NARROW_WIDTH;

    let panel = if let Some(unit_cat) = UnitCategory::from_tab(active) {
        unit_panel(state, unit_cat, narrow, env)
    } else {
        match active {
            Tab::Calc => calc_panel(state, narrow, env),
            Tab::Currency => currency_panel(state, narrow, env),
            Tab::Date => panels::date_panel(state, narrow, env),
            Tab::Tax => panels::tax_panel(state, narrow, env),
            Tab::Loan => panels::loan_panel(state, narrow, env),
            Tab::Upper => panels::upper_panel(state, env),
            Tab::Radix => panels::radix_panel(state, narrow, env),
            Tab::Kinship => panels::kinship_panel(state, env),
            Tab::Bmi => panels::bmi_panel(state, narrow, env),
            _ => calc_panel(state, narrow, env),
        }
    };

    let mut body_parts = vec![Node::from(text(env.t(&active.text_key())).bold()), panel];
    if let Some(copied) = &state.screen.copied {
        body_parts.push(
            text(env.tf("page.copied", &[("value", copied)]))
                .tone(Tone::Good)
                .size(Size::S)
                .into(),
        );
    }
    let body = column(body_parts).gap(Size::S).grow();

    if narrow {
        column([nav_compact(&tabs, active, env), body.into()])
            .gap(Size::S)
            .into()
    } else {
        let mut layout = row([nav_sidebar(&tabs, active, env), body.into()]).gap(Size::M).align(Align::Start);
        layout.narrow = NARROW_WIDTH;
        layout.into()
    }
}
