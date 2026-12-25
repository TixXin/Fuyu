use std::sync::Arc;

use calculator::Calculator;
use calculator::model::{PAGE, TABS, Tab};
use fuyu_contracts_island::{FakeIsland, IslandV1};
use fuyu_plugin::fake::{Fake, assert_texts};
use fuyu_plugin::{Plugin, Surface};

const CARGO: &str = include_str!("../Cargo.toml");

fn page() -> Surface {
    Surface::page(PAGE)
}

#[test]
fn bilingual_texts_match() {
    assert_texts(Calculator::TEXT);
}

#[test]
fn twenty_one_categories_in_fixed_order_and_open_settings_apply() {
    assert_eq!(TABS.len(), 21);
    assert_eq!(TABS[0], Tab::Calc);
    assert_eq!(TABS[1], Tab::Currency);
    assert_eq!(TABS[20], Tab::Power);

    let island = Arc::new(FakeIsland::default());
    let mut fake = Fake::<Calculator>::new()
        .manifest(CARGO)
        .serve::<IslandV1>(island.clone())
        .start();
    fake.show(&page());
    assert!(fake.texts(&page()).contains(&"计算".to_owned()));
    fake.click(&page(), "汇率");
    assert_eq!(fake.plugin().tab, Tab::Currency);

    fake.command("open");
    assert_eq!(island.asked(), [Some(PAGE.to_owned())]);
}

#[test]
fn cannot_hide_all_categories_and_open_on_falls_back_to_first_visible() {
    let all_ids: Vec<&str> = TABS.iter().map(|tab| tab.id()).collect();
    let mut fake = Fake::<Calculator>::new()
        .manifest(CARGO)
        .setting("hidden", all_ids)
        .start();
    fake.show(&page());
    assert!(fake.texts(&page()).contains(&"计算".to_owned()));

    let mut selective = Fake::<Calculator>::new()
        .manifest(CARGO)
        .setting("hidden", vec!["calc", "currency"])
        .setting("openOn", "currency")
        .start();
    selective.show(&page());
    assert!(selective.texts(&page()).contains(&"长度".to_owned()));

    let mut en_fake = Fake::<Calculator>::new()
        .manifest(CARGO)
        .locale("en")
        .system("macos")
        .setting("openOn", "loan")
        .start();
    en_fake.show(&page());
    assert!(en_fake.texts(&page()).contains(&"Mortgage".to_owned()));
    en_fake.click(&page(), "Tax");
    assert!(en_fake.texts(&page()).contains(&"Income tax".to_owned()));
}
