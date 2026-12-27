use fuyu_api::{BlockKind, Point};
use fuyu_command::{docs, manifest_of};
use serde_json::{Value, json};

#[test]
fn settings_lookup_keeps_the_index_and_other_topics_separate() {
    let index = docs(None).unwrap();
    assert_eq!(index.lines().filter(|line| *line == "settings.page/v2").count(), 1);
    let help = docs(Some("settings.page/v2")).unwrap();
    assert_eq!(docs(Some("settings.page")).unwrap(), help);
    for part in [
        "Point::Settings", "Plugin::view(", "points.Settings", "cx.redraw(&surface)",
        "cx.redraw(surface)", "RowsRequest<'_>", "fuyu plugin check", "sdk/examples/settings-view",
    ] {
        assert!(help.contains(part), "missing {part}");
    }
    let error = docs(Some("settings.page/v99")).unwrap_err();
    assert!(error.0.contains("settings.page/v99") && error.0.contains("fuyu plugin docs"));
    for (topic, expected) in [
        ("plugin-window/v1", "mac_menu_item"),
        ("IslandV1", "open_window"),
        ("timer", "TimerV1"),
        ("island.page", "Point::IslandPage"),
    ] {
        let other = docs(Some(topic)).unwrap();
        assert!(other.contains(expected), "{topic}");
        assert!(!other.contains("sdk/examples/settings-view"), "{topic}");
    }
}

#[test]
fn both_languages_offer_a_point_a_view_and_a_grouped_preview() {
    let help = docs(Some("settings.page/v2")).unwrap();
    for (language, runtime) in [("toml", "rust"), ("json", "node")] {
        let mut kinds = Vec::new();
        for snippet in help.split("```").skip(1).step_by(2) {
            let Some((tag, body)) = snippet.split_once('\n') else { continue };
            if tag.trim() != language { continue; }
            let fields = if language == "toml" {
                let cargo: Value = toml::from_str(body).unwrap();
                cargo["package"]["metadata"]["fuyu"].clone()
            } else {
                let package: Value = serde_json::from_str(body).unwrap();
                package["fuyu"].clone()
            };
            assert_eq!(fields["runtime"], runtime);
            let mut base = json!({
                "id": "@sample/label", "icon": "assets/icon.svg",
                "title": { "zh": "标签", "en": "Label" },
                "summary": { "zh": "预览", "en": "Preview" }
            });
            base.as_object_mut().unwrap().extend(fields.as_object().unwrap().clone());
            let package = json!({ "version": "0.1.0", "license": "MIT", "metadata": { "fuyu": base } });
            let manifest = manifest_of(&package).unwrap();
            assert_eq!(manifest.settings_problems(), Vec::<String>::new());
            let [point] = manifest.points.as_slice() else { panic!("expected one settings point") };
            assert_eq!(point.kind, Point::Settings);
            assert_eq!(point.id, "sample");
            let Some(block) = manifest.settings_blocks.first() else {
                assert!(manifest.settings.is_empty());
                kinds.push(None);
                continue;
            };
            assert_eq!(manifest.settings_blocks.len(), 1);
            assert_eq!(block.view_id, point.id);
            assert!(block.height.is_some() && block.fallback.is_some());
            if block.kind == BlockKind::Preview {
                let field = &manifest.settings[0];
                assert_eq!(field.key, "caption");
                assert_eq!(block.watch, [field.key.as_str()]);
                assert_eq!(block.section, manifest.settings_groups[0].id);
                assert_eq!(field.details().unwrap().section, block.section);
            }
            kinds.push(Some(block.kind));
        }
        for expected in [None, Some(BlockKind::View), Some(BlockKind::Preview)] {
            assert!(kinds.contains(&expected), "{language}: missing {expected:?}");
        }
    }
}
