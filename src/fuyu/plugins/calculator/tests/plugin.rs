mod world;

use calculator::currency::{FALLBACK_RATES_URL, RATES_URL};
use calculator::model::{PAGE, PLUGIN_ID, TABS, Tab};
use calculator::source::SOURCE;
use calculator::{Act, Calculator};
use fuyu_contracts_search::source::{Asked, Run, SearchSourceV1, Stop};
use fuyu_plugin::api::{Frame, Inbound, Outbound, PROTOCOL, Start, UserAct};
use fuyu_plugin::fake::assert_texts;
use fuyu_plugin::view::{Action, check};
use fuyu_plugin::{Node, Plugin, Runtime};
use serde_json::json;
use world::{World, look, ok_chunks, page, status_chunks};

#[test]
fn bilingual_texts_match() {
    assert_texts(Calculator::TEXT);
}

#[test]
fn twenty_one_categories_open_settings_and_command_work() {
    assert_eq!(TABS.len(), 21);
    assert_eq!(TABS[0], Tab::Calc);
    assert_eq!(TABS[1], Tab::Currency);
    assert_eq!(TABS[20], Tab::Power);

    let world = World::new();
    let mut fake = world.fake().start();
    fake.show(&page());
    assert!(fake.texts(&page()).contains(&"计算".to_owned()));
    fake.click(&page(), "房贷");
    assert_eq!(fake.plugin().tab, Tab::Loan);

    fake.command("open");
    assert_eq!(world.island.asked(), [Some(PAGE.to_owned())]);

    let all_ids: Vec<&str> = TABS.iter().map(|tab| tab.id()).collect();
    let mut all_hidden = world.fake().setting("hidden", all_ids).start();
    all_hidden.show(&page());
    assert!(all_hidden.texts(&page()).contains(&"计算".to_owned()));

    let mut selective = world
        .fake()
        .setting("hidden", vec!["calc", "currency"])
        .setting("openOn", "currency")
        .start();
    selective.show(&page());
    assert!(selective.texts(&page()).contains(&"长度".to_owned()));

    let mut pinned_open = world.fake().setting("openOn", "loan").start();
    pinned_open.show(&page());
    assert!(pinned_open.texts(&page()).contains(&"商业贷款".to_owned()));
    pinned_open.type_into(&page(), "loan.years", "25");
    assert!(pinned_open.texts(&page()).contains(&"商业贷款".to_owned()));
    assert!(!pinned_open.texts(&page()).contains(&"输入算式或自然语言换算".to_owned()));
    assert_eq!(pinned_open.plugin().tab, Tab::Calc);
}

#[test]
fn calc_page_history_keypad_draft_preservation_and_copy() {
    let world = World::new();
    let mut fake = world.fake().start();
    fake.show(&page());

    assert!(fake.texts(&page()).contains(&"输入算式或自然语言换算".to_owned()));

    fake.type_into(&page(), "calc.expr", "1+");
    assert!(fake.texts(&page()).contains(&"还算不出来".to_owned()));

    fake.submit(&page(), "calc.expr", "(12+9)*2");
    assert_eq!(fake.plugin().field("calc.expr", ""), "42");
    assert_eq!(fake.plugin().history, ["(12+9)*2 = 42"]);

    fake.submit(&page(), "calc.expr", "ans/3");
    assert_eq!(fake.plugin().field("calc.expr", ""), "14");
    assert_eq!(fake.plugin().history[0], "ans/3 = 14");

    fake.submit(&page(), "calc.expr", "5 km to m");
    assert_eq!(fake.plugin().field("calc.expr", ""), "5 km to m");
    assert_eq!(fake.plugin().history[0], "5 km to m = 5000 米");

    fake.type_into(&page(), "calc.expr", "99+");
    fake.click(&page(), "上一条历史");
    assert_eq!(fake.plugin().field("calc.expr", ""), "5 km to m");
    fake.click(&page(), "下一条历史");
    assert_eq!(fake.plugin().field("calc.expr", ""), "99+");

    fake.tap(&page(), "hist:1");
    assert_eq!(fake.plugin().field("calc.expr", ""), "ans/3");

    fake.click(&page(), "清空输入");
    for key in ["7", "+", "8", "="] {
        fake.click(&page(), key);
    }
    assert_eq!(fake.plugin().field("calc.expr", ""), "15");
    fake.click(&page(), "正负号");
    assert_eq!(fake.plugin().field("calc.expr", ""), "-(15)");
    fake.click(&page(), "退格");
    assert_eq!(fake.plugin().field("calc.expr", ""), "-(15");

    fake.type_into(&page(), "calc.expr", "1000+234.5");
    fake.tap(&page(), "ans");
    assert_eq!(world.copied_text().as_deref(), Some("1234.5"));
    assert!(fake.texts(&page()).iter().any(|t| t.contains("1234.5")));

    fake.click(&page(), "清空");
    assert!(fake.plugin().history.is_empty());

    let mut no_keypad = world.fake().setting("keypad", false).start();
    no_keypad.show(&page());
    assert!(!no_keypad.texts(&page()).contains(&"xʸ".to_owned()));
}

#[test]
fn currency_panel_fetches_falls_back_caches_and_paces_large_payload() {
    let world = World::new();
    world.net.answer(status_chunks(503));
    let mut big_usd = serde_json::Map::new();
    big_usd.insert("usd".to_owned(), json!(1.0));
    big_usd.insert("cny".to_owned(), json!(7.2));
    big_usd.insert("eur".to_owned(), json!(0.9));
    for idx in 0..10_000 {
        big_usd.insert(format!("token{idx:04}"), json!(1.23));
    }
    let fallback_body = json!({ "date": "2026-12-08", "usd": big_usd }).to_string();
    assert!(fallback_body.len() > 130_000);
    world.net.answer(ok_chunks(fallback_body));

    let mut fake = world.fake().start();
    fake.show(&page());
    fake.click(&page(), "汇率");

    assert_eq!(world.net.asked().len(), 2);
    assert_eq!(world.net.asked()[0].url, RATES_URL);
    assert_eq!(world.net.asked()[0].total_timeout_ms, 10_000);
    assert_eq!(world.net.asked()[1].url, FALLBACK_RATES_URL);
    assert!(!world.timer.waits().is_empty());

    let texts = fake.texts(&page());
    assert!(texts.iter().any(|t| t.contains("open.er-api.com")));
    assert!(texts.iter().any(|t| t.contains("13.89")));

    fake.click(&page(), "以这个结果为准 · USD 美元");
    assert_eq!(fake.plugin().currency_from(), "USD");
    assert_eq!(fake.plugin().field("currency.value", ""), "13.89");

    fake.click(&page(), "刷新");
    assert_eq!(world.net.asked().len(), 4);
    let offline_texts = fake.texts(&page());
    assert!(
        offline_texts
            .iter()
            .any(|t| t.contains("汇率获取失败 · 汇率更新于"))
    );
    assert!(offline_texts.iter().any(|t| t.contains("100.01")));
}

#[test]
fn unified_search_answers_waits_for_rates_stops_and_runs_pinned_items() {
    let world = World::new();
    let mut fake = world.fake().start();
    assert_eq!(world.search.sources().len(), 1);

    for ignored in ["2024", "vsc", "1/0", "2026-12-23"] {
        look(&mut fake, 1, ignored);
        assert!(world.search.answers().last().expect("ans").items.is_empty(), "{ignored}");
    }

    look(&mut fake, 2, "(3+4)*2");
    let sum = world.search.answers().pop().expect("sum");
    assert_eq!(sum.items[0].item.title, "(3+4)*2 = 14");
    assert_eq!(sum.items[0].score, 1.0);

    world.net.answer(ok_chunks(
        json!({
            "result": "success",
            "time_last_update_unix": 1_700_000_000,
            "rates": { "USD": 1.0, "CNY": 7.0 }
        })
        .to_string(),
    ));
    look(&mut fake, 3, "100 usd to cny");
    let fx = world.search.answers().pop().expect("fx");
    assert_eq!(fx.items[0].item.title, "100 usd to cny = 700.00 CNY");
    assert_eq!(fx.items[0].item.subtitle, "汇率换算 · 回车复制");
    let pinned_id = fx.items[0].item.id.clone();

    fake.emit(
        SearchSourceV1::run(),
        &Run {
            run: 10,
            plugin: PLUGIN_ID.to_owned(),
            source: SOURCE.to_owned(),
            item: pinned_id.clone(),
            title: String::new(),
            action: String::new(),
            text: String::new(),
        },
    );
    assert_eq!(world.copied_text().as_deref(), Some("700.00"));
    assert!(world.search.ran().last().expect("ran").problem.is_none());

    let mut saved = fake.stop();
    saved["rates"]["rates"]["CNY"] = json!(7.5);
    let mut restarted = world.fake().state(saved).locale("en").start();
    restarted.emit(
        SearchSourceV1::asked(),
        &Asked::Stop(Stop { query: 99 }),
    );
    restarted.emit(
        SearchSourceV1::run(),
        &Run {
            run: 11,
            plugin: PLUGIN_ID.to_owned(),
            source: SOURCE.to_owned(),
            item: pinned_id,
            title: String::new(),
            action: String::new(),
            text: String::new(),
        },
    );
    assert_eq!(world.copied_text().as_deref(), Some("750.00"));
}

#[test]
fn all_twenty_one_panels_render_in_zh_en_narrow_empty_and_error_states() {
    for locale in ["zh-CN", "en"] {
        let mut rt = Runtime::<Calculator>::default();
        rt.set_clock(1_800_000_000_000);
        rt.turn(vec![Ok(Inbound::Start(Box::new(Start {
            id: 1,
            protocol: PROTOCOL,
            settings: Default::default(),
            state: None,
            memory: None,
            locale: locale.to_owned(),
            utc_offset_min: 480,
            data_dir: String::new(),
            system: "windows".to_owned(),
        })))]);

        for (idx, tab) in TABS.into_iter().enumerate() {
            rt.turn(vec![Ok(Inbound::Act {
                seq: 100 + idx as u64,
                surface: page(),
                act: UserAct {
                    action: Action::of(&Act::PickTab(tab)),
                    ..UserAct::default()
                },
            })]);

            for (rid, width) in [(200 + idx as u64, 640_u32), (300 + idx as u64, 320_u32)] {
                let out = rt.turn(vec![Ok(Inbound::Render {
                    id: rid,
                    surface: page(),
                    frame: Frame { width, height: 420, dark: true },
                })]);
                let node: Node = out
                    .into_iter()
                    .find_map(|msg| match msg {
                        Outbound::Done { id, body } if id == rid => {
                            serde_json::from_str(body.get()).ok()
                        }
                        _ => None,
                    })
                    .expect("rendered node");
                check(&node).expect("valid tree");
                if let Node::Stack(root) = &node {
                    assert_eq!(root.across, width >= 420, "{locale} {} width={width}", tab.id());
                } else {
                    panic!("expected root stack");
                }
            }
        }
    }

    let world = World::new();
    let mut fake = world.fake().start();
    fake.show(&page());

    fake.click(&page(), "长度");
    fake.click(&page(), "以这个结果为准 · 千米");
    assert_eq!(fake.plugin().unit_of(calculator::units::UnitCategory::Length), "km");
    fake.type_into(&page(), "length.value", "");
    assert!(fake.texts(&page()).contains(&"输入一个数字或算式开始计算".to_owned()));
    fake.type_into(&page(), "length.value", "bad");
    assert!(fake.texts(&page()).contains(&"不是有效的数字".to_owned()));

    fake.click(&page(), "日期");
    fake.click(&page(), "开始设成今天");
    fake.click(&page(), "日期推算");
    fake.type_into(&page(), "date.amount", "2000000");
    assert!(fake.texts(&page()).contains(&"不是有效的数字".to_owned()));
    fake.click(&page(), "年龄");
    fake.type_into(&page(), "date.birth", "2099-01-01");
    assert!(fake.texts(&page()).contains(&"生日晚于今天".to_owned()));
    fake.type_into(&page(), "date.birth", "1990-01-20");
    assert!(fake.texts(&page()).iter().any(|t| t.contains("己巳")));

    fake.click(&page(), "个税");
    fake.type_into(&page(), "tax.bonus", "60000");
    assert!(fake.texts(&page()).iter().any(|t| t.contains("单独计税")));

    fake.click(&page(), "大写");
    assert!(fake.texts(&page()).iter().any(|t| t.contains("壹万贰仟叁佰肆拾伍元陆角柒分")));

    fake.click(&page(), "称呼");
    assert!(fake.texts(&page()).contains(&"奶奶".to_owned()));
    fake.click(&page(), "女");
    assert!(fake.texts(&page()).contains(&"点下面的按钮拼出关系".to_owned()));
    fake.click(&page(), "妈妈");
    fake.click(&page(), "姐姐");
    assert!(fake.texts(&page()).contains(&"姨妈".to_owned()));

    fake.click(&page(), "BMI");
    fake.type_into(&page(), "bmi.height", "170");
    fake.type_into(&page(), "bmi.weight", "71");
    assert!(fake.texts(&page()).contains(&"超重".to_owned()));
    fake.click(&page(), "WHO 标准");
    assert!(fake.texts(&page()).contains(&"正常".to_owned()));

    fake.click(&page(), "进制");
    fake.type_into(&page(), "radix.value", "1.5");
    assert!(fake.texts(&page()).contains(&"不是有效的数字".to_owned()));

    fake.click(&page(), "房贷");
    fake.click(&page(), "组合贷");
    fake.type_into(&page(), "loan.years", "60");
    assert!(fake.texts(&page()).contains(&"不是有效的数字".to_owned()));
}
