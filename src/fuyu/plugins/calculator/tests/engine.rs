use std::collections::BTreeMap;
use std::f64::consts::PI;

use calculator::bmi::{BmiLevel, BmiStandard, bmi_level, bmi_of, healthy_range};
use calculator::chinese::{to_chinese_digits, to_chinese_lower, to_chinese_upper, to_rmb_upper};
use calculator::currency::{
    RateOrigin, convert_currency, parse_currency_api_response, parse_rates_response,
};
use calculator::dates::{
    DAY_MS, add_months, add_workdays, date_span, format_date, is_iso_date_literal, ms_from_civil,
    parse_date, weekday_of,
};
use calculator::expr::{try_eval, try_evaluate};
use calculator::format::{
    format_amount, format_money, format_number, format_plain, parse_number, parse_value,
};
use calculator::kinship::{
    Atom, Gender, can_append, parse_chain, reverse_chain, solve,
};
use calculator::loan::{LoanPart, RepayMethod, annuity, combined_loan, equal_principal};
use calculator::lunar::{age_of, lunar_of, sign_index, zodiac_index};
use calculator::model::{history_expr, push_history};
use calculator::query::{Target, parse_query, resolve_unit};
use calculator::radix::{format_in_base, group_digits, parse_in_base};
use calculator::tax::{BonusMode, SalaryInput, bonus_tax, estimate_insurance, salary_tax};
use calculator::units::{UNIT_CATEGORIES, UnitCategory, convert_unit};

fn near(actual: Option<f64>, expected: f64, eps: f64) {
    let val = actual.expect("some float");
    assert!(
        (val - expected).abs() <= eps,
        "expected {expected}, got {val}"
    );
}

#[test]
fn expressions_precedence_percent_functions_and_errors() {
    assert_eq!(try_eval("1+2*3"), Some(7.0));
    assert_eq!(try_eval("(1+2)×3"), Some(9.0));
    assert_eq!(try_eval("6/2(1+2)"), Some(9.0));
    assert_eq!(try_eval("2^3^2"), Some(512.0));
    assert_eq!(try_eval("2**3"), Some(8.0));
    assert_eq!(try_eval("-2^2"), Some(-4.0));
    assert_eq!(try_eval("2^-3"), Some(0.125));
    assert_eq!(try_eval("50%"), Some(0.5));
    assert_eq!(try_eval("100+10%"), Some(110.0));
    assert_eq!(try_eval("100-10%"), Some(90.0));
    assert_eq!(try_eval("100+(5+5)%"), Some(110.0));
    assert_eq!(try_eval("200*10%"), Some(20.0));
    assert_eq!(try_eval("2(3+4)"), Some(14.0));
    assert_eq!(try_eval("3 x 4"), Some(12.0));
    assert_eq!(try_eval("(1+2)x(3+4)"), Some(21.0));
    assert_eq!(try_eval("0!"), Some(1.0));
    assert_eq!(try_eval("5!"), Some(120.0));
    assert!(try_eval("170!").is_some_and(f64::is_finite));
    assert_eq!(try_eval("171!"), Some(f64::INFINITY));
    assert_eq!(try_eval("(-1)!"), None);
    assert_eq!(try_eval("2.5!"), None);
    assert_eq!(try_eval("max(3, 9, 4)"), Some(9.0));
    assert_eq!(try_eval("min(3, 9, -2)"), Some(-2.0));
    assert_eq!(try_eval("sqrt(16)"), Some(4.0));
    assert_eq!(try_eval("√16"), Some(4.0));
    assert_eq!(try_eval("2√9"), Some(6.0));
    assert_eq!(try_eval("cbrt(27)"), Some(3.0));
    assert_eq!(try_eval("abs(-7.5)"), Some(7.5));
    assert_eq!(try_eval("log(100)"), Some(2.0));
    assert_eq!(try_eval("log(8, 2)"), Some(3.0));
    assert_eq!(try_eval("lg(1000)"), Some(3.0));
    assert_eq!(try_eval("log2(32)"), Some(5.0));
    near(try_eval("ln(e)"), 1.0, 1e-12);
    near(try_eval("exp(0)"), 1.0, 1e-12);
    near(try_eval("sin(30)"), 0.5, 1e-12);
    near(try_eval("sin 30"), 0.5, 1e-12);
    assert_eq!(try_eval("sin30"), None);
    assert_eq!(try_eval("sin(180)"), Some(0.0));
    assert_eq!(try_eval("cos(90)"), Some(0.0));
    assert_eq!(try_eval("0.1+0.2-0.3"), Some(0.0));
    assert_eq!(try_eval("tan(90)"), Some(f64::INFINITY));
    near(try_eval("asin(0.5)"), 30.0, 1e-9);
    near(try_eval("acos(0.5)"), 60.0, 1e-9);
    near(try_eval("atan(1)"), 45.0, 1e-9);
    assert_eq!(try_eval("round(1.23456, 2)"), Some(1.23));
    assert_eq!(try_eval("floor(3.9)"), Some(3.0));
    assert_eq!(try_eval("ceil(3.1)"), Some(4.0));
    near(try_eval("2pi"), 2.0 * PI, 1e-12);
    near(try_eval("2π"), 2.0 * PI, 1e-12);
    assert_eq!(try_eval("12÷4"), Some(3.0));
    assert_eq!(try_eval("（1+1）"), Some(2.0));
    assert_eq!(try_eval("((1+2)*3"), Some(9.0));
    assert_eq!(try_eval("(1+2))"), None);
    assert_eq!(try_eval("1,234,567+1"), Some(1_234_568.0));
    assert_eq!(try_eval("1_000 + .5 + 1e3"), Some(2000.5));
    assert_eq!(try_eval("max(1,234)"), Some(234.0));
    assert_eq!(try_eval("1 000"), None);
    assert_eq!(try_eval("1.2.3"), None);
    assert_eq!(try_eval("1,23,456"), None);
    assert_eq!(try_eval("1+"), None);
    assert_eq!(try_eval("foo(1)"), None);
    assert_eq!(try_eval(""), None);

    let vars = BTreeMap::from([("ans".to_owned(), 21.0)]);
    assert_eq!(try_evaluate("ans*2", &vars), Some(42.0));
    assert_eq!(try_evaluate("ans x 2", &vars), Some(42.0));
    assert_eq!(try_eval("ans*2"), None);
}

#[test]
fn number_formatting_and_precision_rules() {
    assert_eq!(format_number(1_234_567.891, 10), "1,234,567.891");
    assert_eq!(format_number(0.1 + 0.2, 10), "0.3");
    assert_eq!(format_number(12_345_678_901.0, 10), "12,345,678,901");
    assert_eq!(format_plain(12_345_678_901.0, 10), "12345678901");
    assert_eq!(format_number(1.234_567_89e-8, 10), "0.0000000123456789");
    assert_eq!(format_number(1e20, 10), "1e20");
    assert_eq!(format_number(1.5e-10, 10), "1.5e-10");
    assert_eq!(format_number(f64::INFINITY, 10), "∞");
    assert_eq!(format_number(f64::NEG_INFINITY, 10), "-∞");
    assert_eq!(format_number(f64::NAN, 10), "—");
    assert_eq!(format_money(1234.5), "1,234.50");
    assert_eq!(format_amount(12.3), "12.30");
    assert_eq!(format_amount(0.012_345), "0.01235");
    assert_eq!(parse_number("1,234.5"), Some(1234.5));
    assert_eq!(parse_number("abc"), None);
    assert_eq!(parse_value("12*3"), Some(36.0));
    assert_eq!(parse_value("100+10%"), Some(110.0));
    assert_eq!(parse_value("12*3+"), None);
}

#[test]
fn unit_conversions_and_natural_queries() {
    assert_eq!(convert_unit(UnitCategory::Length, 1.0, "km", "m"), Some(1000.0));
    near(convert_unit(UnitCategory::Length, 1.0, "in", "cm"), 2.54, 1e-9);
    near(convert_unit(UnitCategory::Length, 1.0, "li", "m"), 500.0, 1e-9);
    near(convert_unit(UnitCategory::Length, 3.0, "chi", "m"), 1.0, 1e-9);
    near(convert_unit(UnitCategory::Weight, 1.0, "jin", "kg"), 0.5, 1e-9);
    near(convert_unit(UnitCategory::Weight, 10.0, "liang", "jin"), 1.0, 1e-9);
    near(convert_unit(UnitCategory::Weight, 10.0, "qian", "liang"), 1.0, 1e-9);
    near(convert_unit(UnitCategory::Area, 1.0, "mu", "m2"), 666.666_666_7, 1e-6);
    near(convert_unit(UnitCategory::Area, 1.0, "qing", "mu"), 100.0, 1e-9);
    near(convert_unit(UnitCategory::Temperature, 100.0, "c", "f"), 212.0, 1e-9);
    near(convert_unit(UnitCategory::Temperature, 0.0, "k", "c"), -273.15, 1e-9);
    near(convert_unit(UnitCategory::Temperature, -300.0, "c", "k"), -26.85, 1e-9);
    near(convert_unit(UnitCategory::Speed, 36.0, "kmh", "mps"), 10.0, 1e-9);
    assert_eq!(convert_unit(UnitCategory::Data, 1.0, "GiB", "MiB"), Some(1024.0));
    assert_eq!(convert_unit(UnitCategory::Data, 1.0, "KB", "B"), Some(1000.0));
    assert_eq!(convert_unit(UnitCategory::Time, 2.0, "h", "min"), Some(120.0));
    near(convert_unit(UnitCategory::Angle, 180.0, "deg", "rad"), PI, 1e-9);
    near(convert_unit(UnitCategory::Pressure, 1.0, "atm", "kPa"), 101.325, 1e-9);
    near(convert_unit(UnitCategory::Energy, 1.0, "kcal", "kJ"), 4.184, 1e-9);
    near(convert_unit(UnitCategory::Power, 1.0, "hp", "W"), 745.699_871_6, 1e-5);
    near(convert_unit(UnitCategory::Power, 1.0, "ps", "W"), 735.498_75, 1e-5);

    for cat in UNIT_CATEGORIES {
        let first = cat.units()[0].id;
        for unit in cat.units() {
            let mid = convert_unit(cat, 3.5, unit.id, first).expect("to first");
            near(convert_unit(cat, mid, first, unit.id), 3.5, 1e-8);
        }
    }

    assert_eq!(
        resolve_unit("秒"),
        Some(Target::Unit { category: UnitCategory::Time, id: "s" })
    );
    assert_eq!(
        resolve_unit("小时"),
        Some(Target::Unit { category: UnitCategory::Time, id: "h" })
    );
    assert_eq!(
        resolve_unit("盎司"),
        Some(Target::Unit { category: UnitCategory::Weight, id: "oz" })
    );
    assert_eq!(
        resolve_unit("米"),
        Some(Target::Unit { category: UnitCategory::Length, id: "m" })
    );
    assert_eq!(
        resolve_unit("英尺"),
        Some(Target::Unit { category: UnitCategory::Length, id: "ft" })
    );

    let empty = BTreeMap::new();
    let km = parse_query("5 km to mi", &empty).expect("km to mi");
    assert_eq!(km.value, 5.0);
    assert_eq!(km.from, Target::Unit { category: UnitCategory::Length, id: "km" });
    assert_eq!(km.to, Target::Unit { category: UnitCategory::Length, id: "mi" });

    let usd = parse_query("100美元换成人民币？", &empty).expect("usd to cny");
    assert_eq!(usd.from, Target::Currency { code: "USD" });
    assert_eq!(usd.to, Target::Currency { code: "CNY" });

    let sym = parse_query("$20 in eur", &empty).expect("$20");
    assert_eq!(sym.from, Target::Currency { code: "USD" });
    assert_eq!(sym.to, Target::Currency { code: "EUR" });

    let inch = parse_query("1 in to cm", &empty).expect("1 in");
    assert_eq!(inch.from, Target::Unit { category: UnitCategory::Length, id: "in" });

    let jin = parse_query("3斤是多少公斤", &empty).expect("jin");
    assert_eq!(jin.value, 3.0);

    let temp_deg = parse_query("30 度换成华氏度", &empty).expect("30 deg to F");
    assert_eq!(
        temp_deg.from,
        Target::Unit { category: UnitCategory::Temperature, id: "c" }
    );
    let angle_deg = parse_query("90 度 to rad", &empty).expect("90 deg to rad");
    assert_eq!(
        angle_deg.from,
        Target::Unit { category: UnitCategory::Angle, id: "deg" }
    );

    let vars = BTreeMap::from([("ans".to_owned(), 3.0)]);
    assert_eq!(parse_query("2*ans km to m", &vars).map(|q| q.value), Some(6.0));
    assert!(parse_query("1 c to mps", &empty).is_none());
    assert!(parse_query("1 r to c", &empty).is_none());
    assert!(parse_query("1 re to c", &empty).is_none());
    assert!(parse_query("5 km to kg", &empty).is_none());
    assert!(parse_query("1+2", &empty).is_none());
}

#[test]
fn currency_response_parsing_and_cross_conversion() {
    let primary = r#"{"result":"success","time_last_update_unix":1700000000,"rates":{"USD":1,"CNY":7.2,"EUR":0.9,"bad":"x"}}"#;
    let parsed = parse_rates_response(primary, 999).expect("primary");
    assert_eq!(parsed.origin, RateOrigin::Primary);
    assert_eq!(parsed.updated_at, 1_700_000_000_000);
    near(convert_currency(&parsed.rates, 72.0, "CNY", "USD"), 10.0, 1e-9);
    near(convert_currency(&parsed.rates, 9.0, "EUR", "CNY"), 72.0, 1e-9);
    assert_eq!(convert_currency(&parsed.rates, 1.0, "CNY", "JPY"), None);
    assert!(parse_rates_response(r#"{"result":"error"}"#, 0).is_none());

    let fallback = r#"{"date":"2026-12-08","usd":{"usd":1,"cny":7.1,"twd":32.5,"mop":8.05,"longcode":2,"bad":-1}}"#;
    let fb = parse_currency_api_response(fallback, 999).expect("fallback");
    assert_eq!(fb.origin, RateOrigin::Fallback);
    assert_eq!(fb.updated_at as i64, ms_from_civil(2026, 12, 8));
    assert!(!fb.rates.contains_key("LONGCODE"));
    assert!(parse_currency_api_response(r#"{"date":"2026-12-08","usd":{"cny":7.1}}"#, 0).is_none());
}

#[test]
fn dates_workdays_age_and_lunar() {
    let a = parse_date("2026-01-01").expect("a");
    let b = parse_date("2026-03-01").expect("b");
    assert!(parse_date("2026-02-30").is_none());
    assert!(is_iso_date_literal("2026-12-23"));
    assert!(!is_iso_date_literal("2026-2-3"));

    let span = date_span(a, b);
    assert_eq!(span.days, 59);
    assert_eq!(span.months, 2);
    assert_eq!(span.month_days, 0);
    assert_eq!(date_span(b, a).days, -59);
    let mon = parse_date("2026-11-16").expect("mon");
    let next_mon = parse_date("2026-11-23").expect("next mon");
    assert_eq!(date_span(mon, next_mon).workdays, 5);
    assert_eq!(
        format_date(add_months(parse_date("2026-01-31").expect("jan31"), 1)),
        "2026-02-28"
    );

    for offset in 0..7_i64 {
        let start = mon + offset * DAY_MS;
        for step_count in -18..=18_i64 {
            let mut brute = start;
            let dir = if step_count >= 0 { 1 } else { -1 };
            let mut left = step_count.abs();
            while left > 0 {
                brute += dir * DAY_MS;
                let wd = weekday_of(brute);
                if wd != 0 && wd != 6 {
                    left -= 1;
                }
            }
            assert_eq!(add_workdays(start, step_count), brute, "offset={offset} count={step_count}");
        }
    }

    let birth = ms_from_civil(1990, 1, 20);
    let today = ms_from_civil(2026, 11, 20);
    let age = age_of(birth, today).expect("age");
    assert_eq!(age.years, 36);
    assert_eq!(age.nominal, 38);
    assert_eq!(age.next_birthday, ms_from_civil(2027, 1, 20));
    assert_eq!(age.days_to_birthday, 61);
    assert_eq!(lunar_of(birth).expect("lunar").year_name, "己巳");
    assert_eq!(zodiac_index(birth), 5);
    assert_eq!(sign_index(birth), 0);
    assert_eq!(sign_index(ms_from_civil(2000, 1, 19)), 11);
    assert_eq!(sign_index(ms_from_civil(2000, 12, 25)), 11);
    assert_eq!(
        age_of(ms_from_civil(2000, 2, 29), ms_from_civil(2001, 2, 28))
            .expect("leap")
            .years,
        1
    );
}

#[test]
fn tax_mortgage_chinese_radix_kinship_bmi_and_history() {
    let tax = salary_tax(SalaryInput {
        salary: 25_000.0,
        insurance: 5_625.0,
        special: 2_000.0,
        bonus: 60_000.0,
    });
    assert_eq!(tax.months[0].tax, 371.25);
    assert_eq!(tax.months[2].tax, 450.0);
    assert_eq!(tax.months[3].tax, 1237.5);
    assert_eq!(tax.salary_tax, 12_780.0);
    assert_eq!(bonus_tax(60_000.0), 5_790.0);
    assert_eq!(bonus_tax(36_000.0), 1_080.0);
    assert_eq!(tax.bonus_best, BonusMode::Separate);
    assert_eq!(tax.total_tax, 18_570.0);
    assert_eq!(estimate_insurance(20_000.0, 22.5), 4_500.0);
    assert_eq!(
        salary_tax(SalaryInput { salary: 5_000.0, insurance: 0.0, special: 0.0, bonus: 0.0 })
            .total_tax,
        0.0
    );

    let level = annuity(1_000_000.0, 4.9, 360);
    near(Some(level.first_payment), 5307.27, 0.01);
    let prin = equal_principal(1_000_000.0, 4.9, 360);
    near(Some(prin.first_payment), 6861.11, 0.01);
    near(Some(prin.total_interest), 737_041.67, 0.01);
    assert_eq!(annuity(120_000.0, 0.0, 120).first_payment, 1000.0);
    let combo = combined_loan(
        &[
            LoanPart { amount: 1_000_000.0, rate: 4.9 },
            LoanPart { amount: 500_000.0, rate: 3.1 },
        ],
        30.0,
        RepayMethod::Annuity,
    );
    near(
        Some(combo.first_payment),
        level.first_payment + annuity(500_000.0, 3.1, 360).first_payment,
        1e-6,
    );

    assert_eq!(to_rmb_upper("0").as_deref(), Some("零元整"));
    assert_eq!(to_rmb_upper("-0.001").as_deref(), Some("零元整"));
    assert_eq!(to_rmb_upper("1234.56").as_deref(), Some("壹仟贰佰叁拾肆元伍角陆分"));
    assert_eq!(to_rmb_upper("1000.05").as_deref(), Some("壹仟元零伍分"));
    assert_eq!(to_rmb_upper("100000").as_deref(), Some("壹拾万元整"));
    assert_eq!(to_rmb_upper("10010").as_deref(), Some("壹万零壹拾元整"));
    assert_eq!(to_rmb_upper("100000001").as_deref(), Some("壹亿零壹元整"));
    assert_eq!(to_rmb_upper("1000000000000").as_deref(), Some("壹万亿元整"));
    assert_eq!(
        to_rmb_upper("1234500000000").as_deref(),
        Some("壹万贰仟叁佰肆拾伍亿元整")
    );
    assert_eq!(to_rmb_upper("0.5").as_deref(), Some("伍角整"));
    assert_eq!(to_rmb_upper("12.3").as_deref(), Some("壹拾贰元叁角整"));
    assert_eq!(to_rmb_upper("-8").as_deref(), Some("负捌元整"));
    assert_eq!(to_rmb_upper("1.999").as_deref(), Some("贰元整"));
    assert_eq!(to_chinese_lower("12").as_deref(), Some("十二"));
    assert_eq!(to_chinese_lower("105").as_deref(), Some("一百零五"));
    assert_eq!(to_chinese_lower("3.14").as_deref(), Some("三点一四"));
    assert_eq!(to_chinese_upper("2024").as_deref(), Some("贰仟零贰拾肆"));
    assert_eq!(to_chinese_digits("2026").as_deref(), Some("二〇二六"));
    assert!(to_rmb_upper("123456789012345678901").is_none());

    let ff = parse_in_base("ff", 16).expect("ff");
    assert_eq!(format_in_base(&ff, 10), "255");
    assert_eq!(format_in_base(&ff, 2), "11111111");
    assert_eq!(group_digits("11111111", 2), "1111 1111");
    assert_eq!(
        format_in_base(&parse_in_base("0b1010", 2).expect("bin"), 10),
        "10"
    );
    assert!(parse_in_base("12", 2).is_none());
    assert!(parse_in_base("1.5", 10).is_none());
    assert_eq!(
        format_in_base(&parse_in_base("-35", 10).expect("-35"), 36),
        "-Z"
    );
    let huge = parse_in_base("123456789012345678901234567890", 10).expect("huge");
    assert_eq!(format_in_base(&huge, 16), "18EE90FF6C373E0EE4E3F0AD2");

    assert_eq!(solve(&parse_chain("f-m"), Gender::Male, true), ["奶奶"]);
    assert_eq!(solve(&parse_chain("m-ob-w"), Gender::Male, true), ["舅妈"]);
    assert_eq!(solve(&parse_chain("f-ob-s"), Gender::Female, true), ["堂哥", "堂弟"]);
    assert_eq!(solve(&parse_chain("f-ob-s"), Gender::Female, false), ["Cousin"]);
    let (back, back_me) = reverse_chain(&parse_chain("f-m"), Gender::Female);
    assert_eq!(solve(&back, back_me, true), ["孙女"]);
    let (aunt_back, aunt_me) = reverse_chain(&parse_chain("m-os"), Gender::Male);
    assert_eq!(solve(&aunt_back, aunt_me, true), ["外甥"]);
    assert!(!can_append(&[], Atom::H, Gender::Male));
    assert!(!can_append(&[], Atom::W, Gender::Female));

    near(bmi_of(170.0, 65.0), 22.4913, 1e-4);
    assert_eq!(bmi_level(24.5, BmiStandard::Cn), BmiLevel::Over);
    assert_eq!(bmi_level(24.5, BmiStandard::Who), BmiLevel::Normal);
    let (low, high) = healthy_range(170.0, BmiStandard::Cn);
    near(Some(low), 53.465, 1e-3);
    near(Some(high), 69.36, 1e-3);
    assert_eq!(bmi_of(0.0, 60.0), None);

    assert_eq!(history_expr("5 km = 5000 m = 5000 米"), "5 km = 5000 m");
    let mut hist = vec!["a".to_owned(), "b".to_owned()];
    push_history(&mut hist, "b");
    assert_eq!(hist, ["b", "a"]);
}
