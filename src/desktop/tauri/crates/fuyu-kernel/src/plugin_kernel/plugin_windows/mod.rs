use std::{
    collections::BTreeMap,
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex, MutexGuard, PoisonError,
    },
    time::Instant,
};

use plugin_base::ServeError;
use serde_json::Value;

pub mod carry;
pub mod coords;
pub mod hit_test;
pub mod types;

use carry::{same_look, Bounds, Hold, Takeover};
pub use coords::{
    classify_window_resize, logical_size_from_physical, physical_size_for_scale,
    plan_window_bounds_for_scale, plan_window_bounds_update, plan_window_move_preserving_size,
    resolve_resized_logical_size, DisplaySpace, ExpectedPhysicalSizes, MappedDisplay,
    PhysicalBounds, PhysicalMonitor,
};
pub use hit_test::{DisplayWorkArea, InteractiveRect};
pub use types::{
    closed_payload, encode_query_component, window_url, window_url_with_options, ControlRequest,
    CreateWindow, PluginWindowInfo, PluginWindowList, PluginWindowOpenSpec, WindowDriver,
    WindowPatch,
};

pub const MAX_PER_PLUGIN: usize = 8;
pub const MAX_TOTAL: usize = 24;
pub const WINDOW_PREFIX: &str = "plugin-window-";

#[derive(Debug, Clone)]
struct Entry {
    info: PluginWindowInfo,
    creating: bool,
    revision: Option<String>,
    opened: Bounds,
    hold: Hold,
}

pub struct WindowManager {
    entries: Mutex<BTreeMap<(String, String), Entry>>,
    next_id: AtomicU64,
    epoch: AtomicU64,
    ready_at: Mutex<Option<Instant>>,
}

impl Default for WindowManager {
    fn default() -> Self {
        Self::new()
    }
}

impl WindowManager {
    pub fn new() -> Self {
        Self {
            entries: Mutex::new(BTreeMap::new()),
            next_id: AtomicU64::new(1),
            epoch: AtomicU64::new(0),
            ready_at: Mutex::new(None),
        }
    }

    fn lock(&self) -> MutexGuard<'_, BTreeMap<(String, String), Entry>> {
        self.entries.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn ready_at(&self) -> MutexGuard<'_, Option<Instant>> {
        self.ready_at.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn next_epoch(&self) {
        self.epoch.fetch_add(1, Ordering::SeqCst);
    }

    pub fn open(&self, driver: &dyn WindowDriver, spec: PluginWindowOpenSpec) -> Result<PluginWindowInfo, ServeError> {
        let plugin_id = spec.plugin_id.trim().to_owned();
        let window_id = spec.window_id.trim().to_owned();
        let kind = spec.kind.trim().to_owned();
        if plugin_id.is_empty() {
            return Err(ServeError::bad_params("pluginKernel.windowOpen", "pluginId must not be empty"));
        }
        if window_id.is_empty() {
            return Err(ServeError::bad_params("pluginKernel.windowOpen", "windowId must not be empty"));
        }
        if kind != "widget" && kind != "overlay" {
            return Err(ServeError::bad_params("pluginKernel.windowOpen", "kind must be widget or overlay"));
        }
        let layer = match spec.layer.as_deref().map(str::trim) {
            None | Some("") | Some("normal") => "normal".to_owned(),
            Some("desktop") => "desktop".to_owned(),
            Some(_) => return Err(ServeError::bad_params("pluginKernel.windowOpen", "layer must be normal or desktop")),
        };
        if layer == "desktop" && (spec.always_on_top == Some(true) || spec.above_fullscreen == Some(true)) {
            return Err(ServeError::bad_params(
                "pluginKernel.windowOpen",
                "desktop layer cannot be combined with alwaysOnTop or aboveFullscreen",
            ));
        }
        let width = hit_test::check_side("pluginKernel.windowOpen", "width", spec.width)?;
        let height = hit_test::check_side("pluginKernel.windowOpen", "height", spec.height)?;
        hit_test::check_coord("pluginKernel.windowOpen", "x", spec.x)?;
        hit_test::check_coord("pluginKernel.windowOpen", "y", spec.y)?;
        if spec.x.is_some() != spec.y.is_some() {
            return Err(ServeError::bad_params("pluginKernel.windowOpen", "x and y must be provided together"));
        }
        let opacity = hit_test::check_opacity("pluginKernel.windowOpen", spec.opacity)?.unwrap_or(hit_test::MAX_OPACITY);
        let anchor = hit_test::check_anchor("pluginKernel.windowOpen", spec.anchor.as_deref())?;
        let display_id = spec
            .display_id
            .as_deref()
            .map(str::trim)
            .filter(|id| !id.is_empty())
            .map(str::to_owned);
        let interactive_rects = hit_test::check_interactive_rects("pluginKernel.windowOpen", spec.interactive_rects)?
            .unwrap_or_default();

        let title = spec.title.unwrap_or_else(|| plugin_id.clone());
        let visible = spec.visible.unwrap_or(true);
        let above_fullscreen = if layer == "desktop" { false } else { spec.above_fullscreen.unwrap_or(false) };
        let always_on_top = if layer == "desktop" { false } else { spec.always_on_top.unwrap_or(false) || above_fullscreen };
        let non_activating = if layer == "desktop" { true } else { spec.non_activating.unwrap_or(false) };
        let frameless = spec.frameless.unwrap_or(false);
        let content_protected = spec.content_protected.unwrap_or(false);
        let resizable = spec.resizable.unwrap_or(false);
        let click_through = spec.click_through.unwrap_or(false);
        let focusable = if layer == "desktop" { false } else { spec.focusable.unwrap_or(true) };
        let owner_widget_instance_id = spec
            .owner_widget_instance_id
            .as_deref()
            .map(str::trim)
            .filter(|id| !id.is_empty())
            .map(str::to_owned);
        let pair = (plugin_id.clone(), window_id.clone());
        let revision = spec.revision;
        let opened: Bounds = (width, height, spec.x, spec.y);
        let epoch = self.epoch.load(Ordering::SeqCst);
        let kept = match self.take_over(driver, &pair, &kind, revision.as_deref(), Instant::now()) {
            Takeover::Nothing => None,
            Takeover::Keep(kept) => Some(kept),
            Takeover::Replace(label) => {
                driver.close(&label);
                None
            }
        };
        let placed = kept.as_ref().is_some_and(|kept| kept.opened == opened && kept.info.anchor == anchor && kept.info.display_id == display_id);
        let (width, height, x, y) = match &kept {
            Some(kept) if placed => (kept.info.width, kept.info.height, kept.info.x, kept.info.y),
            _ => opened,
        };
        let activatable = !non_activating && focusable;
        let opens_focused = activatable && layer != "desktop" && kind == "overlay" && visible;
        let comes_forward = kept.as_ref().is_some_and(|kept| kept.claimed && !kept.info.visible);
        let focused = match &kept {
            Some(kept) if !comes_forward => visible && kept.info.focused,
            _ => opens_focused,
        };

        let mut giving_way = Vec::new();
        let (label, reusing) = {
            let mut entries = self.lock();
            if let Some(existing) = entries.get(&pair) {
                if existing.creating {
                    return Err(ServeError::new("busy", format!("window {window_id} of {plugin_id} is already opening")));
                }
                (existing.info.label.clone(), true)
            } else {
                let count = |entries: &BTreeMap<(String, String), Entry>| entries.keys().filter(|(owner, _)| owner == &plugin_id).count();
                if count(&entries) >= MAX_PER_PLUGIN {
                    giving_way.extend(Self::give_way(&mut entries, Some(&plugin_id)));
                }
                if count(&entries) >= MAX_PER_PLUGIN {
                    return Err(ServeError::new("limit", format!("plugin {plugin_id} already has {MAX_PER_PLUGIN} open windows")));
                }
                if entries.len() >= MAX_TOTAL {
                    giving_way.extend(Self::give_way(&mut entries, None));
                }
                if entries.len() >= MAX_TOTAL {
                    return Err(ServeError::new("limit", format!("cannot open more than {MAX_TOTAL} plugin windows at once")));
                }
                let label = format!("{WINDOW_PREFIX}{}", self.next_id.fetch_add(1, Ordering::SeqCst));
                entries.insert(
                    pair.clone(),
                    Entry {
                        info: PluginWindowInfo {
                            plugin_id: plugin_id.clone(),
                            window_id: window_id.clone(),
                            label: label.clone(),
                            kind: kind.clone(),
                            layer: layer.clone(),
                            title: title.clone(),
                            width,
                            height,
                            x,
                            y,
                            visible,
                            suppressed: false,
                            focused,
                            always_on_top,
                            above_fullscreen,
                            non_activating,
                            frameless,
                            content_protected,
                            opacity,
                            display_id: display_id.clone(),
                            anchor: anchor.clone(),
                            interactive_rects: interactive_rects.clone(),
                            resizable,
                            click_through,
                            focusable,
                            owner_widget_instance_id: owner_widget_instance_id.clone(),
                        },
                        creating: true,
                        revision: revision.clone(),
                        opened,
                        hold: Hold::Live,
                    },
                );
                (label, false)
            }
        };

        for label in &giving_way {
            driver.close(label);
        }
        let kept = kept.filter(|kept| kept.info.label == label);

        let create_spec = CreateWindow {
            plugin_id: plugin_id.clone(),
            window_id: window_id.clone(),
            label: label.clone(),
            kind: kind.clone(),
            layer: layer.clone(),
            title: title.clone(),
            width,
            height,
            x,
            y,
            visible,
            always_on_top,
            above_fullscreen,
            non_activating,
            frameless,
            content_protected,
            opacity,
            display_id: display_id.clone(),
            anchor: anchor.clone(),
            interactive_rects: interactive_rects.clone(),
            resizable,
            click_through,
            focusable,
        };

        let prev_reused_size = if reusing && driver.exists(&label) {
            let mut entries = self.lock();
            entries.get_mut(&pair).map(|entry| {
                let prev = (entry.info.width, entry.info.height);
                entry.info.width = width;
                entry.info.height = height;
                prev
            })
        } else {
            None
        };

        let mut info = PluginWindowInfo {
            plugin_id,
            window_id,
            label: label.clone(),
            kind,
            layer,
            title,
            width,
            height,
            x,
            y,
            visible,
            suppressed: false,
            focused,
            always_on_top,
            above_fullscreen,
            non_activating,
            frameless,
            content_protected,
            opacity,
            display_id,
            anchor,
            interactive_rects,
            resizable,
            click_through,
            focusable,
            owner_widget_instance_id,
        };

        let applied = if let Some(kept) = &kept {
            let mut patch = WindowPatch::from_create(&create_spec);
            if placed {
                (patch.size, patch.position, patch.anchor, patch.display_id) = (None, None, None, None);
            }
            let unchanged = placed && same_look(&kept.info, &info);
            let updated = if unchanged { Ok(()) } else { driver.update(&label, &patch) };
            updated.and_then(|()| match (kept.info.visible, visible) {
                (false, true) if comes_forward => {
                    driver.show(&label, activatable)?;
                    if focused {
                        let _ = driver.focus(&label);
                    }
                    Ok(())
                }
                (false, true) => {
                    driver.show(&label, false)?;
                    if activatable {
                        driver.update(&label, &WindowPatch::activation(&create_spec))?;
                    }
                    Ok(())
                }
                (true, false) => driver.hide(&label),
                _ => Ok(()),
            })
        } else if reusing && driver.exists(&label) {
            let patch = WindowPatch::from_create(&create_spec);
            driver.update(&label, &patch).and_then(|()| {
                if visible {
                    driver.show(&label, activatable)?;
                    if focused {
                        let _ = driver.focus(&label);
                    }
                    Ok(())
                } else {
                    driver.hide(&label)
                }
            })
        } else {
            driver.create(&create_spec).map(|()| driver.watch_pointer(&create_spec))
        };

        if let Err(error) = applied {
            if !reusing {
                self.lock().remove(&pair);
            } else if let Some((prev_w, prev_h)) = prev_reused_size {
                let _ = self.mutate(&pair, |info| {
                    info.width = prev_w;
                    info.height = prev_h;
                });
            }
            return Err(ServeError::new("failed", error));
        }

        let mut entries = self.lock();
        info.x = x.or_else(|| entries.get(&pair).and_then(|entry| entry.info.x));
        info.y = y.or_else(|| entries.get(&pair).and_then(|entry| entry.info.y));
        let released = entries.get(&pair).is_some_and(|entry| entry.hold.is_parked());
        let late = released || self.epoch.load(Ordering::SeqCst) != epoch;
        let taken = entries.get(&pair).is_none_or(|entry| !entry.creating);
        if late && (taken || revision.is_none()) {
            if !taken {
                entries.remove(&pair);
            }
            let orphan = !entries.values().any(|entry| entry.info.label == info.label);
            drop(entries);
            if orphan {
                driver.close(&info.label);
            }
            return Err(ServeError::new("peer-gone", "the plugin host that opened this window is gone"));
        }
        let hold = if late { Hold::parked(Instant::now()) } else { Hold::Live };
        entries.insert(pair, Entry { info: info.clone(), creating: false, revision, opened, hold });
        drop(entries);
        if kept.is_some() && !late {
            driver.repeat_state(&info);
        }
        Ok(info)
    }

    pub fn control(
        &self,
        driver: &dyn WindowDriver,
        req: ControlRequest,
    ) -> Result<(Option<PluginWindowInfo>, Vec<Value>), ServeError> {
        let plugin_id = req.plugin_id.trim().to_owned();
        if plugin_id.is_empty() {
            return Err(ServeError::bad_params("pluginKernel.windowControl", "pluginId must not be empty"));
        }
        let window_id = req.window_id.as_deref().map(str::trim).filter(|id| !id.is_empty()).map(str::to_owned);
        let action = req.action.trim();

        if action == "closeAll" || (action == "close" && window_id.is_none()) {
            let removed: Vec<PluginWindowInfo> = {
                let mut entries = self.lock();
                let keys: Vec<(String, String)> = entries
                    .keys()
                    .filter(|(owner, _)| owner == &plugin_id)
                    .cloned()
                    .collect();
                keys.into_iter().filter_map(|pair| entries.remove(&pair).map(|entry| entry.info)).collect()
            };
            let mut events = Vec::with_capacity(removed.len());
            for info in removed {
                driver.close(&info.label);
                events.push(closed_payload(&info.plugin_id, &info.window_id, &info.label));
            }
            return Ok((None, events));
        }

        if action == "release" {
            for info in self.release(&plugin_id, Instant::now()) {
                driver.close(&info.label);
            }
            return Ok((None, Vec::new()));
        }

        let Some(window_id) = window_id else {
            return Err(ServeError::bad_params("pluginKernel.windowControl", "windowId is required"));
        };
        let pair = (plugin_id.clone(), window_id.clone());

        if action == "close" {
            let removed = self.lock().remove(&pair).map(|entry| entry.info);
            let mut events = Vec::new();
            if let Some(info) = removed {
                driver.close(&info.label);
                events.push(closed_payload(&info.plugin_id, &info.window_id, &info.label));
            }
            return Ok((None, events));
        }

        let current = self
            .lock()
            .get(&pair)
            .filter(|entry| !entry.creating)
            .map(|entry| entry.info.clone())
            .ok_or_else(|| ServeError::new("not-found", format!("window {window_id} of {plugin_id} is not open")))?;

        match action {
            "show" => {
                driver
                    .show(&current.label, !current.non_activating && current.focusable)
                    .map_err(|error| ServeError::new("failed", error))?;
                let info = self.mutate(&pair, |info| info.visible = true)?;
                Ok((Some(info), Vec::new()))
            }
            "hide" => {
                let prev_visible = current.visible;
                let prev_focused = current.focused;
                let info = self.mutate(&pair, |info| {
                    info.visible = false;
                    info.focused = false;
                })?;
                if let Err(error) = driver.hide(&current.label) {
                    let _ = self.mutate(&pair, |info| {
                        info.visible = prev_visible;
                        info.focused = prev_focused;
                    });
                    return Err(ServeError::new("failed", error));
                }
                Ok((Some(info), Vec::new()))
            }
            "focus" => {
                driver.show(&current.label, true).map_err(|error| ServeError::new("failed", error))?;
                driver.focus(&current.label).map_err(|error| ServeError::new("failed", error))?;
                let info = self.mutate(&pair, |info| {
                    info.visible = true;
                    info.focused = true;
                })?;
                Ok((Some(info), Vec::new()))
            }
            "update" => self.apply_update(driver, &pair, &current, req),
            other => Err(ServeError::bad_params("pluginKernel.windowControl", format!("unknown window action {other}"))),
        }
    }

    fn apply_update(
        &self,
        driver: &dyn WindowDriver,
        pair: &(String, String),
        current: &PluginWindowInfo,
        req: ControlRequest,
    ) -> Result<(Option<PluginWindowInfo>, Vec<Value>), ServeError> {
        let next_w = match req.width {
            Some(w) => Some(hit_test::check_side("pluginKernel.windowControl", "width", w)?),
            None => None,
        };
        let next_h = match req.height {
            Some(h) => Some(hit_test::check_side("pluginKernel.windowControl", "height", h)?),
            None => None,
        };
        hit_test::check_coord("pluginKernel.windowControl", "x", req.x)?;
        hit_test::check_coord("pluginKernel.windowControl", "y", req.y)?;
        let next_opacity = hit_test::check_opacity("pluginKernel.windowControl", req.opacity)?;
        let next_anchor = match req.anchor.as_deref() {
            Some(raw) => Some(hit_test::check_anchor("pluginKernel.windowControl", Some(raw))?),
            None => None,
        };
        let next_display_id = req.display_id.as_deref().map(|raw| {
            let trimmed = raw.trim();
            (!trimmed.is_empty()).then(|| trimmed.to_owned())
        });
        let next_rects = hit_test::check_interactive_rects("pluginKernel.windowControl", req.interactive_rects)?;
        let size = if next_w.is_some() || next_h.is_some() {
            Some((next_w.unwrap_or(current.width), next_h.unwrap_or(current.height)))
        } else {
            None
        };
        let position = if req.x.is_some() || req.y.is_some() {
            Some((req.x.or(current.x).unwrap_or(0.0), req.y.or(current.y).unwrap_or(0.0)))
        } else {
            None
        };
        let next_layer = match req.layer.as_deref().map(str::trim) {
            None => None,
            Some("normal") => Some("normal".to_owned()),
            Some("desktop") => Some("desktop".to_owned()),
            Some(_) => return Err(ServeError::bad_params("pluginKernel.windowControl", "layer must be normal or desktop")),
        };
        let effective_layer = next_layer.as_deref().unwrap_or(current.layer.as_str());
        let effective_above = req
            .above_fullscreen
            .unwrap_or(if effective_layer == "desktop" { false } else { current.above_fullscreen });
        let effective_top = req
            .always_on_top
            .unwrap_or(if effective_layer == "desktop" { false } else { current.always_on_top || effective_above });
        if effective_layer == "desktop" && (effective_top || effective_above) {
            return Err(ServeError::bad_params(
                "pluginKernel.windowControl",
                "desktop layer cannot be combined with alwaysOnTop or aboveFullscreen",
            ));
        }
        let effective_non_activating = if effective_layer == "desktop" {
            true
        } else {
            req.non_activating.unwrap_or(current.non_activating)
        };
        let next_focusable = if effective_layer == "desktop" { Some(false) } else { req.focusable };
        let effective_focusable = next_focusable.unwrap_or(current.focusable);
        let effective_click_through = req.click_through.unwrap_or(current.click_through);
        let effective_frameless = req.frameless.unwrap_or(current.frameless);
        let effective_opacity = next_opacity.unwrap_or(current.opacity);
        let effective_size = size.unwrap_or((current.width, current.height));
        let effective_rects = next_rects.clone().unwrap_or_else(|| current.interactive_rects.clone());
        let patch = WindowPatch {
            title: req.title.clone(),
            layer: next_layer.clone(),
            size,
            position,
            always_on_top: if effective_layer == "desktop" {
                Some(false)
            } else if req.always_on_top.is_some() || req.above_fullscreen.is_some() {
                Some(effective_top || effective_above)
            } else {
                None
            },
            above_fullscreen: if effective_layer == "desktop" { Some(false) } else { req.above_fullscreen },
            non_activating: if effective_layer == "desktop" { Some(true) } else { req.non_activating },
            frameless: req.frameless,
            content_protected: req.content_protected,
            opacity: next_opacity,
            display_id: next_display_id.clone(),
            anchor: next_anchor.clone(),
            interactive_rects: next_rects.clone(),
            resizable: req.resizable,
            click_through: req.click_through,
            focusable: next_focusable,
            effective_visible: current.visible,
            effective_click_through,
            effective_above_fullscreen: effective_above,
            effective_non_activating,
            effective_always_on_top: effective_top || effective_above,
            effective_focusable,
            effective_frameless,
            effective_opacity,
            effective_size,
            effective_interactive_rects: effective_rects,
        };
        let prev_size = (current.width, current.height);
        if let Some((w, h)) = size {
            let _ = self.mutate(pair, |info| {
                info.width = w;
                info.height = h;
            });
        }
        if let Err(error) = driver.update(&current.label, &patch) {
            if size.is_some() {
                let _ = self.mutate(pair, |info| {
                    info.width = prev_size.0;
                    info.height = prev_size.1;
                });
            }
            return Err(ServeError::new("failed", error));
        }
        let info = self.mutate(pair, |info| {
            if let Some(title) = req.title {
                info.title = title;
            }
            if let Some(layer) = next_layer {
                info.layer = layer;
                if info.layer == "desktop" {
                    info.always_on_top = false;
                    info.above_fullscreen = false;
                    info.non_activating = true;
                    info.focusable = false;
                }
            }
            if let Some((w, h)) = size {
                info.width = w;
                info.height = h;
            }
            if let Some((px, py)) = position {
                info.x = Some(px);
                info.y = Some(py);
            }
            if let Some(above) = req.above_fullscreen {
                info.above_fullscreen = info.layer != "desktop" && above;
                if info.above_fullscreen {
                    info.always_on_top = true;
                }
            }
            if let Some(on_top) = req.always_on_top {
                info.always_on_top = info.layer != "desktop" && (on_top || info.above_fullscreen);
            }
            if let Some(non_act) = req.non_activating {
                info.non_activating = info.layer == "desktop" || non_act;
            }
            if let Some(frameless) = req.frameless {
                info.frameless = frameless;
            }
            if let Some(protected) = req.content_protected {
                info.content_protected = protected;
            }
            if let Some(opacity) = next_opacity {
                info.opacity = opacity;
            }
            if let Some(display_id) = next_display_id {
                info.display_id = display_id;
            }
            if let Some(anchor) = next_anchor {
                info.anchor = anchor;
            }
            if let Some(rects) = next_rects {
                info.interactive_rects = rects;
            }
            if let Some(can_resize) = req.resizable {
                info.resizable = can_resize;
            }
            if let Some(through) = req.click_through {
                info.click_through = through;
            }
            if let Some(can_focus) = next_focusable {
                info.focusable = can_focus;
            }
        })?;
        Ok((Some(info), Vec::new()))
    }

    fn mutate(&self, pair: &(String, String), edit: impl FnOnce(&mut PluginWindowInfo)) -> Result<PluginWindowInfo, ServeError> {
        let mut entries = self.lock();
        let entry = entries
            .get_mut(pair)
            .ok_or_else(|| ServeError::new("not-found", format!("window {} of {} is not open", pair.1, pair.0)))?;
        edit(&mut entry.info);
        Ok(entry.info.clone())
    }

    pub fn list(&self, plugin_id: Option<&str>) -> Vec<PluginWindowInfo> {
        let filter = plugin_id.map(str::trim).filter(|id| !id.is_empty());
        self.lock()
            .values()
            .filter(|entry| !entry.creating && filter.is_none_or(|id| entry.info.plugin_id == id))
            .map(|entry| entry.info.clone())
            .collect()
    }

    pub fn info_by_label(&self, label: &str) -> Option<PluginWindowInfo> {
        self.lock()
            .values()
            .find(|entry| entry.info.label == label)
            .map(|entry| entry.info.clone())
    }

    pub fn layer_of(&self, plugin_id: &str, window_id: &str) -> Option<String> {
        let pair = (plugin_id.trim().to_owned(), window_id.trim().to_owned());
        self.lock().get(&pair).map(|entry| entry.info.layer.clone())
    }

    pub fn drain_labels(&self) -> Vec<String> {
        let mut entries = self.lock();
        std::mem::take(&mut *entries).into_values().map(|entry| entry.info.label).collect()
    }

    pub fn close_for_widget_instance(
        &self,
        driver: &dyn WindowDriver,
        instance_id: Option<&str>,
    ) -> Vec<Value> {
        let target = instance_id.map(str::trim).filter(|id| !id.is_empty());
        let removed: Vec<PluginWindowInfo> = {
            let mut entries = self.lock();
            let keys: Vec<(String, String)> = entries
                .iter()
                .filter(|(_, entry)| match target {
                    Some(id) => entry.info.owner_widget_instance_id.as_deref() == Some(id),
                    None => entry.info.owner_widget_instance_id.is_some(),
                })
                .map(|(pair, _)| pair.clone())
                .collect();
            keys.into_iter()
                .filter_map(|pair| entries.remove(&pair).map(|entry| entry.info))
                .collect()
        };
        let mut events = Vec::with_capacity(removed.len());
        for info in removed {
            driver.close(&info.label);
            events.push(closed_payload(&info.plugin_id, &info.window_id, &info.label));
        }
        events
    }

    pub fn on_focused(&self, plugin_id: &str, window_id: &str, label: &str, focused: bool) {
        let mut entries = self.lock();
        if let Some(entry) = entries.get_mut(&(plugin_id.to_owned(), window_id.to_owned())) {
            if entry.info.label == label {
                entry.info.focused = focused;
            }
        }
    }

    pub fn on_moved(&self, plugin_id: &str, window_id: &str, label: &str, x: f64, y: f64) {
        let mut entries = self.lock();
        if let Some(entry) = entries.get_mut(&(plugin_id.to_owned(), window_id.to_owned())) {
            if entry.info.label == label {
                entry.info.x = Some(x);
                entry.info.y = Some(y);
            }
        }
    }

    pub fn on_resized(&self, plugin_id: &str, window_id: &str, label: &str, width: f64, height: f64) {
        let mut entries = self.lock();
        if let Some(entry) = entries.get_mut(&(plugin_id.to_owned(), window_id.to_owned())) {
            if entry.info.label == label {
                entry.info.width = width;
                entry.info.height = height;
            }
        }
    }

    pub fn on_destroyed(&self, plugin_id: &str, window_id: &str, label: &str) -> bool {
        let mut entries = self.lock();
        let pair = (plugin_id.to_owned(), window_id.to_owned());
        if entries.get(&pair).is_some_and(|entry| entry.info.label == label) {
            entries.remove(&pair);
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests;
