use serde_json::Value;

#[cfg_attr(not(any(windows, test)), allow(dead_code))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CanvasPatrolState {
    pub label: String,
    pub occluded: bool,
    pub suspended: bool,
    pub visible: bool,
    pub minimized: bool,
    pub owner_matches: bool,
}

#[cfg_attr(not(any(windows, test)), allow(dead_code))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PluginDesktopPatrolState {
    pub label: String,
    pub layer_is_desktop: bool,
    pub logical_visible: bool,
    pub native_visible: bool,
    pub minimized: bool,
    pub owner_matches: bool,
}

#[cfg_attr(not(any(windows, test)), allow(dead_code))]
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct PatrolActions {
    pub canvas_reattach: Vec<String>,
    pub plugin_reattach: Vec<String>,
}

pub(crate) fn desktop_layer_enabled_from_raw(raw: Option<&str>) -> bool {
    let Some(raw) = raw else {
        return false;
    };
    let Ok(Value::Object(map)) = serde_json::from_str::<Value>(raw) else {
        return false;
    };
    map.get("enabled").and_then(Value::as_bool) == Some(true)
}

pub(crate) fn desktop_layer_enabled_from_settings(builtin_enabled: bool, raw: Option<&str>) -> bool {
    builtin_enabled && desktop_layer_enabled_from_raw(raw)
}

#[cfg_attr(not(any(windows, test)), allow(dead_code))]
pub(crate) fn needs_reattach(visible: bool, minimized: bool, owner_matches: bool) -> bool {
    !visible || minimized || !owner_matches
}

#[cfg_attr(not(any(windows, test)), allow(dead_code))]
pub(crate) fn select_reattach_targets(
    desktop_layer_enabled: bool,
    canvases: &[CanvasPatrolState],
    plugins: &[PluginDesktopPatrolState],
) -> PatrolActions {
    let canvas_reattach = canvases
        .iter()
        .filter(|canvas| {
            (!canvas.occluded || !canvas.suspended)
                && needs_reattach(canvas.visible, canvas.minimized, canvas.owner_matches)
        })
        .map(|canvas| canvas.label.clone())
        .collect();
    let plugin_reattach = if desktop_layer_enabled {
        plugins
            .iter()
            .filter(|plugin| {
                plugin.layer_is_desktop
                    && plugin.logical_visible
                    && needs_reattach(plugin.native_visible, plugin.minimized, plugin.owner_matches)
            })
            .map(|plugin| plugin.label.clone())
            .collect()
    } else {
        Vec::new()
    };
    PatrolActions {
        canvas_reattach,
        plugin_reattach,
    }
}

pub(crate) fn should_keep_worker_running(
    canvas_enabled: bool,
    canvas_slot_count: usize,
    desktop_layer_enabled: bool,
    visible_plugin_desktop_count: usize,
) -> bool {
    (canvas_enabled && canvas_slot_count > 0)
        || (desktop_layer_enabled && visible_plugin_desktop_count > 0)
}
