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

#[cfg_attr(not(any(windows, test)), allow(dead_code))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum CanvasRoundStep {
    KeepBottom(String),
    Suspend(String),
    Resume(String),
}

#[cfg(windows)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CanvasPatrolSlot {
    pub label: String,
    pub work_rect: (i32, i32, i32, i32),
    pub occluded: bool,
    pub suspended: bool,
    pub occluded_since_ms: Option<u64>,
}

#[cfg_attr(not(any(windows, test)), allow(dead_code))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CanvasRoundInput {
    pub label: String,
    pub prev_occluded: bool,
    pub occluded: bool,
    pub suspended: bool,
    pub occluded_since_ms: Option<u64>,
    pub probe: Option<(bool, bool, bool)>,
}

#[cfg_attr(not(any(windows, test)), allow(dead_code))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CanvasSlotUpdate {
    pub label: String,
    pub occluded: bool,
    pub next_suspended: bool,
    pub next_since: Option<u64>,
    pub visibility_changed: bool,
}

pub(crate) fn desktop_layer_enabled_from_raw(raw: Option<&str>) -> bool {
    let Some(raw) = raw else {
        return true;
    };
    let Ok(Value::Object(map)) = serde_json::from_str::<Value>(raw) else {
        return true;
    };
    map.get("enabled").and_then(Value::as_bool) != Some(false)
}

pub(crate) fn desktop_layer_enabled_from_settings(builtin_enabled: bool, raw: Option<&str>) -> bool {
    builtin_enabled && desktop_layer_enabled_from_raw(raw)
}

#[cfg_attr(not(any(windows, test)), allow(dead_code))]
pub(crate) fn needs_reattach(visible: bool, minimized: bool, owner_matches: bool) -> bool {
    !visible || minimized || !owner_matches
}

#[cfg_attr(not(any(windows, test)), allow(dead_code))]
pub(crate) fn should_probe_plugin_window(
    desktop_layer_enabled: bool,
    layer_is_desktop: bool,
    logical_visible: bool,
) -> bool {
    desktop_layer_enabled && layer_is_desktop && logical_visible
}

#[cfg_attr(not(any(windows, test)), allow(dead_code))]
pub(crate) fn needs_desktop_owner_lookup(
    has_canvas: bool,
    desktop_layer_enabled: bool,
    candidates: &[(String, bool, bool)],
) -> bool {
    has_canvas
        || candidates.iter().any(|(_, layer_is_desktop, logical_visible)| {
            should_probe_plugin_window(desktop_layer_enabled, *layer_is_desktop, *logical_visible)
        })
}

#[cfg_attr(not(any(windows, test)), allow(dead_code))]
pub(crate) fn collect_plugin_patrol_states<O: Copy, F>(
    desktop_layer_enabled: bool,
    candidates: &[(String, bool, bool)],
    owner: O,
    mut probe: F,
) -> Vec<PluginDesktopPatrolState>
where
    F: FnMut(&str, O) -> Option<(bool, bool, bool)>,
{
    if !desktop_layer_enabled {
        return Vec::new();
    }
    candidates
        .iter()
        .filter(|(_, layer_is_desktop, logical_visible)| {
            should_probe_plugin_window(desktop_layer_enabled, *layer_is_desktop, *logical_visible)
        })
        .filter_map(|(label, layer_is_desktop, logical_visible)| {
            let (native_visible, minimized, owner_matches) = probe(label, owner)?;
            Some(PluginDesktopPatrolState {
                label: label.clone(),
                layer_is_desktop: *layer_is_desktop,
                logical_visible: *logical_visible,
                native_visible,
                minimized,
                owner_matches,
            })
        })
        .collect()
}

#[cfg_attr(not(any(windows, test)), allow(dead_code))]
pub(crate) fn plan_canvas_round(
    inputs: &[CanvasRoundInput],
    now_ms: u64,
    suspend_after_ms: u64,
) -> (Vec<CanvasRoundStep>, Vec<CanvasSlotUpdate>) {
    let mut steps = Vec::new();
    let mut updates = Vec::with_capacity(inputs.len());
    for item in inputs {
        if (!item.occluded || !item.suspended)
            && item
                .probe
                .is_some_and(|(visible, minimized, owner_matches)| needs_reattach(visible, minimized, owner_matches))
        {
            steps.push(CanvasRoundStep::KeepBottom(item.label.clone()));
        }
        let next_since = if item.occluded {
            item.occluded_since_ms.or(Some(now_ms))
        } else {
            None
        };
        let next_suspended = if item.occluded
            && !item.suspended
            && super::geometry::suspend_due(next_since, now_ms, suspend_after_ms)
        {
            steps.push(CanvasRoundStep::Suspend(item.label.clone()));
            true
        } else if !item.occluded && item.suspended {
            steps.push(CanvasRoundStep::Resume(item.label.clone()));
            false
        } else {
            item.suspended
        };
        updates.push(CanvasSlotUpdate {
            label: item.label.clone(),
            occluded: item.occluded,
            next_suspended,
            next_since,
            visibility_changed: item.occluded != item.prev_occluded || next_suspended != item.suspended,
        });
    }
    (steps, updates)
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

pub(crate) fn should_restart_worker_on_exit(
    stop_requested: bool,
    canvas_state: Option<(bool, usize)>,
    desktop_layer_enabled: bool,
    visible_plugin_desktop_count: usize,
) -> bool {
    if stop_requested {
        return false;
    }
    let Some((canvas_enabled, canvas_slot_count)) = canvas_state else {
        return false;
    };
    should_keep_worker_running(
        canvas_enabled,
        canvas_slot_count,
        desktop_layer_enabled,
        visible_plugin_desktop_count,
    )
}
