mod world;

use std::collections::BTreeMap;

use calculator::chinese::{to_chinese_digits, to_chinese_lower};
use calculator::currency::RATES_URL;
use calculator::dates::{add_workdays, parse_date};
use calculator::expr::try_eval;
use calculator::format::format_plain;
use calculator::kinship::{Atom, Gender, parse_chain, solve};
use calculator::loan::{LoanPart, RepayMethod, annuity, combined_loan, equal_principal};
use calculator::model::{PAGE, TABS, Tab, push_history, put_field};
use calculator::query::{Target, parse_query};
use calculator::radix::{format_in_base, parse_in_base};
use calculator::tax::{BonusMode, SalaryInput, bonus_tax, normalize_insurance_percent, salary_tax};
use calculator::units::{UnitCategory, convert_all, convert_unit};
use calculator::{Act, Calculator, KeypadOp};
use fuyu_contracts_search::source::{Asked, SearchSourceV1, Stop};
use fuyu_plugin::fake::Fake;
use fuyu_system_input::clipboard::Data;
use fuyu_system_net::net::ProxyChoice;
use serde_json::{Value, json};
use world::{World, act, input_of, look, open, page, run, set, shows};

const DAY: u64 = 86_400_000;
const HOUR: u64 = 3_600_000;

fn shown(world: &World) -> Fake<Calculator> {
    let mut fake = world.fake().start();
    fake.show(&page());
    fake
}

fn net_calls(fake: &Fake<Calculator>) -> Vec<u64> {
    fake.calls().iter().filter(|call| call.service == "net/v1").map(|call| call.id).collect()
}

fn fail_net(fake: &mut Fake<Calculator>) {
    while let Some(id) = net_calls(fake).first().copied() {
        fake.fail(id, "offline", "no network");
    }
}

fn answers_for(world: &World, query: u64) -> Vec<usize> {
    world.search.answers().iter().filter(|answer| answer.query == query).map(|answer| answer.items.len()).collect()
}

fn near(actual: Option<f64>, expected: f64) {
    let actual = actual.expect("a number");
    assert!((actual - expected).abs() < 1e-6, "expected {expected}, got {actual}");
}

#[test]
fn symbols_from_other_keyboards_are_read() {
    for (typed, expected) in [
        ("3·4", 12.0),
        ("3＊4", 12.0),
        ("3✕4", 12.0),
        ("8／2", 4.0),
        ("5－3", 2.0),
        ("5—3", 2.0),
        ("5−3", 2.0),
        ("5＋3", 8.0),
        ("max（1，2）", 2.0),
        ("(2)x(3)", 6.0),
        ("1。5+1", 2.5),
    ] {
        assert_eq!(try_eval(typed), Some(expected), "{typed}");
    }
}

#[test]
fn significant_digits_follow_the_setting() {
    let world = World::new();
    for (digits, expected) in [(6, "0.333333"), (8, "0.33333333"), (10, "0.3333333333"), (12, "0.333333333333")] {
        let mut fake = world.fake().setting("digits", digits).start();
        fake.show(&page());
        fake.type_into(&page(), "calc.expr", "1/3");
        assert!(shows(&mut fake, expected), "{digits}");
    }
}

#[test]
fn every_keypad_key_is_there() {
    let world = World::new();
    let mut fake = shown(&world);
    let keys = [
        "C", "(", ")", "%", "⌫", "7", "8", "9", "÷", "√", "4", "5", "6", "×", "xʸ", "1", "2", "3", "−", "ans", "0",
        ".", "±", "+", "=",
    ];
    for key in keys {
        assert!(shows(&mut fake, key), "{key}");
    }
    act(&mut fake, Act::KeypadAction(KeypadOp::Clear));
    for key in ["√", "9", ")", "×", "2", "xʸ", "3", "−", "1", "÷", "1", "="] {
        fake.click(&page(), key);
    }
    assert_eq!(fake.plugin().field("calc.expr", ""), "23");
}

#[test]
fn number_boxes_show_what_an_expression_comes_to() {
    let world = World::new();
    let mut fake = shown(&world);
    open(&mut fake, Tab::Length);
    fake.type_into(&page(), "length.value", "22/7");
    assert!(shows(&mut fake, "= 3.1428571"));
    fake.type_into(&page(), "length.value", "22/");
    assert!(shows(&mut fake, "不是有效的数字"));
    fake.type_into(&page(), "length.value", "22");
    assert!(!fake.texts(&page()).iter().any(|text| text.starts_with("= ") || text == "不是有效的数字"));
}

#[test]
fn enter_keeps_no_history_for_nothing_to_work_out() {
    let world = World::new();
    let mut fake = shown(&world);
    for typed in ["5", "1/0", "1+", "hello"] {
        fake.submit(&page(), "calc.expr", typed);
    }
    assert!(fake.plugin().history.is_empty());
    fake.submit(&page(), "calc.expr", "10/4");
    assert_eq!(fake.plugin().history, ["10/4 = 2.5"]);
    assert_eq!(fake.plugin().field("calc.ans", ""), "2.5");
}

#[test]
fn what_is_being_typed_is_never_saved() {
    let world = World::new();
    let mut fake = shown(&world);
    fake.type_into(&page(), "calc.expr", "31337+");
    look(&mut fake, 1, "31338+1");
    run(&mut fake, 2, "calculator:none", "open", "31339+1");
    assert_eq!(fake.plugin().field("calc.expr", ""), "31339+1");
    let edits = fake.take_edits();
    assert!(edits.iter().any(|(_, key, _)| key == "calc.expr"));
    let saved = fake.stop().to_string();
    for typed in ["31337", "31338", "31339"] {
        assert!(!saved.contains(typed), "{saved}");
    }
}

#[test]
fn saved_state_holds_tab_units_history_and_bounded_fields() {
    let world = World::new();
    let mut fake = shown(&world);
    for sum in 1..=10 {
        fake.submit(&page(), "calc.expr", &format!("{sum}+100"));
    }
    fake.submit(&page(), "calc.expr", "10+100");
    open(&mut fake, Tab::Length);
    act(&mut fake, Act::UseUnit { category: UnitCategory::Length, unit: "km".into(), value: "7".into() });
    set(&mut fake, "tax.salary", &"9".repeat(500));
    let saved: Value = fake.stop();
    assert_eq!(saved["tab"], "length");
    assert_eq!(saved["units"]["length"], "km");
    assert_eq!(saved["history"].as_array().map(Vec::len), Some(8));
    assert_eq!(saved["history"][0], "10+100 = 110");
    assert_eq!(saved["fields"]["length.value"], "7");
    assert_eq!(saved["fields"]["tax.salary"].as_str().map(str::len), Some(200));

    let mut fields = BTreeMap::new();
    put_field(&mut fields, &"k".repeat(41), "x");
    assert!(fields.is_empty());
    for index in 0..200 {
        put_field(&mut fields, &format!("k{index:03}"), "x");
    }
    assert_eq!(fields.len(), 120);
    let mut history = Vec::new();
    push_history(&mut history, &"1".repeat(300));
    assert_eq!(history[0].len(), 200);
}

#[test]
fn a_failed_copy_interrupts_nothing() {
    let world = World::new();
    let mut fake = world.offline().start();
    fake.show(&page());
    fake.type_into(&page(), "calc.expr", "6*7");
    fake.tap(&page(), "ans");
    let write = fake.calls().iter().find(|call| call.service == "clipboard/v1").map(|call| call.id).expect("write");
    fake.fail(write, "busy", "held by another program");
    assert!(!fake.texts(&page()).iter().any(|text| text.starts_with("已复制")));
    assert!(shows(&mut fake, "42"));

    run(&mut fake, 5, "calc:6*7", "", "");
    let write = fake.calls().iter().find(|call| call.service == "clipboard/v1").map(|call| call.id).expect("write");
    fake.fail(write, "busy", "held by another program");
    assert_eq!(world.search.ran().last().expect("ran").problem.as_deref(), Some("复制失败"));
}

#[test]
fn months_years_mach_calories_and_cold_temperatures() {
    assert_eq!(convert_unit(UnitCategory::Time, 1.0, "mo", "s"), Some(2_629_746.0));
    assert_eq!(convert_unit(UnitCategory::Time, 1.0, "yr", "s"), Some(31_556_952.0));
    near(convert_unit(UnitCategory::Speed, 1.0, "mach", "mps"), 340.3);
    near(convert_unit(UnitCategory::Energy, 1.0, "cal", "J"), 4.184);
    near(convert_unit(UnitCategory::Temperature, 0.0, "c", "r"), 491.67);
    near(convert_unit(UnitCategory::Temperature, 100.0, "c", "re"), 80.0);
}

#[test]
fn a_unit_page_converts_to_every_other_unit_of_its_kind() {
    let world = World::new();
    let mut fake = shown(&world);
    for tab in TABS {
        let Some(category) = UnitCategory::from_tab(tab) else { continue };
        open(&mut fake, tab);
        let list = format!("units:{}", category.id());
        let rows = fake.rows(&page(), &list, 0, 100);
        let expected = convert_all(category, 1.0, category.default_unit()).len();
        assert_eq!(rows.len(), expected, "{list}");
        assert_eq!(rows.len(), category.units().len() - 1, "{list}");
    }
}

#[test]
fn every_way_of_asking_for_a_conversion_is_understood() {
    let none = BTreeMap::new();
    let km = Target::Unit { category: UnitCategory::Length, id: "km" };
    let m = Target::Unit { category: UnitCategory::Length, id: "m" };
    for typed in [
        "1 km to m",
        "1 km in m",
        "1 km into m",
        "1 km as m",
        "1 km = m",
        "1km->m",
        "1km→m",
        "1公里换成米",
        "1公里换算成米",
        "1公里转成米",
        "1公里转换成米",
        "1公里转为米",
        "1公里等于多少米",
        "1公里等于米",
        "1公里是多少米",
        "1公里合多少米",
        "1公里是米",
        "1 km to m?",
        "1公里等于多少米？",
    ] {
        let query = parse_query(typed, &none).unwrap_or_else(|| panic!("{typed}"));
        assert_eq!((query.value, query.from, query.to), (1.0, km.clone(), m.clone()), "{typed}");
    }
}

#[test]
fn units_are_known_by_code_name_plural_and_everyday_word() {
    let none = BTreeMap::new();
    for typed in [
        "5 metres to miles",
        "3 Kilogram to lb",
        "2 公斤 to g",
        "2 平米 to mu",
        "20 摄氏 to 华氏",
        "3 $ to rmb",
        "3 美金 换成 块",
        "3 刀 to ¥",
        "3 元 to ￥",
        "30 ° to 华氏",
    ] {
        assert!(parse_query(typed, &none).is_some(), "{typed}");
    }
    assert!(parse_query("5 meters to kilograms", &none).is_none());
}

#[test]
fn rates_are_downloaded_again_only_after_the_chosen_hours() {
    for (hours, later, asked) in [(1, HOUR / 2, 1), (1, HOUR, 2), (6, 5 * HOUR, 1), (6, 6 * HOUR, 2), (24, 23 * HOUR, 1)] {
        let world = World::new();
        world.rates(json!({ "USD": 1.0, "CNY": 7.0 }));
        world.rates(json!({ "USD": 1.0, "CNY": 8.0 }));
        let mut fake = world.fake().setting("ratesHours", hours).start();
        fake.show(&page());
        open(&mut fake, Tab::Currency);
        fake.hide(&page());
        fake.pass(later);
        fake.show(&page());
        assert_eq!(world.net.asked().len(), asked, "{hours}h after {later}");
        assert_eq!(world.net.asked()[0].proxy, ProxyChoice::User);

        let saved = fake.stop();
        let mut restarted = world.fake().setting("ratesHours", hours).at(1_800_000_000_000 + later).state(saved).start();
        restarted.show(&page());
        assert_eq!(world.net.asked().len(), asked, "a restart keeps the rates");
    }
}

#[test]
fn only_one_download_runs_at_a_time_and_a_stopped_question_stays_unanswered() {
    let world = World::new();
    let mut fake = world.offline().start();
    fake.show(&page());
    open(&mut fake, Tab::Currency);
    assert_eq!(net_calls(&fake).len(), 1);
    act(&mut fake, Act::RefreshRates);
    look(&mut fake, 1, "100 usd to cny");
    look(&mut fake, 2, "200 usd to cny");
    assert_eq!(net_calls(&fake).len(), 1);
    fake.emit(SearchSourceV1::asked(), &Asked::Stop(Stop { query: 1 }));
    fail_net(&mut fake);
    assert!(answers_for(&world, 1).is_empty());
    assert_eq!(answers_for(&world, 2), [0]);
}

#[test]
fn a_failed_download_gives_no_result_and_is_not_tried_twice_for_one_question() {
    let world = World::new();
    let mut fake = world.offline().start();
    look(&mut fake, 1, "100 usd to cny");
    assert_eq!(net_calls(&fake).len(), 1);
    assert!(answers_for(&world, 1).is_empty());
    let primary = net_calls(&fake)[0];
    fake.fail(primary, "offline", "no network");
    let fallback = net_calls(&fake)[0];
    fake.fail(fallback, "offline", "no network");
    assert!(net_calls(&fake).is_empty());
    assert_eq!(answers_for(&world, 1), [0]);
}

#[test]
fn a_currency_the_fresh_rates_lack_is_answered_at_once() {
    let world = World::new();
    world.rates(json!({ "USD": 1.0, "CNY": 7.0 }));
    let mut fake = world.fake().start();
    look(&mut fake, 1, "100 usd to cny");
    assert_eq!(answers_for(&world, 1), [1]);
    look(&mut fake, 2, "5 usd to jpy");
    assert_eq!(answers_for(&world, 2), [0]);
    run(&mut fake, 3, "currency:5 usd to jpy", "", "");
    let ran = world.search.ran().pop().expect("ran");
    assert_eq!((ran.run, ran.problem.as_deref()), (3, Some("暂时算不出这一项")));
    assert_eq!(world.net.asked().len(), 1);
    assert_eq!(world.net.asked()[0].url, RATES_URL);

    fake.show(&page());
    open(&mut fake, Tab::Currency);
    assert!(shows(&mut fake, "—"));
}

#[test]
fn the_backup_rate_source_is_named() {
    let world = World::new();
    world.net.answer(world::status_chunks(500));
    world.net.answer(world::ok_chunks(json!({ "date": "2027-01-14", "usd": { "usd": 1.0, "cny": 7.0 } }).to_string()));
    let mut fake = shown(&world);
    open(&mut fake, Tab::Currency);
    assert!(shows(&mut fake, "来源 open.er-api.com（当前为备用源 currency-api），仅供参考"));
    assert!(shows(&mut fake, "14.29"));
}

#[test]
fn search_titles_name_units_in_the_interface_language_and_skip_long_text() {
    for (locale, title) in [("zh-CN", "5 km to m = 5000 米"), ("en", "5 km to m = 5000 Metre")] {
        let world = World::new();
        let mut fake = world.fake().locale(locale).start();
        look(&mut fake, 1, "5 km to m");
        assert_eq!(world.search.answers().pop().expect("answer").items[0].item.title, title);
    }
    let world = World::new();
    let mut fake = world.fake().start();
    let pasted = "1+".repeat(2_000_000) + "1";
    look(&mut fake, 2, &pasted);
    assert_eq!(answers_for(&world, 2), [0]);
    look(&mut fake, 3, "5 km to m");
    assert_eq!(answers_for(&world, 3), [1]);
    look(&mut fake, 4, &format!("5{}km to m", " ".repeat(1_500)));
    assert_eq!(answers_for(&world, 4), [0]);
}

#[test]
fn dates_start_from_today_and_typed_ones_are_kept() {
    let world = World::new();
    let mut fake = shown(&world);
    open(&mut fake, Tab::Date);
    assert_eq!(input_of(&mut fake, "date.from").value, "2027-01-15");
    fake.type_into(&page(), "date.to", "2027-01-25");
    for expected in ["10", "1 周 3 天", "0 年 0 个月 10 天", "6"] {
        assert!(shows(&mut fake, expected), "{expected}");
    }
    fake.pass(DAY);
    assert_eq!(input_of(&mut fake, "date.from").value, "2027-01-16");
    assert_eq!(input_of(&mut fake, "date.to").value, "2027-01-25");

    set(&mut fake, "date.mode", "add");
    fake.type_into(&page(), "date.base", "2027-01-31");
    for (step, amount, result) in [("months", "1", "2027-02-28"), ("days", "-31", "2026-12-31"), ("workdays", "1", "2027-02-01")] {
        set(&mut fake, "date.step", step);
        fake.type_into(&page(), "date.amount", amount);
        assert!(shows(&mut fake, result), "{step} {amount}");
    }
}

#[test]
fn tax_starts_at_twenty_thousand_lists_every_month_and_estimates_insurance() {
    let world = World::new();
    for (rate, insurance) in [(22.5, 4_500.0), (10.0, 2_000.0)] {
        let mut fake = world.fake().setting("insuranceRate", rate).start();
        fake.show(&page());
        open(&mut fake, Tab::Tax);
        assert_eq!(input_of(&mut fake, "tax.salary").value, "20000");
        assert!(input_of(&mut fake, "tax.insurance").placeholder.contains(&format!("{rate}")));
        assert_eq!(fake.rows(&page(), "tax.months", 0, 20).len(), 12);
        let tax = salary_tax(SalaryInput { salary: 20_000.0, insurance, special: 0.0, bonus: 0.0 });
        let net = format!("¥{}", calculator::format::format_money(tax.average_net));
        assert!(shows(&mut fake, &net), "{net}");
    }
    assert_eq!(normalize_insurance_percent(18.54), 18.5);
    assert_eq!(normalize_insurance_percent(80.0), 50.0);
    assert_eq!(normalize_insurance_percent(-1.0), 0.0);
    let tie = salary_tax(SalaryInput { salary: 5_000.0, insurance: 0.0, special: 0.0, bonus: 20_000.0 });
    assert_eq!(tie.bonus_separate_tax, tie.bonus_merged_tax);
    assert_eq!(tie.bonus_best, BonusMode::Separate);
    assert_eq!(bonus_tax(144_000.0), 14_190.0);
    assert_eq!(bonus_tax(300_000.0), 58_590.0);
}

#[test]
fn loans_start_from_the_usual_amounts_and_show_both_ways_of_paying() {
    let world = World::new();
    let mut fake = shown(&world);
    open(&mut fake, Tab::Loan);
    set(&mut fake, "loan.kind", "combo");
    for (key, value) in [
        ("loan.commercial", "100"),
        ("loan.commercialRate", "3.1"),
        ("loan.fund", "60"),
        ("loan.fundRate", "2.6"),
        ("loan.years", "30"),
    ] {
        assert_eq!(input_of(&mut fake, key).value, value, "{key}");
    }
    for list in ["loan.annuity", "loan.principal"] {
        assert_eq!(fake.rows(&page(), list, 0, 10).len(), 3, "{list}");
    }
}

#[test]
fn any_base_is_read_and_the_custom_one_starts_at_thirty_six() {
    let octal = parse_in_base("0o17", 8).expect("octal");
    assert_eq!(format_in_base(&octal, 10), "15");
    let spaced = parse_in_base("1_000,000 000", 10).expect("separators");
    assert_eq!(format_in_base(&spaced, 10), "1000000000");
    let world = World::new();
    let mut fake = shown(&world);
    open(&mut fake, Tab::Radix);
    for expected in ["1111 1111", "377", "255", "FF", "73"] {
        assert!(shows(&mut fake, expected), "{expected}");
    }
}

#[test]
fn kinship_stops_at_six_steps_and_refuses_a_spouse_of_the_same_sex() {
    let world = World::new();
    let mut fake = shown(&world);
    open(&mut fake, Tab::Kinship);
    act(&mut fake, Act::KinshipClear);
    act(&mut fake, Act::KinshipAppend(Atom::H));
    assert_eq!(fake.plugin().field("kinship.chain", "?"), "");
    for _ in 0..8 {
        act(&mut fake, Act::KinshipAppend(Atom::F));
    }
    assert_eq!(parse_chain(fake.plugin().field("kinship.chain", "")).len(), 6);
    act(&mut fake, Act::KinshipBack);
    assert_eq!(parse_chain(fake.plugin().field("kinship.chain", "")).len(), 5);
    act(&mut fake, Act::KinshipGender(Gender::Female));
    assert_eq!(fake.plugin().field("kinship.chain", "?"), "");
    act(&mut fake, Act::KinshipAppend(Atom::W));
    assert_eq!(fake.plugin().field("kinship.chain", "?"), "");

    assert_eq!(solve(&parse_chain("f-ob"), Gender::Male, true), ["伯父"]);
    assert_eq!(solve(&parse_chain("ob-ob"), Gender::Male, true), ["哥哥"]);
    let unlisted = solve(&parse_chain("w-ob-w-ob-w-ob"), Gender::Male, true);
    assert!(unlisted.iter().all(|title| title.starts_with("我的")), "{unlisted:?}");
}

#[test]
fn the_page_opens_on_the_category_used_last() {
    let world = World::new();
    let mut fake = shown(&world);
    open(&mut fake, Tab::Bmi);
    fake.hide(&page());
    let saved = fake.stop();
    let mut restarted = world.fake().state(saved.clone()).start();
    restarted.show(&page());
    assert!(shows(&mut restarted, "中国标准"));
    restarted.command("open");
    assert_eq!(world.island.asked().last(), Some(&Some(PAGE.to_owned())));

    let mut fixed = world.fake().state(saved).setting("openOn", "length").start();
    fixed.show(&page());
    assert_eq!(input_of(&mut fixed, "length.value").value, "1");
}

#[test]
fn a_result_row_copies_the_plain_value() {
    let world = World::new();
    let mut fake = shown(&world);
    open(&mut fake, Tab::Loan);
    fake.tap(&page(), "annuity:total");
    let copied = world.copied_text().expect("copied");
    assert!(!copied.contains(',') && !copied.contains('¥') && copied.contains('.'), "{copied}");
    assert_eq!(world.clip.content().text, Some(Data::Inline(copied.clone())));
    assert!(shows(&mut fake, &format!("已复制：{copied}")));
}

fn disabled(fake: &mut Fake<Calculator>, label: &str) -> bool {
    fn find(node: &Value, label: &str) -> Option<bool> {
        match node {
            Value::Object(map) => {
                if map.get("label").and_then(Value::as_str) == Some(label) {
                    return Some(map.get("disabled").and_then(Value::as_bool).unwrap_or(false));
                }
                map.values().find_map(|child| find(child, label))
            }
            Value::Array(items) => items.iter().find_map(|child| find(child, label)),
            _ => None,
        }
    }
    let tree = serde_json::to_value(fake.render(&page())).expect("tree");
    find(&tree, label).unwrap_or_else(|| panic!("no button {label}"))
}

#[test]
fn spouse_buttons_of_the_same_sex_cannot_be_pressed() {
    let world = World::new();
    let mut fake = shown(&world);
    open(&mut fake, Tab::Kinship);
    act(&mut fake, Act::KinshipClear);
    assert!(disabled(&mut fake, "老公"));
    assert!(!disabled(&mut fake, "老婆"));
    act(&mut fake, Act::KinshipGender(Gender::Female));
    assert!(disabled(&mut fake, "老婆"));
    assert!(!disabled(&mut fake, "老公"));
}

#[test]
fn chinese_inches_and_feet_keep_their_market_sizes() {
    near(convert_unit(UnitCategory::Length, 30.0, "cun", "m"), 1.0);
    near(convert_unit(UnitCategory::Length, 3.0, "zhang", "m"), 10.0);
}

#[test]
fn thirty_currencies_start_from_a_hundred_yuan() {
    let world = World::new();
    world.rates(json!({ "USD": 1.0, "CNY": 7.0 }));
    let mut fake = shown(&world);
    open(&mut fake, Tab::Currency);
    assert_eq!(calculator::currency::CURRENCIES.len(), 30);
    assert_eq!(fake.rows(&page(), "currency.list", 0, 40).len(), 29);
    assert_eq!(fake.plugin().currency_from(), "CNY");
    assert_eq!(input_of(&mut fake, "currency.value").value, "100");
}

#[test]
fn typing_a_currency_downloads_the_rates_and_the_first_error_is_kept() {
    let world = World::new();
    let mut fake = world.offline().start();
    fake.show(&page());
    fake.type_into(&page(), "calc.expr", "1+1");
    assert!(net_calls(&fake).is_empty());
    fake.type_into(&page(), "calc.expr", "100 usd to cny");
    let primary = net_calls(&fake)[0];
    fake.fail(primary, "offline", "the first source is down");
    let fallback = net_calls(&fake)[0];
    fake.fail(fallback, "offline", "the second source is down");
    assert_eq!(fake.plugin().screen.rates_error.as_deref(), Some("the first source is down"));
    assert!(shows(&mut fake, "汇率获取失败"));
}

#[test]
fn the_date_page_explains_workdays_and_caps_them() {
    let world = World::new();
    let mut fake = shown(&world);
    open(&mut fake, Tab::Date);
    assert!(fake.texts(&page()).iter().any(|text| text.contains("不含法定节假日")));
    let at = parse_date("2027-01-15").expect("date");
    assert_eq!(add_workdays(at, 2_000_000), add_workdays(at, 100_000));
    assert_eq!(add_workdays(at, -2_000_000), add_workdays(at, -100_000));
}

#[test]
fn every_tax_bracket_is_right_for_salary_and_bonus() {
    for (taxable, tax) in [
        (36_000.0, 1_080.0),
        (144_000.0, 11_880.0),
        (300_000.0, 43_080.0),
        (420_000.0, 73_080.0),
        (660_000.0, 145_080.0),
        (960_000.0, 250_080.0),
        (1_140_000.0, 331_080.0),
    ] {
        let paid = salary_tax(SalaryInput { salary: taxable / 12.0 + 5_000.0, insurance: 0.0, special: 0.0, bonus: 0.0 });
        assert_eq!(paid.salary_tax, tax, "{taxable}");
    }
    for (bonus, tax) in [
        (36_000.0, 1_080.0),
        (144_000.0, 14_190.0),
        (300_000.0, 58_590.0),
        (420_000.0, 102_340.0),
        (660_000.0, 193_590.0),
        (960_000.0, 328_840.0),
        (1_140_000.0, 497_840.0),
    ] {
        assert_eq!(bonus_tax(bonus), tax, "{bonus}");
    }
    for (bonus, tax) in [
        (36_001.0, 3_390.1),
        (144_001.0, 27_390.2),
        (300_001.0, 72_340.25),
        (420_001.0, 121_590.3),
        (660_001.0, 223_840.35),
        (960_001.0, 416_840.45),
    ] {
        assert_eq!(bonus_tax(bonus), tax, "{bonus}");
    }
}

#[test]
fn loan_amounts_are_in_ten_thousands_and_months_are_rounded() {
    let part = [LoanPart { amount: 1_200.0, rate: 0.0 }];
    assert_eq!(combined_loan(&part, 10.04, RepayMethod::Annuity).first_payment, 10.0);
    assert_eq!(combined_loan(&part, 50.1, RepayMethod::Annuity).first_payment, 0.0);
    near(Some(equal_principal(1_000_000.0, 4.9, 360).monthly_drop), 1_000_000.0 / 360.0 * 0.049 / 12.0);
    let world = World::new();
    let mut fake = shown(&world);
    open(&mut fake, Tab::Loan);
    fake.tap(&page(), "annuity:total");
    let total = annuity(1_000_000.0, 3.1, 360).total_payment;
    assert_eq!(world.copied_text(), Some(format!("{total:.2}")));
}

#[test]
fn hex_numbers_long_integers_and_chinese_decimals() {
    let hex = parse_in_base("0x1f", 16).expect("hex");
    assert_eq!(format_in_base(&hex, 10), "31");
    assert_eq!(to_chinese_lower("3.10").as_deref(), Some("三点一"));
    assert_eq!(to_chinese_digits("3.10").as_deref(), Some("三点一〇"));
    assert_eq!(format_plain(try_eval("12345678901+0").expect("sum"), 10), "12345678901");
}
