mod world;

use std::panic::{AssertUnwindSafe, catch_unwind};

use calculator::chinese::{to_chinese_digits, to_chinese_lower, to_chinese_upper, to_rmb_upper};
use calculator::dates::parse_date;
use calculator::kinship::Atom;
use calculator::lunar::lunar_of;
use calculator::model::{TABS, Tab};
use calculator::units::UnitCategory;
use calculator::{Act, Calculator};
use fuyu_plugin::fake::{Fake, LOCALES};
use serde_json::json;
use world::{World, act, open, page, set, status_chunks};

const HAN_IN_ENGLISH: &str = "英文界面出现汉字";

fn audit(fake: &mut Fake<Calculator>, computed: &[String]) {
    let Err(panic) = catch_unwind(AssertUnwindSafe(|| fake.audit(&page()))) else {
        return;
    };
    let report = panic.downcast_ref::<String>().cloned().unwrap_or_default();
    let issues: Vec<&str> = report.lines().filter(|line| line.starts_with("- ")).collect();
    assert!(!issues.is_empty(), "{report}");
    for issue in issues {
        let is_computed = computed.iter().any(|text| issue.ends_with(&format!("（文字：\"{text}\"）")));
        assert!(issue.contains(HAN_IN_ENGLISH) && is_computed, "{report}");
    }
}

fn numerals(source: &str) -> Vec<String> {
    [to_rmb_upper(source), to_chinese_upper(source), to_chinese_lower(source), to_chinese_digits(source)]
        .into_iter()
        .flatten()
        .collect()
}

fn lunar(date: &str) -> Vec<String> {
    let lunar = lunar_of(parse_date(date).expect("date")).expect("lunar");
    vec![format!("{} {} {}", lunar.year_name, lunar.month, lunar.day)]
}

fn start(world: &World, locale: &str) -> Fake<Calculator> {
    world.rates(json!({ "USD": 1.0, "CNY": 7.0, "EUR": 0.9, "JPY": 150.0 }));
    let mut fake = world.fake().locale(locale).start();
    fake.show(&page());
    fake
}

#[test]
fn calculate_page_passes_the_audit_when_empty_wrong_and_filled() {
    for locale in LOCALES {
        let world = World::new();
        let mut fake = start(&world, locale);
        audit(&mut fake, &[]);
        fake.type_into(&page(), "calc.expr", "1+");
        audit(&mut fake, &[]);
        fake.submit(&page(), "calc.expr", "(12+9)*2");
        fake.submit(&page(), "calc.expr", "123456.789*987654.321");
        fake.submit(&page(), "calc.expr", "100 usd to cny");
        audit(&mut fake, &[]);
        fake.tap(&page(), "ans");
        audit(&mut fake, &[]);
        act(&mut fake, Act::ClearHistory);
        fake.type_into(&page(), "calc.expr", "5 km to mi");
        audit(&mut fake, &[]);
    }
}

#[test]
fn every_unit_page_passes_the_audit_when_filled_empty_and_wrong() {
    for locale in LOCALES {
        let world = World::new();
        let mut fake = start(&world, locale);
        for tab in TABS.into_iter().filter(|&tab| UnitCategory::from_tab(tab).is_some()) {
            open(&mut fake, tab);
            let key = format!("{}.value", tab.id());
            for value in ["123456789.5", "12*3", "", "bad"] {
                set(&mut fake, &key, value);
                audit(&mut fake, &[]);
            }
        }
    }
}

#[test]
fn currency_page_passes_the_audit_while_loading_failed_offline_and_filled() {
    for locale in LOCALES {
        let world = World::new();
        let mut waiting = world.offline().locale(locale).start();
        waiting.show(&page());
        open(&mut waiting, Tab::Currency);
        audit(&mut waiting, &[]);
        open(&mut waiting, Tab::Calc);
        waiting.type_into(&page(), "calc.expr", "100 usd to cny");
        audit(&mut waiting, &[]);
        while let Some(id) = waiting.calls().iter().find(|call| call.service == "net/v1").map(|call| call.id) {
            waiting.fail(id, "offline", "no network");
        }
        audit(&mut waiting, &[]);
        open(&mut waiting, Tab::Currency);
        let asked: Vec<u64> = waiting.calls().iter().map(|call| call.id).collect();
        for id in asked {
            waiting.fail(id, "offline", "no network");
        }
        while let Some(id) = waiting.calls().iter().find(|call| call.service == "net/v1").map(|call| call.id) {
            waiting.fail(id, "offline", "no network");
        }
        audit(&mut waiting, &[]);

        let world = World::new();
        let mut fake = start(&world, locale);
        open(&mut fake, Tab::Currency);
        audit(&mut fake, &[]);
        world.net.answer(status_chunks(503));
        world.net.answer(status_chunks(503));
        act(&mut fake, Act::RefreshRates);
        audit(&mut fake, &[]);
        for value in ["", "bad", "12*3"] {
            set(&mut fake, "currency.value", value);
            audit(&mut fake, &[]);
        }
    }
}

#[test]
fn date_tax_and_loan_pages_pass_the_audit_in_every_state() {
    for locale in LOCALES {
        let world = World::new();
        let mut fake = start(&world, locale);
        open(&mut fake, Tab::Date);
        for (from, to) in [("2027-01-01", "2027-03-05"), ("", "2027-03-05"), ("2027-02-30", "x")] {
            set(&mut fake, "date.from", from);
            set(&mut fake, "date.to", to);
            audit(&mut fake, &[]);
        }
        set(&mut fake, "date.mode", "add");
        for (step, amount) in [("days", "100"), ("workdays", "5"), ("months", "-3"), ("days", ""), ("days", "2000000")] {
            set(&mut fake, "date.step", step);
            set(&mut fake, "date.amount", amount);
            audit(&mut fake, &[]);
        }
        set(&mut fake, "date.mode", "age");
        for birth in ["2000-01-01", "1990-01-20"] {
            set(&mut fake, "date.birth", birth);
            audit(&mut fake, &lunar(birth));
        }
        for birth in ["", "nope"] {
            set(&mut fake, "date.birth", birth);
            audit(&mut fake, &[]);
        }
        set(&mut fake, "date.birth", "2099-01-01");
        audit(&mut fake, &lunar("2099-01-01"));

        open(&mut fake, Tab::Tax);
        audit(&mut fake, &[]);
        set(&mut fake, "tax.bonus", "60000");
        audit(&mut fake, &[]);
        for salary in ["", "bad", "1000*30"] {
            set(&mut fake, "tax.salary", salary);
            audit(&mut fake, &[]);
        }

        open(&mut fake, Tab::Loan);
        for kind in ["commercial", "fund", "combo"] {
            set(&mut fake, "loan.kind", kind);
            for years in ["30", "", "60"] {
                set(&mut fake, "loan.years", years);
                audit(&mut fake, &[]);
            }
        }
    }
}

#[test]
fn numeral_radix_kinship_and_bmi_pages_pass_the_audit_in_every_state() {
    for locale in LOCALES {
        let world = World::new();
        let mut fake = start(&world, locale);
        open(&mut fake, Tab::Upper);
        audit(&mut fake, &numerals("12345.67"));
        set(&mut fake, "upper.value", "12*3");
        audit(&mut fake, &numerals("36"));
        for value in ["", "bad"] {
            set(&mut fake, "upper.value", value);
            audit(&mut fake, &[]);
        }

        open(&mut fake, Tab::Radix);
        for value in ["255", "123456789012345678901234567890", "", "1.5"] {
            set(&mut fake, "radix.value", value);
            audit(&mut fake, &[]);
        }

        open(&mut fake, Tab::Kinship);
        audit(&mut fake, &[]);
        act(&mut fake, Act::KinshipClear);
        audit(&mut fake, &[]);
        for atom in [Atom::F, Atom::Ob, Atom::S, Atom::W, Atom::F, Atom::M] {
            act(&mut fake, Act::KinshipAppend(atom));
            audit(&mut fake, &[]);
        }

        open(&mut fake, Tab::Bmi);
        for weight in ["65", "90", "45", "", "bad"] {
            set(&mut fake, "bmi.weight", weight);
            audit(&mut fake, &[]);
        }
    }
}

#[test]
fn the_first_box_of_each_page_takes_the_focus() {
    let world = World::new();
    let mut fake = start(&world, "en");
    let expected = [
        (Tab::Calc, "calc.expr"),
        (Tab::Length, "length.value"),
        (Tab::Currency, "currency.value"),
        (Tab::Date, "date.from"),
        (Tab::Tax, "tax.salary"),
        (Tab::Loan, "loan.commercial"),
        (Tab::Upper, "upper.value"),
        (Tab::Radix, "radix.value"),
        (Tab::Bmi, "bmi.height"),
    ];
    for (tab, key) in expected {
        open(&mut fake, tab);
        assert!(world::input_of(&mut fake, key).autofocus, "{key}");
    }
    open(&mut fake, Tab::Loan);
    set(&mut fake, "loan.kind", "fund");
    assert!(world::input_of(&mut fake, "loan.fund").autofocus);
    open(&mut fake, Tab::Date);
    assert!(!world::input_of(&mut fake, "date.to").autofocus);
    open(&mut fake, Tab::Calc);
    let expression = world::input_of(&mut fake, "calc.expr");
    assert!(expression.history);
    assert!(!expression.escape_leaves);
    assert_eq!(expression.send, fuyu_plugin::view::SendWhen::Every);
    assert_eq!(expression.max_chars, 200);
}
