use fuyu_plugin::view::{
    List, Opt, SendWhen, Size, Tone, badge, button, column, empty, input, metric, row, select,
    text,
};
use fuyu_plugin::{Env, Node};

use crate::bmi::{BmiLevel, BmiStandard, bmi_level, bmi_of, healthy_range};
use crate::chinese::{to_chinese_digits, to_chinese_lower, to_chinese_upper, to_rmb_upper};
use crate::dates::{
    MAX_ADD_AMOUNT, add_days, add_months, add_workdays, date_span, format_date, parse_date,
    today_text, weekday_key, weekday_of,
};
use crate::format::{
    format_money, format_number, format_plain, is_plain_number, parse_value,
};
use crate::kinship::{
    ATOMS, Gender, can_append, describe_chain, parse_chain, reverse_chain, solve,
};
use crate::loan::{
    DEFAULT_COMMERCIAL_RATE, DEFAULT_FUND_RATE, LoanPart, LoanResult, RepayMethod, combined_loan,
};
use crate::lunar::{age_of, lunar_of};
use crate::model::MAX_VALUE_CHARS;
use crate::page::{beside, focused, math_field, result_item, segmented};
use crate::radix::{COMMON_BASES, format_in_base, group_digits, parse_in_base};
use crate::tax::{
    BonusMode, SalaryInput, estimate_insurance, normalize_insurance_percent, salary_tax,
};
use crate::{Act, Calculator, NARROW_WIDTH};

fn date_input_row(key: &str, label: &str, value: &str, today_name: Option<&str>, focus: bool, env: &Env) -> Node {
    let mut box_input = input(key, label)
        .value(value)
        .placeholder("YYYY-MM-DD")
        .send(SendWhen::Every)
        .on(Act::FieldChanged(key.to_owned()));
    box_input.autofocus = focus;
    box_input.max_chars = MAX_VALUE_CHARS as u32;
    let control: Node = match today_name {
        Some(btn_name) => {
            let mut today_btn = button(env.t("date.today"))
                .ghost()
                .on(Act::SetToday(key.to_owned()));
            today_btn.name = btn_name.to_owned();
            row([Node::from(box_input), today_btn.into()]).gap(Size::Xs).into()
        }
        None => box_input.into(),
    };
    let mut parts = vec![Node::from(text(label).dim().size(Size::S)), control];
    if !value.trim().is_empty() && parse_date(value).is_none() {
        parts.push(text(env.t("page.invalid")).tone(Tone::Danger).size(Size::S).into());
    }
    column(parts).gap(Size::Xs).into()
}

fn first_field(key: &str, label: &str, value: &str, env: &Env) -> Node {
    amount_field(key, label, value, true, env)
}

fn amount_field(key: &str, label: &str, value: &str, focus: bool, env: &Env) -> Node {
    let field = math_field(key, label, value, "", true, env);
    if focus { focused(field) } else { field }
}

fn split_two(left: Node, right: Node, narrow: bool) -> Node {
    if narrow {
        column([left, right]).gap(Size::S).into()
    } else {
        let mut r = row([left, right]).gap(Size::M);
        r.narrow = NARROW_WIDTH;
        r.into()
    }
}

pub fn date_panel(state: &Calculator, narrow: bool, env: &Env) -> Node {
    let mode = match state.field("date.mode", "span") {
        "add" => "add",
        "age" => "age",
        _ => "span",
    };
    let switcher = segmented(
        "date.mode",
        mode,
        &[
            ("span", env.t("date.span")),
            ("add", env.t("date.add")),
            ("age", env.t("date.age")),
        ],
    );
    let today = today_text(env.local_ms());
    let content = match mode {
        "add" => {
            let base = state.field("date.base", &today);
            let amount_raw = state.field("date.amount", "100");
            let step = match state.field("date.step", "days") {
                "workdays" => "workdays",
                "months" => "months",
                _ => "days",
            };
            let steps = [
                Opt::new("days", env.t("date.days")),
                Opt::new("workdays", env.t("date.workdays")),
                Opt::new("months", env.t("date.months")),
            ];
            let step_select = select(env.t("page.unit"), steps)
                .value(step)
                .on(Act::SelectField("date.step".to_owned()));
            let left = column([
                date_input_row("date.base", env.t("date.base"), base, Some(env.t("date.todayBase")), true, env),
                math_field("date.amount", env.t("date.amount"), amount_raw, "", true, env),
                step_select.into(),
            ])
            .gap(Size::Xs)
            .grow();
            let base_ms = parse_date(base);
            let amount_val = parse_value(amount_raw);
            let computed = match (base_ms, amount_val) {
                (Some(at), Some(amt)) if amt.abs() <= MAX_ADD_AMOUNT => {
                    let whole = amt.trunc() as i64;
                    Some(match step {
                        "workdays" => add_workdays(at, whole),
                        "months" => add_months(at, whole),
                        _ => add_days(at, whole),
                    })
                }
                _ => None,
            };
            let right: Node = if amount_raw.trim().is_empty() || base.trim().is_empty() {
                empty(env.t("page.emptyValue")).icon("calendar").into()
            } else if let Some(res_ms) = computed {
                let shown = format_date(res_ms);
                let wd = env.t(weekday_key(weekday_of(res_ms))).to_owned();
                List::of(
                    "date.add",
                    [result_item("result", env.t("date.result"), &shown, Some(shown.clone()), Some(wd), None)],
                )
                .into()
            } else {
                text(env.t("page.invalid")).tone(Tone::Danger).into()
            };
            split_two(left.into(), column([right]).grow().into(), narrow)
        }
        "age" => {
            let birth = state.field("date.birth", "2000-01-01");
            let birth_ms = parse_date(birth);
            let today_ms = parse_date(&today);
            let mut left_items = vec![date_input_row("date.birth", env.t("date.birthday"), birth, None, true, env)];
            if let Some(lunar) = birth_ms.and_then(lunar_of) {
                let lunar_str = env.tf(
                    "date.lunarValue",
                    &[("year", &lunar.year_name), ("month", &lunar.month), ("day", &lunar.day)],
                );
                left_items.push(
                    List::of(
                        "date.lunar",
                        [result_item("lunar", env.t("date.lunar"), &lunar_str, Some(lunar_str.clone()), None, None)],
                    )
                    .into(),
                );
            }
            let left = column(left_items).gap(Size::Xs).grow();
            let right: Node = if birth.trim().is_empty() {
                empty(env.t("page.emptyValue")).icon("calendar").into()
            } else if let (Some(b_ms), Some(t_ms)) = (birth_ms, today_ms) {
                if let Some(age) = age_of(b_ms, t_ms) {
                    let years_str = env.tf("date.yearsValue", &[("n", &age.years)]);
                    let nom_str = env.tf("date.yearsValue", &[("n", &age.nominal)]);
                    let zodiac_str = env.t(&format!("date.z{}", age.zodiac)).to_owned();
                    let sign_str = env.t(&format!("date.s{}", age.sign)).to_owned();
                    let lived_str = format_number(age.days_lived as f64, 15);
                    let next_str = format_date(age.next_birthday);
                    let wd = env.t(weekday_key(weekday_of(age.next_birthday)));
                    let in_str = if age.days_to_birthday == 0 {
                        env.t("date.inToday").to_owned()
                    } else {
                        env.tf("date.inDays", &[("n", &age.days_to_birthday)])
                    };
                    let rows = [
                        result_item("years", env.t("date.years"), &years_str, Some(age.years.to_string()), None, None),
                        result_item("nominal", env.t("date.nominal"), &nom_str, Some(age.nominal.to_string()), None, None),
                        result_item("zodiac", env.t("date.zodiac"), &zodiac_str, Some(zodiac_str.clone()), None, None),
                        result_item("sign", env.t("date.sign"), &sign_str, Some(sign_str.clone()), None, None),
                        result_item("lived", env.t("date.lived"), &lived_str, Some(age.days_lived.to_string()), None, None),
                        result_item(
                            "next",
                            env.t("date.nextBirthday"),
                            &next_str,
                            Some(next_str.clone()),
                            Some(format!("{wd} · {in_str}")),
                            None,
                        ),
                    ];
                    List::of("date.age", rows).into()
                } else {
                    text(env.t("date.future")).tone(Tone::Danger).into()
                }
            } else {
                text(env.t("page.invalid")).tone(Tone::Danger).into()
            };
            split_two(left.into(), column([right]).grow().into(), narrow)
        }
        _ => {
            let from = state.field("date.from", &today);
            let to = state.field("date.to", &today);
            let left = column([
                date_input_row("date.from", env.t("date.from"), from, Some(env.t("date.todayFrom")), true, env),
                date_input_row("date.to", env.t("date.to"), to, Some(env.t("date.todayTo")), false, env),
            ])
            .gap(Size::Xs)
            .grow();
            let right: Node = if from.trim().is_empty() || to.trim().is_empty() {
                empty(env.t("page.emptyValue")).icon("calendar").into()
            } else if let (Some(a), Some(b)) = (parse_date(from), parse_date(to)) {
                let span = date_span(a, b);
                let days_str = format_number(span.days as f64, 15);
                let weeks_str = env.tf("date.weeks", &[("w", &span.weeks), ("d", &span.rest_days)]);
                let ymd_str = env.tf(
                    "date.ymd",
                    &[("y", &span.years), ("m", &span.months), ("d", &span.month_days)],
                );
                let wd_str = format_number(span.workdays as f64, 15);
                let rows = [
                    result_item("days", env.t("date.totalDays"), &days_str, Some(span.days.to_string()), None, None),
                    result_item("weeks", "", &weeks_str, Some(weeks_str.clone()), None, None),
                    result_item("ymd", "", &ymd_str, Some(ymd_str.clone()), None, None),
                    result_item(
                        "workdays",
                        env.t("date.workdayCount"),
                        &wd_str,
                        Some(span.workdays.to_string()),
                        None,
                        None,
                    ),
                ];
                List::of("date.span", rows).into()
            } else {
                text(env.t("page.invalid")).tone(Tone::Danger).into()
            };
            split_two(left.into(), column([right]).grow().into(), narrow)
        }
    };
    let mut parts = vec![switcher, content];
    if mode != "age" {
        parts.push(text(env.t("date.note")).dim().size(Size::S).into());
    }
    column(parts).gap(Size::S).into()
}

pub fn tax_panel(state: &Calculator, narrow: bool, env: &Env) -> Node {
    let salary_raw = state.field("tax.salary", "20000");
    let insurance_raw = state.field("tax.insurance", "");
    let special_raw = state.field("tax.special", "0");
    let bonus_raw = state.field("tax.bonus", "0");
    let salary = parse_value(salary_raw);
    let rate = normalize_insurance_percent(env.setting::<f64>("insuranceRate"));
    let estimate = salary.map_or(0.0, |s| estimate_insurance(s, rate));
    let hint = env.tf(
        "tax.insuranceHint",
        &[("v", &format_money(estimate)), ("rate", &format_number(rate, 4))],
    );
    let insurance = if insurance_raw.trim().is_empty() {
        Some(estimate)
    } else {
        parse_value(insurance_raw)
    };
    let special = if special_raw.trim().is_empty() { Some(0.0) } else { parse_value(special_raw) };
    let bonus = if bonus_raw.trim().is_empty() { Some(0.0) } else { parse_value(bonus_raw) };

    let left = column([
        first_field("tax.salary", env.t("tax.salary"), salary_raw, env),
        math_field("tax.insurance", env.t("tax.insurance"), insurance_raw, &hint, true, env),
        math_field("tax.special", env.t("tax.special"), special_raw, "", true, env),
        math_field("tax.bonus", env.t("tax.bonus"), bonus_raw, "", true, env),
    ])
    .gap(Size::Xs)
    .grow();

    let result = match (salary, insurance, special, bonus) {
        (Some(s), Some(ins), Some(sp), Some(b)) => Some(salary_tax(SalaryInput {
            salary: s,
            insurance: ins,
            special: sp,
            bonus: b,
        })),
        _ => None,
    };

    let money = |v: f64| format!("¥{}", format_money(v));
    let plain_money = |v: f64| format_money(v).replace(',', "");
    let right: Node = if salary_raw.trim().is_empty() {
        empty(env.t("page.emptyValue")).icon("calculator").into()
    } else if let Some(res) = &result {
        let mut rows = vec![
            result_item("netMonth", env.t("tax.netMonth"), &money(res.average_net), Some(plain_money(res.average_net)), None, None),
            result_item("m1", env.t("tax.firstMonth"), &money(res.months[0].tax), Some(plain_money(res.months[0].tax)), None, None),
            result_item("m12", env.t("tax.lastMonth"), &money(res.months[11].tax), Some(plain_money(res.months[11].tax)), None, None),
            result_item("salaryTax", env.t("tax.salaryTax"), &money(res.salary_tax), Some(plain_money(res.salary_tax)), None, None),
        ];
        if bonus.is_some_and(|b| b > 0.0) {
            let best_tax = res.bonus_separate_tax.min(res.bonus_merged_tax);
            let mode_text = match res.bonus_best {
                BonusMode::Separate => env.t("tax.separate"),
                BonusMode::Merged => env.t("tax.merged"),
            };
            rows.push(result_item(
                "bonusTax",
                env.t("tax.bonusTax"),
                &money(best_tax),
                Some(plain_money(best_tax)),
                Some(mode_text.to_owned()),
                None,
            ));
        }
        rows.push(result_item("total", env.t("tax.total"), &money(res.total_tax), Some(plain_money(res.total_tax)), None, None));
        rows.push(result_item("netYear", env.t("tax.netYear"), &money(res.annual_net), Some(plain_money(res.annual_net)), None, None));
        List::of("tax.summary", rows).into()
    } else {
        text(env.t("page.invalid")).tone(Tone::Danger).into()
    };

    let mut parts = vec![split_two(left.into(), column([right]).grow().into(), narrow)];
    if let Some(res) = &result {
        let month_rows = res.months.iter().map(|m| {
            let label = env.tf("tax.monthN", &[("m", &m.month)]);
            let val = format!("¥{}", format_money(m.tax));
            result_item(format!("month:{}", m.month), &label, &val, Some(plain_money(m.tax)), None, None)
        });
        let section = column([Node::from(
            List::of("tax.months", month_rows).name(env.t("tax.months")),
        )])
        .title(env.t("tax.months"))
        .foldable("tax.months.fold", true);
        parts.push(section.into());
    }
    parts.push(text(env.t("tax.note")).dim().size(Size::S).into());
    column(parts).gap(Size::S).into()
}

fn loan_column(prefix: &str, title: &str, res: LoanResult, principal: bool, env: &Env) -> Node {
    let money = |v: f64| format!("¥{}", format_money(v));
    let plain = |v: f64| format_money(v).replace(',', "");
    let first_label = if principal { env.t("loan.first") } else { env.t("loan.monthly") };
    let sub = principal.then(|| env.tf("loan.drop", &[("v", &format_money(res.monthly_drop))]));
    let rows = [
        result_item(
            format!("{prefix}:first"),
            first_label,
            &money(res.first_payment),
            Some(plain(res.first_payment)),
            sub,
            None,
        ),
        result_item(
            format!("{prefix}:interest"),
            env.t("loan.interest"),
            &money(res.total_interest),
            Some(plain(res.total_interest)),
            None,
            None,
        ),
        result_item(
            format!("{prefix}:total"),
            env.t("loan.total"),
            &money(res.total_payment),
            Some(plain(res.total_payment)),
            None,
            None,
        ),
    ];
    column([
        Node::from(text(title).bold().size(Size::S)),
        List::of(format!("loan.{prefix}"), rows).into(),
    ])
    .gap(Size::Xs)
    .grow()
    .into()
}

pub fn loan_panel(state: &Calculator, narrow: bool, env: &Env) -> Node {
    let kind = match state.field("loan.kind", "commercial") {
        "fund" => "fund",
        "combo" => "combo",
        _ => "commercial",
    };
    let switcher = segmented(
        "loan.kind",
        kind,
        &[
            ("commercial", env.t("loan.commercial")),
            ("fund", env.t("loan.fund")),
            ("combo", env.t("loan.combo")),
        ],
    );
    let comm_raw = state.field("loan.commercial", "100");
    let fund_raw = state.field("loan.fund", "60");
    let default_comm = DEFAULT_COMMERCIAL_RATE.to_string();
    let default_fund = DEFAULT_FUND_RATE.to_string();
    let comm_rate_raw = state.field("loan.commercialRate", &default_comm);
    let fund_rate_raw = state.field("loan.fundRate", &default_fund);
    let years_raw = state.field("loan.years", "30");

    let mut input_nodes = Vec::new();
    let mut parts_data = Vec::new();
    let mut parts_ok = true;

    let parse_part = |amt_text: &str, rate_text: &str| -> Option<LoanPart> {
        let amt = parse_value(amt_text)?;
        let rate = parse_value(rate_text)?;
        (amt >= 0.0 && rate >= 0.0).then_some(LoanPart { amount: amt * 10_000.0, rate })
    };

    if kind != "fund" {
        input_nodes.push(split_two(
            first_field("loan.commercial", env.t("loan.commercialAmount"), comm_raw, env),
            math_field("loan.commercialRate", env.t("loan.commercialRate"), comm_rate_raw, "", true, env),
            narrow,
        ));
        match parse_part(comm_raw, comm_rate_raw) {
            Some(p) => parts_data.push(p),
            None => parts_ok = false,
        }
    }
    if kind != "commercial" {
        input_nodes.push(split_two(
            amount_field("loan.fund", env.t("loan.fundAmount"), fund_raw, kind == "fund", env),
            math_field("loan.fundRate", env.t("loan.fundRate"), fund_rate_raw, "", true, env),
            narrow,
        ));
        match parse_part(fund_raw, fund_rate_raw) {
            Some(p) => parts_data.push(p),
            None => parts_ok = false,
        }
    }
    input_nodes.push(math_field("loan.years", env.t("loan.years"), years_raw, "", true, env));

    let years = parse_value(years_raw).filter(|&y| y > 0.0 && y <= 50.0);
    let results: Node = if years_raw.trim().is_empty() {
        empty(env.t("page.emptyValue")).icon("calculator").into()
    } else if let (true, Some(yrs)) = (parts_ok, years) {
        let ann = combined_loan(&parts_data, yrs, RepayMethod::Annuity);
        let prin = combined_loan(&parts_data, yrs, RepayMethod::Principal);
        split_two(
            loan_column("annuity", env.t("loan.annuity"), ann, false, env),
            loan_column("principal", env.t("loan.principal"), prin, true, env),
            narrow,
        )
    } else {
        text(env.t("page.invalid")).tone(Tone::Danger).into()
    };

    column([switcher, column(input_nodes).gap(Size::Xs).into(), results])
        .gap(Size::S)
        .into()
}

pub fn upper_panel(state: &Calculator, env: &Env) -> Node {
    let raw = state.field("upper.value", "12345.67");
    let trimmed = raw.trim();
    let computed = if !trimmed.is_empty() && !is_plain_number(raw) {
        parse_value(raw)
    } else {
        None
    };
    let source = computed.map_or_else(|| raw.to_owned(), |v| format_plain(v, 15));
    let field = first_field("upper.value", env.t("page.value"), raw, env);
    let body: Node = if trimmed.is_empty() {
        empty(env.t("page.emptyValue")).icon("calculator").into()
    } else if let (Some(rmb), Some(up), Some(low), Some(dig)) = (
        to_rmb_upper(&source),
        to_chinese_upper(&source),
        to_chinese_lower(&source),
        to_chinese_digits(&source),
    ) {
        let rows = [
            result_item("rmb", env.t("upper.rmb"), &rmb, Some(rmb.clone()), None, None),
            result_item("upper", env.t("upper.upperNum"), &up, Some(up.clone()), None, None),
            result_item("lower", env.t("upper.lowerNum"), &low, Some(low.clone()), None, None),
            result_item("digits", env.t("upper.digits"), &dig, Some(dig.clone()), None, None),
        ];
        List::of("upper.list", rows).into()
    } else {
        text(env.t("page.invalid")).tone(Tone::Danger).into()
    };
    column([field, body, text(env.t("upper.hint")).dim().size(Size::S).into()])
        .gap(Size::S)
        .into()
}

fn base_label(base: u32, env: &Env) -> String {
    match base {
        2 => env.t("radix.b2").to_owned(),
        8 => env.t("radix.b8").to_owned(),
        10 => env.t("radix.b10").to_owned(),
        16 => env.t("radix.b16").to_owned(),
        n => env.tf("radix.baseN", &[("n", &n)]),
    }
}

pub fn radix_panel(state: &Calculator, narrow: bool, env: &Env) -> Node {
    let raw = state.field("radix.value", "255");
    let base = state
        .field("radix.base", "10")
        .parse::<u32>()
        .ok()
        .filter(|b| (2..=36).contains(b))
        .unwrap_or(10);
    let custom = state
        .field("radix.custom", "36")
        .parse::<u32>()
        .ok()
        .filter(|b| (2..=36).contains(b))
        .unwrap_or(36);
    let make_opts = || (2..=36).map(|n| Opt::new(n.to_string(), base_label(n, env)));
    let base_picker = select(env.t("radix.base"), make_opts())
        .value(base.to_string())
        .on(Act::SelectField("radix.base".to_owned()));
    let custom_picker = select(env.t("radix.custom"), make_opts())
        .value(custom.to_string())
        .on(Act::SelectField("radix.custom".to_owned()));
    let val_field = focused(math_field("radix.value", env.t("page.value"), raw, "", false, env));
    let controls = if narrow {
        column([val_field, base_picker.into(), custom_picker.into()]).gap(Size::Xs)
    } else {
        let mut r = row([val_field, beside(env.t("radix.base"), base_picker), beside(env.t("radix.custom"), custom_picker)]).gap(Size::S);
        r.narrow = NARROW_WIDTH;
        r
    };
    let parsed = parse_in_base(raw, base);
    let body: Node = if raw.trim().is_empty() {
        empty(env.t("page.emptyValue")).icon("calculator").into()
    } else if let Some(val) = parsed {
        let mut targets: Vec<u32> = COMMON_BASES.to_vec();
        if !targets.contains(&custom) {
            targets.push(custom);
        }
        let rows = targets.into_iter().map(|target| {
            let plain = format_in_base(&val, target);
            let grouped = group_digits(&plain, target);
            let label = base_label(target, env);
            result_item(format!("b{target}"), &label, &grouped, Some(plain), None, None)
        });
        List::of("radix.list", rows).into()
    } else {
        text(env.t("page.invalid")).tone(Tone::Danger).into()
    };
    column([controls.into(), body]).gap(Size::S).into()
}

pub fn kinship_panel(state: &Calculator, env: &Env) -> Node {
    let is_zh = env.locale().starts_with("zh");
    let me = Gender::from_id(state.field("kinship.self", "male"));
    let chain = parse_chain(state.field("kinship.chain", "f-m"));
    let gender_row = row([
        Node::from(text(env.t("kinship.iAm")).dim().size(Size::S)),
        button(env.t("kinship.male"))
            .on(Act::KinshipGender(Gender::Male))
            .style_if(me == Gender::Male),
        button(env.t("kinship.female"))
            .on(Act::KinshipGender(Gender::Female))
            .style_if(me == Gender::Female),
    ])
    .gap(Size::Xs);

    let mut atom_buttons: Vec<Node> = ATOMS
        .into_iter()
        .map(|atom| {
            let key = format!("kinship.atom_{}", atom.code());
            let mut btn = button(env.t(&key)).on(Act::KinshipAppend(atom));
            btn.disabled = !can_append(&chain, atom, me);
            Node::from(btn)
        })
        .collect();
    let mut back_btn = button(env.t("kinship.back")).ghost().on(Act::KinshipBack);
    back_btn.disabled = chain.is_empty();
    let mut clear_btn = button(env.t("kinship.clear")).ghost().on(Act::KinshipClear);
    clear_btn.disabled = chain.is_empty();
    atom_buttons.push(back_btn.into());
    atom_buttons.push(clear_btn.into());
    let keypad = row(atom_buttons).wrap().gap(Size::Xs);

    let mut parts: Vec<Node> = vec![gender_row.into(), keypad.into()];
    if chain.is_empty() {
        parts.push(empty(env.t("kinship.start")).icon("users").into());
    } else {
        let desc = describe_chain(&chain, is_zh);
        let forward = solve(&chain, me, is_zh);
        let (rev_chain, rev_me) = reverse_chain(&chain, me);
        let backward = solve(&rev_chain, rev_me, is_zh);
        let fwd_text = if forward.is_empty() {
            env.t("kinship.unknown").to_owned()
        } else {
            forward.join(" / ")
        };
        let bwd_text = if backward.is_empty() {
            env.t("kinship.unknown").to_owned()
        } else {
            backward.join(" / ")
        };
        parts.push(text(desc).dim().size(Size::S).into());
        let rows = [
            result_item("call", env.t("kinship.call"), &fwd_text, Some(fwd_text.clone()), None, None),
            result_item("theyCall", env.t("kinship.theyCall"), &bwd_text, Some(bwd_text.clone()), None, None),
        ];
        parts.push(List::of("kinship.result", rows).into());
    }
    column(parts).gap(Size::S).into()
}

trait StyleIf {
    fn style_if(self, active: bool) -> Node;
}

impl StyleIf for fuyu_plugin::view::Button {
    fn style_if(self, active: bool) -> Node {
        (if active { self.primary() } else { self.ghost() }).into()
    }
}

pub fn bmi_panel(state: &Calculator, narrow: bool, env: &Env) -> Node {
    let height_raw = state.field("bmi.height", "170");
    let weight_raw = state.field("bmi.weight", "65");
    let standard = BmiStandard::from_id(state.field("bmi.standard", "cn"));
    let left = column([
        first_field("bmi.height", env.t("bmi.height"), height_raw, env),
        math_field("bmi.weight", env.t("bmi.weight"), weight_raw, "", true, env),
        segmented(
            "bmi.standard",
            standard.id(),
            &[("cn", env.t("bmi.cn")), ("who", env.t("bmi.who"))],
        ),
    ])
    .gap(Size::Xs)
    .grow();

    let height = parse_value(height_raw);
    let weight = parse_value(weight_raw);
    let bmi = match (height, weight) {
        (Some(h), Some(w)) => bmi_of(h, w),
        _ => None,
    };

    let right: Node = if height_raw.trim().is_empty() || weight_raw.trim().is_empty() {
        empty(env.t("page.emptyValue")).icon("activity").into()
    } else if let (Some(val), Some(h)) = (bmi, height) {
        let level = bmi_level(val, standard);
        let tone = match level {
            BmiLevel::Normal => Tone::Good,
            BmiLevel::Under | BmiLevel::Over => Tone::Warn,
            BmiLevel::Obese => Tone::Danger,
        };
        let shown = format_number(val, 3);
        let (low, high) = healthy_range(h, standard);
        let healthy = env.tf(
            "bmi.healthy",
            &[("low", &format_number(low, 3)), ("high", &format_number(high, 3))],
        );
        let [l0, l1, l2] = standard.limits();
        let limits = env.tf(
            "bmi.limits",
            &[
                ("a", &format_number(l0, 3)),
                ("b", &format_number(l1, 3)),
                ("c", &format_number(l2, 3)),
            ],
        );
        let mut lvl_badge = badge(env.t(level.text_key()));
        lvl_badge.tone = tone;
        let rows = [result_item("bmi", env.t("tabs.bmi"), &shown, Some(format_plain(val, 3)), Some(healthy.clone()), None)];
        column([
            Node::from(row([Node::from(metric(&shown)), lvl_badge.into()]).gap(Size::S)),
            List::of("bmi.result", rows).into(),
            text(limits).dim().size(Size::S).into(),
        ])
        .gap(Size::Xs)
        .into()
    } else {
        text(env.t("page.invalid")).tone(Tone::Danger).into()
    };

    split_two(left.into(), column([right]).grow().into(), narrow)
}
