use std::collections::HashSet;

use serde_json::{Map, Value};

use crate::side_dock::geometry::SideDockEdge;

const EDGES: [SideDockEdge; 2] = [SideDockEdge::Left, SideDockEdge::Right];
const SIDE_DOCKS_VERSION: f64 = 1.0;

pub(super) struct Inputs<'a> {
    pub(super) side_docks: Option<&'a str>,
    pub(super) desktop_widgets: Option<&'a str>,
    pub(super) desktop_widgets_builtin: bool,
    pub(super) island_side: Option<SideDockEdge>,
    pub(super) quiet: bool,
    pub(super) taskbar_lyrics: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Step {
    SyncDock { edge: SideDockEdge, enabled: bool, width: f64, height: f64, along: f64 },
    ShowDock { edge: SideDockEdge, visible: bool },
    Widgets(Widgets),
    DesktopLayer { enabled: bool },
    TaskbarLyrics { open: bool },
}

#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Widgets {
    pub(super) open: bool,
    pub(super) monitor_key: Option<String>,
    pub(super) monitor_keys: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Dock {
    pub(super) enabled: bool,
    pub(super) width: f64,
    pub(super) height: f64,
    pub(super) along: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Docks {
    pub(super) left: Dock,
    pub(super) right: Dock,
    pub(super) hide_in_fullscreen: bool,
}

impl Docks {
    fn of(&self, edge: SideDockEdge) -> Dock {
        match edge {
            SideDockEdge::Left => self.left,
            SideDockEdge::Right => self.right,
        }
    }
}

#[derive(Default)]
pub(super) struct Applied {
    docks: [bool; 2],
    view: Option<(Option<String>, Option<SideDockEdge>, bool)>,
    widgets: Option<Widgets>,
    desktop_layer: Option<bool>,
    taskbar_lyrics: bool,
}

impl Applied {
    pub(super) fn steps(&mut self, inputs: &Inputs) -> Vec<Step> {
        let mut steps = Vec::new();
        self.dock_steps(inputs, &mut steps);
        let widgets = widgets(inputs.desktop_widgets);
        if self.widgets.as_ref() != Some(&widgets) {
            if self.widgets.is_some() || widgets.open {
                steps.push(Step::Widgets(widgets.clone()));
            }
            self.widgets = Some(widgets);
        }
        let desktop_layer = crate::desktop_widgets::reattach::desktop_layer_enabled_from_settings(
            inputs.desktop_widgets_builtin,
            inputs.desktop_widgets,
        );
        if self.desktop_layer != Some(desktop_layer) {
            if self.desktop_layer.is_some() {
                steps.push(Step::DesktopLayer { enabled: desktop_layer });
            }
            self.desktop_layer = Some(desktop_layer);
        }
        if self.taskbar_lyrics != inputs.taskbar_lyrics {
            self.taskbar_lyrics = inputs.taskbar_lyrics;
            steps.push(Step::TaskbarLyrics { open: inputs.taskbar_lyrics });
        }
        steps
    }

    fn dock_steps(&mut self, inputs: &Inputs, steps: &mut Vec<Step>) {
        let docks = docks(inputs.side_docks, inputs.island_side);
        for (applied, edge) in self.docks.iter_mut().zip(EDGES) {
            let dock = docks.of(edge);
            if *applied != dock.enabled {
                *applied = dock.enabled;
                steps.push(Step::SyncDock { edge, enabled: dock.enabled, width: dock.width, height: dock.height, along: dock.along });
            }
        }
        let visible = !docks.hide_in_fullscreen || !inputs.quiet;
        let view = (inputs.side_docks.map(str::to_owned), inputs.island_side, visible);
        if self.view.as_ref() != Some(&view) {
            self.view = Some(view);
            steps.extend(EDGES.into_iter().filter(|edge| docks.of(*edge).enabled).map(|edge| Step::ShowDock { edge, visible }));
        }
    }
}

fn object(raw: Option<&str>) -> Option<Map<String, Value>> {
    match serde_json::from_str::<Value>(raw?).ok()? {
        Value::Object(map) => Some(map),
        _ => None,
    }
}

fn flag(map: &Map<String, Value>, key: &str) -> bool {
    map.get(key).and_then(Value::as_bool) == Some(true)
}

fn flag_or(map: &Map<String, Value>, key: &str, fallback: bool) -> bool {
    map.get(key).and_then(Value::as_bool).unwrap_or(fallback)
}

fn within(map: &Map<String, Value>, key: &str, fallback: f64, min: f64, max: f64) -> f64 {
    map.get(key).and_then(Value::as_f64).map_or(fallback, |value| value.clamp(min, max))
}

fn size(map: &Map<String, Value>, key: &str, fallback: f64, min: f64, max: f64) -> f64 {
    within(map, key, fallback, min, max).round()
}

pub(super) fn docks(raw: Option<&str>, island_side: Option<SideDockEdge>) -> Docks {
    let settings = object(raw).filter(|map| map.get("version").and_then(Value::as_f64) == Some(SIDE_DOCKS_VERSION)).unwrap_or_default();
    let compact = settings.get("density").and_then(Value::as_str) == Some("compact");
    let icons = settings.get("stripStyle").and_then(Value::as_str) == Some("icon");
    let strip = settings.get("stages").and_then(Value::as_f64) != Some(2.0);
    let strip_width = match (icons, compact) {
        (true, true) => 46.0,
        (true, false) => 52.0,
        (false, true) => 58.0,
        (false, false) => 66.0,
    };
    let extra = if strip { strip_width + size(&settings, "gap", 6.0, 0.0, 14.0) } else { 0.0 };
    let drawer = (size(&settings, "drawerWidth", 380.0, 300.0, 520.0) + extra + 18.0, size(&settings, "drawerHeight", 540.0, 400.0, 660.0) + 20.0);
    let handle = (size(&settings, "handleWidth", 9.0, 6.0, 16.0) + 14.0, size(&settings, "handleHeight", 84.0, 56.0, 160.0) + 24.0);
    let dock = |key: &str, edge: SideDockEdge| {
        let side = settings.get(key).and_then(Value::as_object).cloned().unwrap_or_default();
        let (width, height) = if flag(&side, "pinned") { drawer } else { handle };
        Dock { enabled: flag(&side, "enabled") && island_side != Some(edge), width, height, along: within(&side, "along", 0.5, 0.14, 0.86) }
    };
    Docks {
        left: dock("left", SideDockEdge::Left),
        right: dock("right", SideDockEdge::Right),
        hide_in_fullscreen: flag_or(&settings, "hideInFullscreen", true),
    }
}

fn trimmed(map: &Map<String, Value>, key: &str) -> Option<String> {
    map.get(key).and_then(Value::as_str).map(str::trim).filter(|value| !value.is_empty()).map(str::to_owned)
}

fn widget_monitors(list: Option<&Value>) -> Vec<Option<String>> {
    let Some(Value::Array(entries)) = list else {
        return vec![None];
    };
    let mut seen = HashSet::new();
    entries
        .iter()
        .filter_map(Value::as_object)
        .filter(|item| !flag(item, "hidden"))
        .filter(|item| trimmed(item, "id").is_some_and(|id| seen.insert(id)))
        .map(|item| trimmed(item, "monitorKey"))
        .collect()
}

pub(super) fn widgets(raw: Option<&str>) -> Widgets {
    let settings = object(raw).unwrap_or_default();
    let monitor_key = trimmed(&settings, "monitorKey");
    let items = widget_monitors(settings.get("widgets"));
    let mut seen = HashSet::new();
    let monitor_keys = if items.is_empty() {
        monitor_key.iter().cloned().collect()
    } else {
        items
            .iter()
            .map(|item| item.clone().or_else(|| monitor_key.clone()).unwrap_or_default())
            .filter(|key| seen.insert(key.clone()))
            .collect()
    };
    Widgets { open: flag(&settings, "enabled") && !items.is_empty(), monitor_key, monitor_keys }
}
