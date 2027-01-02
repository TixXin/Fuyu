use serde_json::{Value, json};

use super::{Island, changed, language};

#[test]
fn settings_left_as_they_were_bring_nothing() {
    let old = json!({
        "expandTrigger": "preview", "hoverExpandDelayMs": 0, "collapseMode": "leave", "pageCollapseModes": {},
        "panelWidth": 800, "maxPanelHeight": 320, "pageSizes": {}, "collapsedWidthMode": "fixed",
        "collapsedFixedWidth": 220, "islandMotion": "unified", "islandMotionSpeed": 1.5, "themeMode": "dark",
        "darkBackgroundColor": "#030303", "darkInkColor": "", "accentMode": "default", "accentColor": "#74d6ff",
        "fontFamily": "system", "fontScale": 100, "autoTuck": false, "gameAutoTuck": true,
        "maximizedAutoTuck": false, "browserAutoTuck": false, "appAutoTuck": true, "gameModeApps": [],
        "tuckLipHeight": 0, "previewSources": ["agent", "music", "meeting", "todo", "unread", "timer"],
        "previewEmptyAction": "clock", "previewLayout": "single", "previewRotate": true,
        "previewChipContext": true, "previewAutoExpandMs": 0,
    });
    assert_eq!(changed(&old, &json!({ "order": [], "hidden": [] })), Island::default());
    assert_eq!(changed(&Value::Null, &Value::Null), Island::default());
}

#[test]
fn old_defaults_that_now_differ_are_preserved() {
    let old = json!({
        "expandTrigger": "hover", "collapsedWidthMode": "auto", "collapsedFixedWidth": 480,
        "collapsedHeightPreset": "standard", "islandMotionSpeed": 1, "previewEmptyAction": "summary",
        "appearanceMode": "classic", "opacity": 100, "panelFade": false,
    });
    let got = changed(&old, &Value::Null);
    assert_eq!(
        Value::Object(got.island),
        json!({
            "trigger": "hover", "bar_mode": "auto", "bar_fixed_width": 480.0, "bar_height": 38.0,
            "motion": { "speed": 1.0 }, "peek": { "empty": "summary" },
        })
    );
    assert_eq!(
        Value::Object(got.look),
        json!({ "material": "solid", "opacity": 1.0, "fade": false })
    );
    let solid = changed(&json!({ "appearanceMode": "solid" }), &Value::Null);
    assert_eq!(Value::Object(solid.look), json!({ "material": "solid", "opacity": 1.0 }));
}

#[test]
fn a_value_that_makes_no_sense_is_left_behind() {
    let old = json!({
        "expandTrigger": "shake", "hoverExpandDelayMs": 9_000, "hoverCollapseDelayMs": "soon", "panelWidth": 100,
        "pageCollapseModes": { "todo": "never", "nothing": "manual" }, "pageSizes": { "music": { "width": 900 } },
        "islandMotion": "grow", "islandBounce": 3, "autoTuckSeconds": 0, "themeMode": "dark",
        "darkBackgroundColor": "red", "accentMode": "pick", "accentColor": "#12345", "fontScale": 400,
        "fontFamily": "installed", "installedFontName": "  ", "gameModeApps": [{ "process": "", "action": "tuck" }, { "process": "a.exe", "action": "eat" }],
        "expandStartPageId": "nothing", "gameAutoTuck": "yes",
    });
    assert_eq!(changed(&old, &json!({ "order": ["nothing"], "names": { "todo": "" } })), Island::default());
}

#[test]
fn only_the_shade_in_use_lends_its_colours() {
    let old = json!({
        "themeMode": "system", "darkBackgroundColor": "#101010", "lightBackgroundColor": "#eeeeee", "darkInkColor": "#ffffff",
    });
    assert_eq!(Value::Object(changed(&old, &Value::Null).look), json!({ "shade": "system" }));
    let old = json!({ "themeMode": "light", "darkBackgroundColor": "#101010", "lightBackgroundColor": "#eeeeee", "lightInkColor": "#202020" });
    assert_eq!(Value::Object(changed(&old, &Value::Null).look), json!({ "shade": "light", "base": 0xee_eeee, "ink": 0x20_2020 }));
}

#[test]
fn switching_off_one_scene_keeps_the_others_as_they_stood() {
    let got = changed(&json!({ "gameAutoTuck": false, "browserAutoTuck": true }), &Value::Null);
    assert_eq!(got.island["scenes"], json!({ "tucks_in": ["browser", "apps"] }));
}

#[test]
fn the_system_accent_and_a_built_in_face_come_over() {
    let old = json!({ "accentMode": "windows", "accentColor": "#123456", "fontFamily": "serif" });
    assert_eq!(Value::Object(changed(&old, &Value::Null).look), json!({ "accent_from_system": true, "face": "serif" }));
    let old = json!({ "fontFamily": "custom", "customFontId": "abc123" });
    assert_eq!(Value::Object(changed(&old, &Value::Null).look), json!({ "custom_font": "abc123" }));
}

#[test]
fn only_a_language_that_was_chosen_comes_over() {
    assert_eq!(language(Some("zh-CN")), Some("chinese"));
    assert_eq!(language(Some("en")), Some("english"));
    for never_chosen in [None, Some(""), Some("zh"), Some("fr")] {
        assert_eq!(language(never_chosen), None, "{never_chosen:?}");
    }
}

#[test]
fn see_through_and_dimming_come_over_as_shares() {
    let old = json!({
        "opacity": 80, "islandOpacity": 60, "idleDim": true, "idleDimSeconds": 90, "idleDimOpacity": 20,
        "pulseBrightness": 110, "darkPulseColor": "#ff6b3d", "lightPulseColor": "#c8431b",
    });
    assert_eq!(
        Value::Object(changed(&old, &Value::Null).look),
        json!({
            "opacity": 0.8, "island_opacity": 0.6,
            "idle_dim": true, "idle_dim_seconds": 90.0, "idle_dim_opacity": 0.2,
        })
    );
}

#[test]
fn the_trackpad_tap_and_the_desktop_switch_come_over_only_where_they_were_changed() {
    let old = json!({ "hoverHaptic": true, "hoverHapticStrength": "strong", "notchRingSpaceSwitch": false, "notchRingSpaceNumber": false });
    assert_eq!(
        Value::Object(changed(&old, &Value::Null).mac),
        json!({ "hover_haptic": true, "hover_haptic_strength": "strong", "space_sweep": false, "space_number": false })
    );
    let usual = json!({ "hoverHaptic": false, "hoverHapticStrength": "light", "notchRingSpaceSwitch": true, "notchRingSpaceNumber": true });
    assert_eq!(changed(&usual, &Value::Null), Island::default());
    let odd = json!({ "hoverHaptic": "yes", "hoverHapticStrength": "heavy", "notchRingSpaceSwitch": 0, "notchRingSpaceNumber": null });
    assert_eq!(changed(&odd, &Value::Null), Island::default());
}

#[test]
fn the_hover_preview_keeps_its_order_and_what_was_left_out() {
    let old = json!({
        "expandTrigger": "preview", "previewSources": ["music", "clock", "music", "nothing", "agent"], "previewEmptyAction": "hide",
        "previewLayout": "dual", "previewRotate": false, "previewChipContext": false, "previewAutoExpandMs": 1_500,
    });
    let peek = json!({
        "order": ["@fuyu/music", "@fuyu/world-clock", "@fuyu/agents"],
        "hidden": ["@fuyu/calendar", "@fuyu/todos", "@fuyu/messages", "@fuyu/timer"],
        "empty": "hide", "layout": "dual", "rotates": false, "follows_item": false,
    });
    let brought = changed(&old, &Value::Null).island;
    assert_eq!(Value::Object(brought), json!({ "peek_auto_expand_ms": 1_500.0, "peek": peek }));
}

#[test]
fn places_on_the_bar_move_to_the_new_names_and_the_rest_are_kept() {
    let old = json!({ "version": 1, "items": [
        { "id": "bar-clock", "zone": "left" },
        { "id": "usage:claude", "zone": "right", "hidden": true },
        { "id": "usage:codex", "zone": "center" },
        { "id": "usage:gemini", "zone": "right" },
        { "id": "music", "zone": "right", "shelf": true },
        { "id": "status-light", "zone": "left" },
        { "id": "plugin:someone:thing", "zone": "right", "hidden": true },
        { "id": "mail", "zone": "top" },
        { "zone": "left" },
    ] });
    assert_eq!(
        super::bar::changed(&old),
        Some(json!([
            { "id": "@fuyu/world-clock#clock", "zone": "left", "hidden": false, "in_more": false },
            { "id": "@fuyu/agent-usage#bar", "zone": "center", "hidden": false, "in_more": false },
            { "id": "@fuyu/music#playing", "zone": "right", "hidden": false, "in_more": true },
            { "id": "status-light", "zone": "left", "hidden": false, "in_more": false },
            { "id": "plugin:someone:thing", "zone": "right", "hidden": true, "in_more": false },
        ]))
    );
}

#[test]
fn a_bar_never_arranged_brings_nothing() {
    for old in [Value::Null, json!({ "version": 2, "items": [{ "id": "music", "zone": "left" }] }), json!({ "version": 1, "items": [] })] {
        assert_eq!(super::bar::changed(&old), None, "{old}");
    }
}

#[test]
fn old_glass_becomes_the_nearest_material() {
    for (backdrop, blur, material) in [("native", 24, "frosted"), ("native", 12, "liquid"), ("wallpaper", 22, "matte"), ("none", 24, "clear")] {
        let old = json!({ "appearanceMode": "liquidGlass", "glassBackdrop": backdrop, "glassBlur": blur, "glassIntensity": 38, "opacity": 80 });
        assert_eq!(Value::Object(changed(&old, &Value::Null).look), json!({ "material": material, "opacity": 0.38 }));
    }
}

#[test]
fn an_old_panel_fade_comes_over_with_the_floor_of_its_own_look() {
    let mut old = json!({
        "panelFade": true, "panelFadeStart": 35, "panelFadeEnd": 90, "panelFadeFloor": 80, "panelFadeFloorGlass": 15,
        "panelFadeCurve": "easeOut", "panelFadeTint": "custom", "panelFadeTintColor": "#102030", "panelFadeScope": "all",
    });
    let mut fade = json!({
        "fade": true, "fade_start": 0.35, "fade_end": 0.9, "fade_floor": 0.8, "fade_curve": "early", "fade_color": 0x10_2030, "fade_bar": true,
    });
    assert_eq!(Value::Object(changed(&old, &Value::Null).look), fade);
    old["appearanceMode"] = json!("liquidGlass");
    (fade["fade_floor"], fade["material"], fade["opacity"]) = (json!(0.15), json!("frosted"), json!(0.25));
    assert_eq!(Value::Object(changed(&old, &Value::Null).look), fade);
    old["panelFade"] = json!(false);
    assert_eq!(changed(&old, &Value::Null).look.get("fade"), Some(&Value::Bool(false)));
}

#[test]
fn home_agents_market_pages_icons_and_fixed_start_guard_come_over() {
    let old = json!({ "expandStartPage": "fixed", "expandStartPageId": "agents" });
    let pages = json!({
        "version": 1,
        "order": ["panel:fuyu", "agents", "@fuyu/stock"],
        "hidden": ["agents"],
        "icons": {
            "panel:fuyu": "star",
            "agents": "bot",
            "@fuyu/stock": "book-open",
            "todo": "image:abc123",
            "music": "jellyfish"
        },
        "names": { "panel:fuyu": "Home", "agents": "AI" },
        "placement": { "agents": "left" }
    });
    let got = changed(&old, &pages).island;
    assert_eq!(got["start"], "fixed");
    assert_eq!(got["fixed_page"], "@fuyu/agents#main");
    assert_eq!(
        got["layout"],
        json!({
            "order": ["fuyu#home", "@fuyu/agents#main", "@fuyu/stock#main"],
            "hidden": ["@fuyu/agents#main"],
            "icons": { "fuyu#home": "star", "@fuyu/agents#main": "bot", "@fuyu/stock#main": "book-open" },
            "names": { "fuyu#home": "Home", "@fuyu/agents#main": "AI" },
            "docks": { "@fuyu/agents#main": "left" }
        })
    );

    let dangling = changed(&json!({ "expandStartPage": "fixed", "expandStartPageId": "missing" }), &Value::Null).island;
    assert!(dangling.get("start").is_none());
    assert!(dangling.get("fixed_page").is_none());

    let newer = json!({ "version": 2, "order": ["todo"] });
    assert!(changed(&Value::Null, &newer).island.get("layout").is_none());
}

#[test]
fn session_count_maps_to_agents_status_and_visible_usage_keeps_its_own_position() {
    let old = json!({ "version": 1, "items": [
        { "id": "usage:claude", "zone": "right", "hidden": true },
        { "id": "bar-clock", "zone": "left" },
        { "id": "usage:codex", "zone": "center" },
        { "id": "session-count", "zone": "right", "hidden": true }
    ] });
    assert_eq!(
        super::bar::changed(&old),
        Some(json!([
            { "id": "@fuyu/world-clock#clock", "zone": "left", "hidden": false, "in_more": false },
            { "id": "@fuyu/agent-usage#bar", "zone": "center", "hidden": false, "in_more": false },
            { "id": "@fuyu/agents#status", "zone": "right", "hidden": true, "in_more": false }
        ]))
    );
}
