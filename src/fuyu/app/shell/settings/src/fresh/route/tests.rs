use std::sync::Arc;

use app_kernel::Preferences;
use app_kit::{Spec, Theme, form::{FormEvent, FormTyped, Value}};
use gpui::{Entity, TestAppContext, VisualTestContext};

use super::*;
use crate::{
    fresh::OpenFresh,
    pages::{LOOK, NETWORK},
    proxy,
    tests::{lock, source::{Said, Told, facts}},
};

fn field(page: &'static str, plugin: Option<&str>, key: &str) -> (String, Option<String>) {
    let Stop { page, key } = stop(&Target::Field { page, plugin: plugin.map(str::to_owned), key: key.into() });
    (page, key.map(|key| key.to_string()))
}

#[test]
fn an_old_page_is_turned_into_the_page_that_took_it_over() {
    assert_eq!(stop(&Target::Overview).page, pages::ENTRY);
    assert_eq!(stop(&Target::Page(LOOK)).page, LOOK);
    assert_eq!(stop(&Target::Page("theme")).page, LOOK);
    assert_eq!(stop(&Target::Page(pages::MATERIAL)).page, pages::MATERIAL);
    assert_eq!(stop(&Target::Page(crate::fresh::backup::PAGE)).page, crate::fresh::backup::PAGE);
    assert_eq!(stop(&Target::Page("no such page")).page, pages::ENTRY);
    assert_eq!(stop(&Target::Plugin("a/b".into())).page, pages::plugin_page("a/b"));
    assert_eq!(stop(&Target::Plugin(deputy::KEY.into())).page, PROVIDERS);
}

#[test]
fn a_setting_keeps_its_name_on_the_page_it_moved_to() {
    for key in ["look/font", "look/font_scale"] {
        assert_eq!(field(LOOK, None, key), (pages::TEXT.to_owned(), Some(key.to_owned())));
    }
    for (key, page) in [
        ("look/opacity", pages::MATERIAL), ("look/base", pages::COLORS), ("look/fade_floor", pages::FADE), ("look/material", LOOK),
    ] {
        assert_eq!(field(LOOK, None, key), (page.to_owned(), Some(key.to_owned())));
    }
    assert_eq!(field("bar", None, "island/screen"), (pages::PLACE.to_owned(), Some("island/screen".to_owned())));
    assert_eq!(field("opening", None, "island/collapse_by_page.a").0, pages::CLOSING);
    assert_eq!(field(PLUGINS, Some("a/b"), "size"), (pages::plugin_page("a/b"), Some(spec::key("a/b", "size").to_string())));
    assert_eq!(field(PLUGINS, Some("a/b"), "block act"), (pages::plugin_page("a/b"), Some(spec::key("a/b", "block act").to_string())));
    assert_eq!(field(SHORTCUTS, Some("a/b"), "open"), (pages::PLUGIN_KEYS.to_owned(), Some(commands::key("a/b", "open").to_string())));
    assert_eq!(field(PLUGINS, Some("a/b"), "").1, None);
}

#[test]
fn only_a_page_that_needs_a_plugin_waits_for_one() {
    assert_eq!(needs_plugin(&Target::Plugin("a/b".into())), Some("a/b"));
    assert_eq!(needs_plugin(&Target::Plugin(deputy::KEY.into())), None);
    assert_eq!(needs_plugin(&Target::Field { page: MARKET, plugin: Some("a/b".into()), key: String::new() }), None);
    assert_eq!(needs_plugin(&Target::Page(SHORTCUTS)), None);
}

type Shown<'a> = (Arc<Told>, Entity<FreshSettings>, &'a mut VisualTestContext);

fn opened<'a>(folder: &std::path::Path, cx: &'a mut TestAppContext) -> Shown<'a> {
    let source = Arc::new(Told::default());
    *lock(&source.facts) = facts();
    let given = OpenFresh { source: source.clone(), kept: Preferences::open(folder.join("settings.json")).0, island: None };
    cx.update(|cx| app_kit::install(Theme::new(&Spec::default()), cx));
    let (view, cx) = cx.add_window_view(move |window, cx| FreshSettings::new(given, window, cx));
    cx.run_until_parked();
    (source, view, cx)
}

fn asked(view: &Entity<FreshSettings>, target: Target, cx: &mut VisualTestContext) -> (String, Option<String>) {
    view.update_in(cx, |view, window, cx| view.visit(target, window, cx));
    cx.run_until_parked();
    view.read_with(cx, |view, _| {
        let note = view.problem.as_ref().inspect(|problem| assert!(problem.is_note));
        (view.at.to_string(), note.map(|note| note.what.to_string()))
    })
}

#[gpui::test]
fn a_plugin_that_is_not_there_leads_to_the_market_and_says_so(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (_, view, cx) = opened(folder.path(), cx);
    let lang = view.update(cx, |_, cx| Theme::of(cx).lang);
    assert_eq!(asked(&view, Target::Plugin("first".into()), cx), (pages::plugin_page("first"), None));
    assert_eq!(asked(&view, Target::Plugin("gone".into()), cx), (MARKET.to_owned(), Some(Word::NoSuchPlugin.text(lang).to_owned())));
}

#[gpui::test]
fn a_setting_that_waits_for_another_one_leads_to_that_one(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (_, view, cx) = opened(folder.path(), cx);
    let lang = view.update(cx, |_, cx| Theme::of(cx).lang);
    let field = |key: &str| Target::Field { page: NETWORK, plugin: None, key: key.into() };
    assert_eq!(asked(&view, field("proxy/mode"), cx), (NETWORK.to_owned(), None));
    assert_eq!(asked(&view, field("proxy/port"), cx), (NETWORK.to_owned(), Some(Word::TurnOnFirst.text(lang).to_owned())));
    assert_eq!(asked(&view, field("nothing/like/this"), cx).1, Some(Word::NotShown.text(lang).to_owned()));
}

#[gpui::test]
fn what_is_still_being_typed_is_part_of_the_proxy_that_is_saved(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (source, view, cx) = opened(folder.path(), cx);
    asked(&view, Target::Page(NETWORK), cx);
    view.update_in(cx, |view, window, cx| {
        view.topic_event(&FormEvent::Change { key: "proxy/mode".into(), value: Value::Text("manual".into()) }, window, cx);
        view.topic_event(&FormEvent::Change { key: "proxy/host".into(), value: Value::Text("127.0.0.1".into()) }, window, cx);
        let form = view.form.clone();
        view.note_typed(&form, &FormTyped { key: "proxy/port".into(), value: Some(Value::Text("1234".into())) }, window, cx);
        view.go(LOOK.into(), window, cx);
        view.go(NETWORK.into(), window, cx);
        view.topic_event(&FormEvent::Press(proxy::SAVE.into()), window, cx);
    });
    cx.run_until_parked();
    let saved = source.take().into_iter().find_map(|said| if let Said::Proxy(proxy) = said { Some(proxy) } else { None }).unwrap();
    assert_eq!((saved.host.as_str(), saved.port), ("127.0.0.1", Some(1234)));
}

#[gpui::test]
fn market_auto_update_opens_options_and_curve_points_unfold_and_menu_stays_on_tabs(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (_, view, cx) = opened(folder.path(), cx);
    view.update_in(cx, |view, window, cx| {
        assert_eq!(view.menu_target(pages::HOME.into()), pages::ENTRY);
        view.go(pages::BEHAVIOR.into(), window, cx);
        assert_eq!(view.menu_target(pages::HOME.into()), pages::BEHAVIOR);
        view.go(crate::pages::GENERAL.into(), window, cx);
        assert_eq!(view.menu_target(pages::HOME.into()), pages::ENTRY);
        view.go(MARKET.into(), window, cx);
        view.wanted = Some(crate::fresh::market::BY_ITSELF.into());
        view.point_wanted(window, cx);
        assert!(view.options);
        view.go(pages::MOTION.into(), window, cx);
        assert!(!view.curves_open);
        view.wanted = Some("island/motion.open_bend".into());
        view.point_wanted(window, cx);
        assert!(view.curves_open);
        assert!(view.is_card_pointed("island/motion.open_bend"));
    });
}

#[gpui::test]
fn restore_show_island_and_look_keep_sync_immediately(cx: &mut TestAppContext) {
    use crate::Source;
    let folder = tempfile::tempdir().unwrap();
    let kept = Preferences::open(folder.path().join("settings.json")).0;
    let source = Arc::new(crate::Desk::new(kept.clone()));
    assert_eq!(source.set_island_shown_from(true, false), crate::GeneralSave::Saved);
    let given = OpenFresh { source: source.clone(), kept, island: None };
    cx.update(|cx| app_kit::install(Theme::new(&Spec::default()), cx));
    let (view, cx) = cx.add_window_view(move |window, cx| FreshSettings::new(given, window, cx));
    cx.run_until_parked();
    view.update_in(cx, |view, window, cx| {
        assert!(view.known.island_off);
        assert!(view.topic_change(crate::fresh::general::SHOW, &Value::Flag(true), window, cx));
        assert!(!view.known.island_off);
        assert!(view.known.keep("look/font_scale", &Value::Number(110.0)).is_some());
        assert_eq!(view.known.look.shown.font_scale, 1.1);
    });
    cx.run_until_parked();
    assert!(!source.island_off());
}

fn shop_good(id: &str, official: bool, runtime: fuyu_api::PluginRuntime) -> crate::shop::Good {
    crate::shop::Good {
        runtime,
        id: id.into(),
        title: fuyu_api::Words::new("计时器".into(), "Timer".into()),
        summary: fuyu_api::Words::new("同名的插件".into(), "Same-titled plugin".into()),
        notes: fuyu_api::Words::default(),
        icon: None,
        categories: Vec::new(),
        publisher: if official { "Fuyu" } else { "Bob" }.into(),
        official,
        version: "1.0.0".into(),
        size: 100,
        needs: Vec::new(),
        part_of: None,
        company: Default::default(),
        bundle: None,
        web_window: None,
        native_page: None,
        installed: None,
        can_update: false,
        moved: None,
        beta: false,
        has_beta: false,
        pictures: Vec::new(),
        going: None,
        hitch: None,
    }
}

#[gpui::test]
fn offering_a_missing_plugin_opens_that_exact_id_even_when_titles_match(cx: &mut TestAppContext) {
    use app_kit::Lang;
    use gpui::{px, size};
    use crate::{shop::{Shop, Stock}, tests::screen::nodes};
    for lang in [Lang::Zh, Lang::En] {
        for market_view in ["split", "compact"] {
            let folder = tempfile::tempdir().unwrap();
            let source = Arc::new(Told::default());
            let mut initial = facts();
            initial.shop = Some(Shop {
                stock: Stock::Ready,
                goods: vec![
                    shop_good("@alice/timer", true, fuyu_api::PluginRuntime::Rust),
                    shop_good("@bob/timer", false, fuyu_api::PluginRuntime::Node),
                ],
                ..Shop::default()
            });
            *lock(&source.facts) = initial;
            let kept = Preferences::open(folder.path().join("settings.json")).0;
            kept.set("settings-market-view", &market_view).unwrap();
            let given = OpenFresh { source: source.clone(), kept, island: None };
            cx.update(|cx| app_kit::install(Theme::new(&Spec { lang, ..Spec::default() }), cx));
            let (view, cx) = cx.add_window_view(move |window, cx| FreshSettings::new(given, window, cx));
            cx.simulate_resize(size(px(1100.0), px(900.0)));
            cx.simulate_accessibility_activation();
            cx.run_until_parked();
            let title = if lang == Lang::Zh { "计时器" } else { "Timer" };
            assert_eq!(
                asked(&view, Target::Plugin("@bob/timer".into()), cx),
                (MARKET.to_owned(), Some(Word::NotInstalled.text(lang).replace("{}", title)))
            );
            let tree = nodes(cx);
            assert!(tree.iter().any(|node| node.role() == gpui::Role::Label && node.label() == Some("@bob/timer")));
            assert!(!tree.iter().any(|node| node.role() == gpui::Role::Label && node.label() == Some("@alice/timer")));
            view.read_with(cx, |view, _| {
                let width = view.list_width.now();
                assert_eq!(view.market.detail_view(width).and_then(|(_, id)| id).as_deref(), Some("@bob/timer"));
            });
            if market_view == "split" {
                view.update_in(cx, |view, window, cx| view.go(crate::pages::GENERAL.into(), window, cx));
                cx.simulate_resize(size(px(500.0), px(900.0)));
                cx.run_until_parked();
                assert_eq!(
                    asked(&view, Target::Plugin("@bob/timer".into()), cx),
                    (MARKET.to_owned(), Some(Word::NotInstalled.text(lang).replace("{}", title)))
                );
                let _ = nodes(cx);
                view.read_with(cx, |view, _| {
                    let width = view.list_width.now();
                    assert_eq!(view.market.detail_view(width).and_then(|(_, id)| id).as_deref(), Some("@bob/timer"));
                });
                cx.simulate_resize(size(px(1100.0), px(900.0)));
                let _ = nodes(cx);
            }
            assert_eq!(
                asked(&view, Target::Plugin("@nobody/missing".into()), cx),
                (MARKET.to_owned(), Some(Word::NoSuchPlugin.text(lang).to_owned()))
            );
            view.read_with(cx, |view, _| {
                let width = view.list_width.now();
                assert_eq!(view.market.detail_view(width).and_then(|(_, id)| id), None);
            });
        }
    }
}

fn cross_plugin_facts(gate_on: bool, include_host: bool) -> crate::Facts {
    use app_kernel::Status;
    use fuyu_api::{PluginRuntime, SettingKind, SettingsBlock, Words};
    use serde_json::json;
    use crate::{Command, tests::{entry, setting, source::card}};

    let mut jia_card = card("@a/jia", Status::Running);
    jia_card.runtime = PluginRuntime::Rust;
    jia_card.title = Words::new("同名".into(), "Same".into());
    let mut yi_card = card("@b/yi", Status::Running);
    yi_card.runtime = PluginRuntime::Node;
    yi_card.title = Words::new("同名".into(), "Same".into());

    let mut gate = setting("gate", SettingKind::Toggle, json!(false));
    gate.title = Words::new("前置开关".into(), "Gate".into());
    let mut result_setting = setting("status", SettingKind::Text, json!("ok"));
    result_setting.title = Words::new("结果状态".into(), "Result status".into());

    let mut jia_entry = entry("@a/jia", vec![gate, result_setting]);
    jia_entry.title = jia_card.title.clone();
    jia_entry.values.insert("gate".into(), json!(gate_on));
    let block: SettingsBlock = serde_json::from_value(json!({
        "id": "act",
        "kind": "action",
        "title": {"zh": "某动作", "en": "Run act"},
        "command": "act",
        "result_from": "status",
        "target": "@b/yi",
        "show_if": [{"key": "gate", "is": true}]
    })).unwrap();
    jia_entry.values.blocks.push(block);

    let mut yi_entry = entry("@b/yi", Vec::new());
    yi_entry.title = yi_card.title.clone();

    let mut cards = vec![jia_card];
    let mut entries = vec![jia_entry];
    if include_host {
        cards.push(yi_card);
        entries.push(yi_entry);
    }
    let command = Command {
        plugin: "@a/jia".into(),
        plugin_title: Words::new("同名".into(), "Same".into()),
        id: "act".into(),
        title: Words::new("某动作".into(), "Run act".into()),
        hint: Words::default(),
        key: String::new(),
        usual: String::new(),
        held_by: None,
        not_free: None,
    };
    crate::Facts { cards, entries, commands: vec![command], ..crate::Facts::default() }
}

#[test]
fn attached_action_ranks_ahead_of_shortcuts_merges_result_and_matches_host_terms() {
    use app_kit::Lang;
    use crate::{SettingsLayout, fresh::{known::Known, pages::Index}};

    let known = Known { facts: Arc::new(cross_plugin_facts(true, true)), ..Known::default() };
    for (lang, exact, host_query, runtime_query) in [
        (Lang::Zh, "某动作", "@b/yi 某动作", "Node 某动作"),
        (Lang::En, "Run act", "@b/yi Run act", "Node Run act"),
    ] {
        let (mut index, _) = Index::read(&known, lang, &SettingsLayout::default(), &Default::default());
        let results = index.search(exact);
        let first = &results[0].items[0];
        assert_eq!(first.id, format!("{}|@a/jia block act", pages::plugin_page("@b/yi")));
        let on_host: Vec<_> = results.iter().flat_map(|s| &s.items)
            .filter(|item| pages::page_of(&item.id) == pages::plugin_page("@b/yi")).collect();
        assert_eq!(on_host.len(), 1);

        for query in [host_query, runtime_query] {
            let found = index.search(query);
            assert!(found.iter().flat_map(|s| &s.items).any(|item| {
                item.id == format!("{}|@a/jia block act", pages::plugin_page("@b/yi"))
            }), "query {query:?} missed attached action");
        }
    }

    let hidden = Known { facts: Arc::new(cross_plugin_facts(false, true)), ..Known::default() };
    let (mut index, _) = Index::read(&hidden, Lang::En, &SettingsLayout::default(), &Default::default());
    let results = index.search("Run act");
    let gated = results.iter().flat_map(|s| &s.items)
        .find(|item| item.id == format!("{}|@a/jia block act", pages::plugin_page("@a/jia")))
        .expect("hidden action should be searchable");
    assert_eq!(index.target(&gated.id), Some("@a/jia gate"));
}

#[gpui::test]
fn attached_action_routes_through_field_target_stale_redirect_and_host_removal(cx: &mut TestAppContext) {
    use app_kit::Lang;

    let folder = tempfile::tempdir().unwrap();
    let source = Arc::new(Told::default());
    *lock(&source.facts) = cross_plugin_facts(true, true);
    let given = OpenFresh { source: source.clone(), kept: Preferences::open(folder.path().join("settings.json")).0, island: None };
    cx.update(|cx| app_kit::install(Theme::new(&Spec { lang: Lang::En, ..Spec::default() }), cx));
    let (view, cx) = cx.add_window_view(move |window, cx| FreshSettings::new(given, window, cx));
    cx.run_until_parked();

    assert_eq!(
        asked(&view, Target::Field { page: PLUGINS, plugin: Some("@b/yi".into()), key: "@a/jia block act".into() }, cx),
        (pages::plugin_page("@b/yi"), None)
    );
    assert_eq!(
        asked(&view, Target::Field { page: PLUGINS, plugin: Some("@a/jia".into()), key: "block act".into() }, cx),
        (pages::plugin_page("@b/yi"), None)
    );

    *lock(&source.facts) = cross_plugin_facts(false, true);
    view.update_in(cx, |view, window, cx| {
        view.go(crate::GENERAL.into(), window, cx);
        view.reload(cx);
    });
    cx.run_until_parked();
    assert_eq!(
        asked(&view, Target::Field { page: PLUGINS, plugin: Some("@b/yi".into()), key: "@a/jia block act".into() }, cx),
        (pages::plugin_page("@a/jia"), Some(Word::TurnOnFirst.text(Lang::En).to_owned()))
    );
    view.update_in(cx, |view, window, cx| view.step(true, window, cx));
    view.read_with(cx, |view, _| assert_eq!(view.at, crate::GENERAL));

    assert_eq!(
        asked(&view, Target::Field { page: PLUGINS, plugin: Some("@a/jia".into()), key: "block act".into() }, cx),
        (pages::plugin_page("@a/jia"), Some(Word::TurnOnFirst.text(Lang::En).to_owned()))
    );
    view.update_in(cx, |view, window, cx| view.step(true, window, cx));
    view.read_with(cx, |view, _| assert_eq!(view.at, crate::GENERAL));

    view.update_in(cx, |view, window, cx| {
        let stale: SharedString = format!("{}|@a/jia block act", pages::plugin_page("@b/yi")).into();
        view.follow_search_for_test(stale, window, cx);
    });
    cx.run_until_parked();
    view.read_with(cx, |view, _| assert_eq!(view.at, pages::plugin_page("@a/jia")));
    view.update_in(cx, |view, window, cx| view.step(true, window, cx));
    view.read_with(cx, |view, _| assert_eq!(view.at, crate::GENERAL));

    *lock(&source.facts) = cross_plugin_facts(true, false);
    view.update_in(cx, |view, _, cx| view.reload(cx));
    cx.run_until_parked();
    view.update_in(cx, |view, window, cx| {
        let stale: SharedString = format!("{}|@a/jia block act", pages::plugin_page("@b/yi")).into();
        view.follow_search_for_test(stale, window, cx);
    });
    cx.run_until_parked();
    view.read_with(cx, |view, _| assert_eq!(view.at, pages::plugin_page("@a/jia")));
}
