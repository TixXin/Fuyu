use app_kernel::{Preferences, Status};
use fuyu_api::{PluginRuntime, SettingKind};
use serde_json::json;

use super::*;
use crate::{Desk, Source, tests::{entry, setting, source::{card, command, offer}, words}};

fn results(known: &Known, lang: Lang, text: &str) -> Vec<NavItem> {
    let mut index = Index::read(known, lang, &SettingsLayout::default()).0;
    index.search(text, known, lang).into_iter().flat_map(|group| group.items).collect()
}

#[test]
fn titles_and_system_fields_win_even_after_rearranging_the_menu() {
    let known = Known::default();
    for lang in [Lang::Zh, Lang::En] {
        let mut layout = SettingsLayout::default();
        let mut index = Index::read(&known, lang, &layout).0;
        for (query, first) in [
            (" behavior ", "behavior"), ("行为", "behavior"), ("behaviorMotion", "motion"),
            ("界面语言", "general|language"), ("App language", "general|language"),
            ("显示浮屿", "general|show-island"), ("Show Fuyu", "general|show-island"),
        ] {
            assert_eq!(index.search(query, &known, lang)[0].items[0].id, first, "{query}");
        }
        let mut file: serde_json::Value = serde_json::from_slice(include_bytes!("../../../../live.json")).unwrap();
        file["labels"]["home"] = json!(["语言", "Language"]);
        layout = SettingsLayout::parse(&serde_json::to_vec(&file).unwrap()).unwrap();
        let mut index = Index::read(&known, lang, &layout).0;
        for query in ["语言", "language"] {
            let groups = index.search(query, &known, lang);
            assert_eq!(groups[0].items[0].id, "general|language");
            assert!(groups.iter().flat_map(|group| &group.items).any(|row| row.id == "home"));
        }
    }
}

#[test]
fn exact_fields_survive_the_limit_and_duplicate_routes_only_count_once() {
    let mut known = Known::default();
    let facts = std::sync::Arc::make_mut(&mut known.facts);
    for i in 0..60 {
        let id = format!("sample/{i}");
        let mut plugin = card(&id, Status::Running);
        plugin.title = words("语言", "Language");
        let mut field = setting("locale", SettingKind::Toggle, json!(false));
        field.title = plugin.title.clone();
        facts.entries.push(entry(&id, vec![field]));
        facts.cards.push(plugin);
    }
    for (lang, query) in [(Lang::Zh, "language"), (Lang::En, "语言")] {
        let rows = results(&known, lang, query);
        assert_eq!(rows[0].id, "general|language");
        assert_eq!(rows.len(), 80);
        assert_eq!(rows.iter().map(|row| &row.id).collect::<HashSet<_>>().len(), 80);
        assert!(rows.iter().any(|row| row.id == "plugin:sample/59|sample/59 locale"));
    }
}

#[test]
fn translated_blocks_follow_the_owner_and_fall_back_when_the_target_disappears() {
    let mut known = Known::default();
    for (id, owner, title) in [
        ("cloud", words("云", "Zen"), words("云端归档", "Cloud archive")),
        ("star", words("星", "Atlas"), words("本地备份", "Local backup")),
    ] {
        let mut source = entry(id, vec![]);
        source.title = owner;
        source.values.blocks.push(serde_json::from_value(json!({
            "id": "same", "kind": "note", "title": title, "target": "shared"
        })).unwrap());
        std::sync::Arc::make_mut(&mut known.facts).entries.push(source);
    }
    std::sync::Arc::make_mut(&mut known.facts).entries.push(entry("shared", vec![]));
    for (lang, query) in [(Lang::Zh, "Cloud archive"), (Lang::En, "云端归档")] {
        let rows = results(&known, lang, query);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].id, "plugin:shared|cloud block same");
    }
    std::sync::Arc::make_mut(&mut known.facts).entries.pop();
    assert_eq!(results(&known, Lang::Zh, "Cloud archive")[0].id, "plugin:cloud|cloud block same");
}

#[test]
fn two_matches_can_point_to_one_switch_and_two_identical_titles_keep_their_context() {
    let mut known = Known::default();
    let mut settings = vec![setting("power", SettingKind::Toggle, json!(false))];
    for key in ["copies", "photos"] {
        let mut child = setting(key, SettingKind::Toggle, json!(false));
        child.title = words(&format!("归档{key}"), &format!("Archive {key}"));
        child.extra.insert("show_if".into(), json!({"key": "power", "is": true}));
        settings.push(child);
    }
    let facts = std::sync::Arc::make_mut(&mut known.facts);
    facts.entries.push(entry("sample", settings));
    facts.pages.push(offer("clipboard"));
    for lang in [Lang::Zh, Lang::En] {
        let mut index = Index::read(&known, lang, &SettingsLayout::default()).0;
        let groups = index.search("archive", &known, lang);
        let children = &groups[0].items;
        assert_eq!(children.len(), 2);
        assert_ne!(children[0].id, children[1].id);
        for row in children {
            assert_eq!(index.target(&row.id), Some("sample power"));
            assert!(row.label.contains("power"));
        }
        let rows = results(&known, lang, "clipboard");
        assert_eq!(rows.len(), 2);
        assert_ne!(rows[0].label, rows[1].label);
    }
}

#[test]
fn match_static_metadata_and_shortcuts_without_searching_private_values() {
    let mut known = Known::default();
    let mut plugin = card("sample", Status::Running);
    plugin.runtime = PluginRuntime::Node;
    std::sync::Arc::make_mut(&mut known.facts).cards.push(plugin);
    let mut dynamic = setting("device", SettingKind::Choice, json!("private-value"));
    dynamic.options = vec![json!({"value": "private-value", "zh": "private-label", "en": "private-label"})];
    dynamic.extra.insert("options_from".into(), json!("devices"));
    let facts = std::sync::Arc::make_mut(&mut known.facts);
    facts.entries.push(entry("sample", vec![
        dynamic, setting("private-field", SettingKind::Password, json!(null)),
        setting("folder", SettingKind::Folder, json!("private-path")),
    ]));
    facts.commands.push(command("launch", "Ctrl+Shift+W"));
    facts.commands.push(command("send", "Cmd+K"));
    assert!(results(&known, Lang::Zh, "private-").is_empty());
    assert_eq!(results(&known, Lang::En, "node device")[0].id, "plugin:sample|sample device");
    assert!(results(&known, Lang::Zh, "rust device").is_empty());
    assert_eq!(results(&known, Lang::Zh, "Ctrl+Shift+W")[0].id, "plugin-keys|command/first launch");
    let displayed = if cfg!(target_os = "macos") { "⌘K" } else { "Win+K" };
    assert_eq!(results(&known, Lang::En, displayed)[0].id, "plugin-keys|command/first send");
}

#[test]
fn items_on_the_island_are_one_change_that_restores_each_of_them() {
    use app_shell_core::bar::items::{Placement, Zone};
    let mut known = Known::default();
    for key in ["a#one", "a#two"] {
        std::sync::Arc::make_mut(&mut known.facts).bar.push(offer(key));
        known.island.bar_items.push(Placement::new(key, Zone::Left));
    }
    let (index, changes) = Index::read(&known, Lang::Zh, &SettingsLayout::default());
    let ids: Vec<_> = changes.iter().flat_map(|group| &group.items).map(|row| row.id.as_ref()).collect();
    assert_eq!(ids, ["home|bar"]);
    assert!(index.can_restore("home|bar"));
    assert_eq!(index.usual("home|bar").len(), 2);
}

#[test]
fn every_field_of_the_old_window_has_a_place_here() {
    let home = tempfile::tempdir().unwrap();
    let desk = Desk::new(Preferences::open(home.path().join("settings.json")).0);
    let known = Known { look: desk.read_look().into(), ..Known::default() };
    let index = Index::read(&known, Lang::Zh, &SettingsLayout::default()).0;
    let now = known.now(Lang::Zh);
    for page in old::all().filter(|page| ![old::GENERAL, old::NOTICES, PLUGINS].contains(&page.id)) {
        for field in page.sections(&now).into_iter().flat_map(|section| section.fields).filter(searchable) {
            assert!(index.fields.keys().any(|(_, key)| *key == field.key), "{} on {}", field.key, page.id);
        }
    }
}

#[test]
fn turning_off_market_auto_update_is_listed_as_changed_and_restorable() {
    let mut known = Known::default();
    std::sync::Arc::make_mut(&mut known.facts).shop = Some(crate::shop::Shop { by_itself: false, ..Default::default() });
    let (index, changes) = Index::read(&known, Lang::Zh, &SettingsLayout::default());
    let id = format!("{}|{}", old::MARKET, crate::fresh::market::BY_ITSELF);
    assert!(changes.iter().flat_map(|group| &group.items).any(|row| row.id == id));
    assert!(index.can_restore(&id));
}
