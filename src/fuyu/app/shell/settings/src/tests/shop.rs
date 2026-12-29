use app_kernel::Status;
use fuyu_api::PluginRuntime;
use gpui::{Role, TestAppContext};

use super::{
    lock,
    source::{Said, card, facts},
    screen::{has, press, show, show_with, wait},
    words,
};
use crate::{
    Act, Facts, Going, Good, Hitch, Moved, Shop, Stock, Target, good_icon,
    pages::{MARKET, PLUGINS},
};

fn good(id: &str, installed: Option<&str>) -> Good {
    Good {
        runtime: PluginRuntime::Rust,
        id: id.into(),
        title: words(&format!("中{id}"), id),
        summary: words("简介", "About it"),
        notes: words("修了毛病", "Mended"),
        icon: good_icon("puzzle"),
        categories: Vec::new(),
        publisher: "ann".into(),
        official: false,
        version: "2.0.0".into(),
        size: 700_000,
        needs: Vec::new(),
        installed: installed.map(str::to_owned),
        can_update: installed.is_some_and(|version| version != "2.0.0"),
        moved: None,
        beta: false,
        has_beta: true,
        going: None,
        hitch: None,
    }
}

fn stocked(goods: Vec<Good>) -> Facts {
    let shop = Shop { stock: Stock::Ready, goods, by_itself: true, ..Shop::default() };
    Facts { shop: Some(shop), ..facts() }
}

#[gpui::test]
fn a_plugin_is_installed_and_updated_from_the_market(cx: &mut TestAppContext) {
    let fresh = Good { runtime: PluginRuntime::Node, ..good("fresh", None) };
    let goods = vec![good("have", Some("2.0.0")), fresh, good("old", Some("1.0.0"))];
    let (told, _, cx) = show_with(cx, stocked(goods), Target::Page(MARKET), 980.0);
    assert!(!has(cx, "This version cannot run Node plugins yet"));
    assert!(!has(cx, "Download Node to run this plugin"));
    press(cx, Role::Tab, "List");
    assert!(has(cx, "ann · 1.0.0 → 2.0.0"));
    assert!(!has(cx, "have: Update") && !has(cx, "have: Install"));
    press(cx, Role::Button, "fresh: Install");
    press(cx, Role::Button, "old: Update");
    let put = |id: &str| Said::Act(id.into(), Act::Put { also_moved: false });
    assert_eq!(told.take(), [put("fresh"), put("old")]);
}

#[gpui::test]
fn the_switches_and_the_button_reach_the_market(cx: &mut TestAppContext) {
    let (told, _, cx) = show_with(cx, stocked(vec![good("have", Some("2.0.0"))]), Target::Page(MARKET), 980.0);
    press(cx, Role::Button, "Market settings");
    wait(cx);
    press(cx, Role::Switch, "Update plugins automatically");
    press(cx, Role::Button, "Look for new ones");
    press(cx, Role::Button, "Close");
    wait(cx);
    press(cx, Role::Tab, "List");
    press(cx, Role::Button, "have: Details");
    assert!(has(cx, "Mended"));
    press(cx, Role::Switch, "Betas as well");
    assert_eq!(told.take(), [Said::ByItself(false), Said::Check, Said::Betas("have".into(), true)]);
}

#[gpui::test]
fn a_plugin_somebody_else_signs_now_asks_twice(cx: &mut TestAppContext) {
    let moved = Good { moved: Some(Moved::Signer), ..good("first", Some("1.0.0")) };
    let (told, shown, cx) = show_with(cx, stocked(vec![moved]), Target::Page(MARKET), 980.0);
    press(cx, Role::Button, "first: Update");
    assert!(told.take().is_empty());
    wait(cx);
    press(cx, Role::Button, "Press again to update anyway");
    assert_eq!(told.take(), [Said::Act("first".into(), Act::Put { also_moved: true })]);
    shown.update_in(cx, |shown, window, cx| shown.visit(Target::Page(PLUGINS), window, cx));
    cx.run_until_parked();
    assert!(has(cx, "Enabled · first") && !has(cx, "first: Update"));
}

#[gpui::test]
fn it_says_how_far_it_is_and_what_went_wrong(cx: &mut TestAppContext) {
    let going = Good { going: Some(Going::Downloading(0.4)), ..good("one", None) };
    let stuck = Good { hitch: Some(Hitch::NotTrusted), ..good("two", None) };
    let (told, shown, cx) = show_with(cx, stocked(vec![going, stuck]), Target::Page(MARKET), 420.0);
    press(cx, Role::Tab, "List");
    assert!(has(cx, "Downloading"));
    assert!(has(cx, "It does not match its signature and was not used"));
    if let Some(shop) = &mut lock(&told.facts).shop {
        *shop = Shop { stock: Stock::TooOld, hitch: Some(Hitch::Offline), ..Shop::default() };
    }
    press(cx, Role::Button, "Market settings");
    press(cx, Role::Button, "Look for new ones");
    shown.update_in(cx, |shown, _, cx| shown.reload(cx));
    cx.run_until_parked();
    assert!(has(cx, "The market has not been read yet"));
    assert!(has(cx, "The market could not be reached. Fuyu tries again by itself"));
}

#[gpui::test]
fn the_page_of_installed_plugins_says_what_a_node_plugin_is_missing(cx: &mut TestAppContext) {
    let mut second = card("second", Status::Broken { why: Status::NODE_UNAVAILABLE.into() });
    second.runtime = PluginRuntime::Node;
    let facts = Facts { cards: vec![card("first", Status::Running), second], ..facts() };
    let (_, _, cx) = show_with(cx, facts, Target::Page(PLUGINS), 980.0);
    assert!(has(cx, "second · Node plugin · About it · Needs Node"));
}

#[gpui::test]
fn without_a_market_the_page_still_explains_what_is_missing(cx: &mut TestAppContext) {
    let (_, _, cx) = show(cx, Target::Page(MARKET), 980.0);
    assert!(has(cx, "The market has not been read yet"));
}

#[test]
fn a_picture_that_is_not_one_is_left_out() {
    assert!(good_icon("puzzle").is_some() && good_icon("<svg/>").is_some());
    assert!(good_icon("C:\\a.svg").is_none() && good_icon("").is_none());
}
