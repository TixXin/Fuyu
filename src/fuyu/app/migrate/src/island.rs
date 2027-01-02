mod bar;
mod scenes;

use std::io;

use serde_json::{Map, Value, json};

use crate::{legacy, old::Install};

const SETTINGS: &str = "fuyu-settings";
const PAGES: &str = "fuyu-island-pages";
const LOCALE: &str = "fuyu-locale";
const BAR_ITEMS: &str = "fuyu-collapsed-items";
const MOTIONS: [(&str, &str); 11] = [
    ("unified", "unified"),
    ("pop", "pop"),
    ("lively", "lively"),
    ("spring", "spring"),
    ("snappy", "snappy"),
    ("soft", "soft"),
    ("unfold", "unfold"),
    ("smooth", "smooth"),
    ("fast", "fast"),
    ("bouncy", "bouncy"),
    ("none", "still"),
];
const PAGE_OF: [(&str, &str); 10] = [
    ("todo", "todos"),
    ("calendar", "calendar"),
    ("music", "music"),
    ("clipboard", "clipboard-history"),
    ("screenshots", "screenshot"),
    ("shelf", "file-shelf"),
    ("translation", "translation"),
    ("timer", "timer"),
    ("qq", "messages"),
    ("agents", "agents"),
];
const PREVIEWS: [(&str, &str); 7] = [
    ("agent", "agents"),
    ("music", "music"),
    ("meeting", "calendar"),
    ("todo", "todos"),
    ("unread", "messages"),
    ("timer", "timer"),
    ("clock", "world-clock"),
];

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Island {
    pub island: Map<String, Value>,
    pub look: Map<String, Value>,
    pub mac: Map<String, Value>,
    pub language: Option<&'static str>,
}

pub fn read_language(install: &Install) -> io::Result<Option<&'static str>> {
    let keys = legacy::host_settings(install, &[LOCALE])?;
    Ok(language(keys.as_ref().and_then(|keys| keys.get(LOCALE)).map(String::as_str)))
}

pub fn read(install: &Install) -> io::Result<Option<Island>> {
    let Some(keys) = legacy::host_settings(install, &[SETTINGS, PAGES, LOCALE, BAR_ITEMS])? else { return Ok(None) };
    let language = language(keys.get(LOCALE).map(String::as_str));
    let mut brought = changed(&legacy::object(&keys, SETTINGS)?, &legacy::object(&keys, PAGES)?);
    brought.island.extend(bar::changed(&legacy::object(&keys, BAR_ITEMS)?).map(|items| ("bar_items".to_owned(), items)));
    Ok(Some(Island { language, ..brought }))
}

fn flag(old: &Value, key: &str, usual: bool) -> Option<Value> {
    old[key].as_bool().filter(|now| *now != usual).map(Value::from)
}

fn within(value: &Value, least: f64, most: f64) -> Option<f64> {
    value.as_f64().filter(|number| (least..=most).contains(number))
}

fn number(old: &Value, key: &str, usual: f64, least: f64, most: f64) -> Option<Value> {
    within(&old[key], least, most).filter(|now| *now != usual).map(Value::from)
}

fn named(value: &Value, names: &[(&str, &str)]) -> Option<Value> {
    let value = value.as_str()?;
    names.iter().find(|(old, _)| *old == value).map(|(_, new)| Value::from(*new))
}

fn choice(old: &Value, key: &str, usual: &str, names: &[(&str, &str)]) -> Option<Value> {
    named(&old[key], names).filter(|_| old[key] != usual)
}

fn same<const COUNT: usize>(names: [&'static str; COUNT]) -> [(&'static str, &'static str); COUNT] {
    names.map(|name| (name, name))
}

fn kept<const COUNT: usize>(pairs: [(&str, Option<Value>); COUNT]) -> Map<String, Value> {
    pairs.into_iter().filter_map(|(key, value)| Some((key.to_owned(), value?))).collect()
}

fn some(map: Map<String, Value>) -> Option<Value> {
    (!map.is_empty()).then_some(Value::Object(map))
}

fn page(id: &str) -> Option<String> {
    if id == "panel:fuyu" {
        return Some("fuyu#home".to_owned());
    }
    if let Some((_, plugin)) = PAGE_OF.iter().find(|(old, _)| *old == id) {
        return Some(format!("@fuyu/{plugin}#main"));
    }
    app_kernel::is_plugin_id(id).then(|| format!("{id}#main"))
}

fn page_icon(value: &Value) -> Option<Value> {
    let icon = value.as_str()?;
    let valid = !icon.is_empty()
        && icon.len() <= 40
        && !matches!(icon, "text" | "jellyfish")
        && icon.split('-').all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit()));
    valid.then(|| Value::from(icon))
}

fn by_page(old: &Value, entry: impl Fn(&Value) -> Option<Value>) -> Option<Value> {
    let entries = old.as_object()?.iter();
    some(entries.filter_map(|(id, value)| Some((page(id)?, entry(value)?))).collect())
}

fn size(width: &Value, height: &Value, least: f64) -> Option<Value> {
    let width = within(width, 480.0, 7_680.0)?;
    let height = within(height, least, 4_320.0)?;
    Some(json!({ "width": width, "height": height }))
}

fn panel(old: &Value) -> Option<Value> {
    let or = |key: &str, usual: f64| match &old[key] {
        Value::Null => json!(usual),
        value => value.clone(),
    };
    size(&or("panelWidth", 800.0), &or("maxPanelHeight", 320.0), 320.0).filter(|size| *size != json!({ "width": 800.0, "height": 320.0 }))
}

fn bar_height(old: &Value) -> Option<Value> {
    match old["collapsedHeightPreset"].as_str()? {
        "compact" => Some(json!(30.0)),
        "standard" => Some(json!(38.0)),
        "tall" => Some(json!(44.0)),
        _ => None,
    }
}

fn layout(pages: &Value) -> Option<Value> {
    if pages.get("version").is_some_and(|version| version != 1) {
        return None;
    }
    let ids = |value: &Value| {
        let found: Vec<_> = value.as_array()?.iter().filter_map(|id| page(id.as_str()?)).collect();
        (!found.is_empty()).then(|| json!(found))
    };
    some(kept([
        ("order", ids(&pages["order"])),
        ("hidden", ids(&pages["hidden"])),
        ("icons", by_page(&pages["icons"], page_icon)),
        ("names", by_page(&pages["names"], |name| name.as_str().filter(|name| !name.trim().is_empty()).map(Value::from))),
        ("docks", by_page(&pages["placement"], |dock| named(dock, &same(["top", "left", "right"])))),
    ]))
}

fn peek(old: &Value) -> Option<Value> {
    let named_here = |plugin: &str| json!(format!("@fuyu/{plugin}"));
    let mut chosen: Vec<&str> = Vec::new();
    for source in old["previewSources"].as_array().into_iter().flatten() {
        let known = PREVIEWS.iter().find(|(name, _)| source == name);
        if let Some((_, plugin)) = known.filter(|(_, plugin)| !chosen.contains(plugin)) {
            chosen.push(plugin);
        }
    }
    let usual = PREVIEWS[..6].iter().map(|(_, plugin)| plugin);
    let changed = old["previewSources"].is_array() && !chosen.iter().eq(usual);
    let left_out = PREVIEWS.iter().map(|(_, plugin)| *plugin).filter(|plugin| !chosen.contains(plugin));
    let all = |plugins: Vec<Value>| (changed && !plugins.is_empty()).then(|| json!(plugins));
    some(kept([
        ("hidden", all(left_out.map(named_here).collect())),
        ("order", all(chosen.iter().map(|plugin| named_here(plugin)).collect())),
        ("empty", choice(old, "previewEmptyAction", "clock", &same(["summary", "clock", "hide"]))),
        ("layout", choice(old, "previewLayout", "single", &same(["single", "dual"]))),
        ("rotates", flag(old, "previewRotate", true)),
        ("follows_item", flag(old, "previewChipContext", true)),
    ]))
}

fn island(old: &Value, pages: &Value) -> Map<String, Value> {
    let collapses = same(["leave", "outside", "manual"]);
    let motion = kept([
        ("preset", choice(old, "islandMotion", "unified", &MOTIONS)),
        ("bounce", choice(old, "islandBounce", "regular", &same(["subtle", "regular", "bouncy"]))),
        ("speed", number(old, "islandMotionSpeed", 1.5, 0.5, 2.0)),
    ]);
    let tuck = kept([
        ("idle_seconds", number(old, "autoTuckSeconds", 120.0, 1.0, 3_600.0)),
        ("retracts", flag(old, "autoTuckRetract", true)),
        ("retract_delay_ms", number(old, "autoTuckRetractDelayMs", 500.0, 0.0, 3_000.0)),
        ("shows_messages", flag(old, "revealOnMessage", true)),
        ("touched", choice(old, "tuckedHoverAction", "reveal", &[("reveal", "shows"), ("expand", "opens")])),
        ("touch_delay_ms", number(old, "tuckedHoverDelayMs", 150.0, 0.0, 1_000.0)),
        ("style", choice(old, "tuckStyle", "edge", &same(["edge", "line", "hidden"]))),
        ("lip_height", number(old, "tuckLipHeight", 0.0, 2.0, 14.0)),
        ("lip_width", number(old, "tuckLipWidth", 0.0, 80.0, 340.0)),
    ]);
    let fixed = old["expandStartPageId"].as_str().and_then(page).map(Value::from);
    let start = choice(old, "expandStartPage", "last", &same(["home", "last", "fixed", "active"]))
        .filter(|mode| *mode != "fixed" || fixed.is_some());
    let mut island = kept([
        ("trigger", choice(old, "expandTrigger", "preview", &same(["click", "hover", "preview"]))),
        ("peek_auto_expand_ms", number(old, "previewAutoExpandMs", 0.0, 1_000.0, 2_500.0)),
        ("open_delay_ms", number(old, "hoverExpandDelayMs", 0.0, 0.0, 1_000.0)),
        ("close_delay_ms", number(old, "hoverCollapseDelayMs", 0.0, 0.0, 2_000.0)),
        ("hover_takes_keyboard", flag(old, "hoverTakesKeyboard", false)),
        ("opens_for_files", flag(old, "shelfExpandOnDrop", true)),
        ("collapse", choice(old, "collapseMode", "leave", &collapses)),
        ("collapse_by_page", by_page(&old["pageCollapseModes"], |mode| named(mode, &collapses))),
        ("panel", panel(old)),
        ("page_sizes", by_page(&old["pageSizes"], |own| size(&own["width"], &own["height"], 240.0))),
        ("same_size_everywhere", flag(old, "sharePageSize", false)),
        ("corner_radius", number(old, "islandCornerRadius", 24.0, 0.0, 60.0)),
        ("bar_height", bar_height(old)),
        ("bar_mode", choice(old, "collapsedWidthMode", "fixed", &same(["auto", "fixed", "strip"]))),
        ("bar_width_extra", number(old, "collapsedWidthExtra", 0.0, -60.0, 7_340.0)),
        ("bar_fixed_width", number(old, "collapsedFixedWidth", 220.0, 220.0, 7_680.0)),
        ("bar_strip_percent", number(old, "collapsedStripPercent", 85.0, 50.0, 100.0)),
        ("shows_more", flag(old, "collapsedOverflowMore", true)),
        ("shows_name", flag(old, "showTitle", false)),
        ("shows_text", flag(old, "showCollapsedText", true)),
        ("text_align", choice(old, "collapsedTextAlign", "left", &same(["left", "center"]))),
        ("start", start),
        ("fixed_page", fixed),
        ("hover_switch", flag(old, "hoverSwitchPage", false)),
        ("hover_switch_delay_ms", number(old, "hoverSwitchDelayMs", 0.0, 0.0, 1_000.0)),
        ("wheel_switch", flag(old, "wheelSwitchPage", false)),
        ("wheel_modifier", choice(old, "panelWheelSwitchModifiers", "off", &[("off", "off"), ("Alt", "alt"), ("Ctrl", "ctrl"), ("Shift", "shift")])),
        ("arrows", flag(old, "pageArrows", true)),
        ("arrow_keys", flag(old, "pageArrowKeys", true)),
        ("swipe", flag(old, "pageSwipe", true)),
        ("screen", choice(old, "islandMonitor", "primary", &same(["primary", "cursor", "foreground"]))),
    ]);
    let groups = [("motion", some(motion)), ("tuck", some(tuck)), ("scenes", some(scenes::changed(old))), ("layout", layout(pages)), ("peek", peek(old))];
    island.extend(kept(groups));
    island
}

fn color(value: &Value) -> Option<u32> {
    let digits = value.as_str()?.strip_prefix('#')?;
    let whole = digits.len() == 6 && digits.bytes().all(|byte| byte.is_ascii_hexdigit());
    u32::from_str_radix(digits, 16).ok().filter(|_| whole)
}

fn colored(old: &Value, key: &str, usual: &str) -> Option<Value> {
    color(&old[key]).filter(|now| Some(*now) != color(&json!(usual))).map(Value::from)
}

fn look(old: &Value) -> Map<String, Value> {
    let (background, ink) = match old["themeMode"].as_str().unwrap_or("dark") {
        "light" => (Some(("lightBackgroundColor", "#f2f2f5")), Some("lightInkColor")),
        "dark" => (Some(("darkBackgroundColor", "#030303")), Some("darkInkColor")),
        _ => (None, None),
    };
    let share = |key: &str, usual: f64, least: f64, most: f64| {
        within(&old[key], least, most).filter(|now| *now != usual).map(|now| json!(now / 100.0))
    };
    let is_glass = old["appearanceMode"] == "liquidGlass";
    let material = match old["appearanceMode"].as_str() {
        Some("liquidGlass") => Some(match old["glassBackdrop"].as_str().unwrap_or("native") {
            "none" => "clear",
            "wallpaper" => "matte",
            _ if old["glassBlur"].as_f64().is_some_and(|blur| blur < 18.0) => "liquid",
            _ => "frosted",
        }),
        Some("classic" | "solid") => Some("solid"),
        _ => None,
    };
    let opacity = if is_glass {
        Some(json!((old["glassIntensity"].as_f64().unwrap_or(25.0) / 100.0).clamp(0.2, 1.0)))
    } else if material == Some("solid") {
        Some(json!(within(&old["opacity"], 50.0, 100.0).unwrap_or(100.0) / 100.0))
    } else {
        share("opacity", 35.0, 50.0, 100.0)
    };
    let is_onyx = old["uiSkin"] == "onyx" && old["panelFade"].is_null();
    let fades = is_onyx || old["panelFade"] == true;
    let fade = if fades {
        Some(Value::from(true))
    } else if old["panelFade"] == false {
        Some(Value::from(false))
    } else {
        None
    };
    let faded = |key: &str, usual: f64, least: f64| {
        fades.then(|| json!((old[key].as_f64().unwrap_or(usual) / 100.0).clamp(least, 1.0)))
    };
    let floor = if is_glass { ("panelFadeFloorGlass", 40.0) } else { ("panelFadeFloor", 100.0) };
    let fade_color = match old["themeMode"].as_str() {
        Some("light") => ("panelFadeTintColorLight", 0xf5_f8ff),
        _ => ("panelFadeTintColor", 0x18_1b23),
    };
    let tinted = fades && (is_onyx || old["panelFadeTint"] == "custom");
    let installed = old["installedFontName"]
        .as_str()
        .map(str::trim)
        .filter(|name| !name.is_empty() && name.chars().count() <= 120 && old["fontFamily"] == "installed");
    kept([
        ("shade", choice(old, "themeMode", "dark", &same(["dark", "light", "system"]))),
        ("accent_from_system", (old["accentMode"] == "windows").then_some(Value::from(true))),
        ("accent", color(&old["accentColor"]).filter(|_| old["accentMode"] == "pick").map(Value::from)),
        ("base", background.and_then(|(key, usual)| colored(old, key, usual))),
        ("ink", ink.and_then(|key| color(&old[key])).map(Value::from)),
        ("face", choice(old, "fontFamily", "system", &same(["pixel", "rounded", "serif", "mono"]))),
        ("font", installed.map(Value::from)),
        ("custom_font", old["customFontId"].as_str().filter(|id| !id.is_empty() && id.len() <= 80 && old["fontFamily"] == "custom").map(Value::from)),
        ("font_scale", share("fontScale", 100.0, 85.0, 125.0)),
        ("material", material.map(Value::from)),
        ("opacity", opacity),
        ("fade", fade),
        ("fade_start", faded("panelFadeStart", 45.0, 0.0).map(|start| json!(start.as_f64().unwrap_or(0.45).min(0.9)))),
        ("fade_end", faded("panelFadeEnd", 96.0, 0.1)),
        ("fade_floor", faded(floor.0, floor.1, 0.0)),
        ("fade_curve", fades.then(|| match old["panelFadeCurve"].as_str() {
            Some("linear") => json!("even"),
            Some("easeIn") => json!("late"),
            Some("easeOut") => json!("early"),
            _ => json!("smooth"),
        })),
        ("fade_toward", choice(old, "panelFadeDirection", "auto", &same(["auto", "down", "up"])).filter(|_| fades)),
        ("fade_color", tinted.then(|| Value::from(color(&old[fade_color.0]).unwrap_or(fade_color.1)))),
        ("fade_bar", fades.then(|| Value::from(matches!(old["panelFadeScope"].as_str(), Some("expandedAndCollapsed" | "all"))))),
        ("island_opacity", share("islandOpacity", 100.0, 20.0, 100.0)),
        ("idle_dim", flag(old, "idleDim", false)),
        ("idle_dim_seconds", number(old, "idleDimSeconds", 30.0, 1.0, 3_600.0)),
        ("idle_dim_opacity", share("idleDimOpacity", 35.0, 5.0, 90.0)),
    ])
}

fn mac(old: &Value) -> Map<String, Value> {
    kept([
        ("hover_haptic", flag(old, "hoverHaptic", false)),
        ("hover_haptic_strength", choice(old, "hoverHapticStrength", "light", &same(["light", "medium", "strong"]))),
        ("space_sweep", flag(old, "notchRingSpaceSwitch", true)),
        ("space_number", flag(old, "notchRingSpaceNumber", true)),
    ])
}

fn language(chosen: Option<&str>) -> Option<&'static str> {
    match chosen? {
        "zh-CN" => Some("chinese"),
        value if value == "en" || value.starts_with("en-") => Some("english"),
        _ => None,
    }
}

pub fn changed(old: &Value, pages: &Value) -> Island {
    Island { island: island(old, pages), look: look(old), mac: mac(old), language: None }
}

#[cfg(test)]
mod tests;
