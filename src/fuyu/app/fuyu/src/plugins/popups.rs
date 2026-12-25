use std::{
    cell::Cell,
    rc::{Rc, Weak},
    sync::Arc,
    time::Duration,
};

use app_kernel::{Kernel, Status};
use app_kit::{Size as Step, Theme};
use app_shell_core::popup::Anchor;
use app_shell_ui::{Popup, PopupDeed, PopupHost, PopupSpec};
use fuyu_api::{Point, PointEntry};
use gpui::{
    AnyElement, AnyWindowHandle, App, AppContext, Entity, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled,
    Task, Window, div, size,
};
use serde_json::Value;

use super::bridge::{At, Bridge};

const POPUP: &str = "popup";
const USUAL: (f32, f32) = (380.0, 559.0);
const LEAST: f32 = 240.0;
const MOST: f32 = 900.0;
const AROUND_LIST: f32 = 140.0;
const KEPT: Duration = Duration::from_secs(60);

pub(super) struct Held {
    popup: Entity<Popup>,
    room: (u32, u32),
    window: Rc<Cell<Option<AnyWindowHandle>>>,
}

fn is_popup(point: &PointEntry) -> bool {
    point.kind == Point::Window && point.extra.get("window").and_then(Value::as_str) == Some(POPUP)
}

fn wanted(point: &PointEntry) -> (f32, f32) {
    let side = |name: &str, usual: f32| {
        let asked = point.extra.get(name).and_then(Value::as_f64).map(|side| side as f32);
        asked.unwrap_or(usual).clamp(LEAST, MOST)
    };
    (side("width", USUAL.0), side("height", USUAL.1))
}

pub fn popup_of(kernel: &Kernel, plugin: &str, command: &str) -> Option<String> {
    let plugins = kernel.plugins();
    let manifest = plugins.iter().find(|one| *one.id == *plugin && !matches!(one.status, Status::Off { .. }))?.manifest.as_ref()?;
    let command = manifest.commands.iter().find(|one| one.id == command)?;
    let view = command.extra.get("view")?.as_str()?;
    manifest.points.iter().find(|point| point.id == view && is_popup(point)).map(|point| point.id.clone())
}

struct Inside {
    bridge: Weak<Bridge>,
    at: At,
    window: Rc<Cell<Option<AnyWindowHandle>>>,
}

impl PopupHost for Inside {
    fn content(&self, _: &mut Window, cx: &mut App) -> AnyElement {
        let theme = Theme::of(cx);
        let inside = self.bridge.upgrade().and_then(|bridge| bridge.element(&self.at));
        let toasts = inside.as_ref().and_then(|view| view.read(cx).toasts());
        let body = div()
            .id(SharedString::from(format!("plugin-popup {}#{}", self.at.plugin, self.at.surface.id)))
            .size_full()
            .px(theme.space(Step::S))
            .pb(theme.space(Step::S))
            .overflow_y_scroll()
            .children(inside);
        div().relative().size_full().child(body).children(toasts).into_any_element()
    }

    fn escape(&self, _: &mut App) -> bool {
        self.bridge.upgrade().is_some_and(|bridge| bridge.takes_escape(&self.at))
    }

    fn told(&self, deed: PopupDeed, window: &mut Window, cx: &mut App) {
        self.window.set(Some(window.window_handle()));
        if let (PopupDeed::Seen(seen), Some(bridge)) = (deed, self.bridge.upgrade()) {
            bridge.surface_seen(&self.at, seen, cx);
            if !seen {
                bridge.views.borrow_mut().remove(&self.at);
                window.refresh();
            }
        }
    }
}

impl Bridge {
    pub fn press_popup(self: &Rc<Self>, plugin: &str, id: &str, cx: &mut App) {
        let at = At::new(plugin, Point::Window, id);
        let held = self.popups.borrow().get(&at).map(|held| held.popup.clone());
        if let Some(popup) = held.or_else(|| self.made(&at, cx)) {
            popup.update(cx, Popup::press);
        }
    }

    pub(super) fn close_popup(&self, plugin: &str, id: &str, cx: &mut App) {
        let held = self.popups.borrow().get(&At::new(plugin, Point::Window, id)).map(|held| held.popup.clone());
        if let Some(popup) = held {
            popup.update(cx, Popup::close);
        }
    }

    pub fn leave(&self, plugin: &str, cx: &mut App) -> Task<bool> {
        let held = self.popups.borrow();
        let open = held.iter().find(|(at, held)| &*at.plugin == plugin && held.popup.read(cx).is_open()).map(|(_, held)| held.popup.clone());
        drop(held);
        let Some(popup) = open else { return Task::ready(false) };
        let (left, plugin) = (popup.update(cx, Popup::leave), plugin.to_owned());
        cx.spawn(async move |_| left.await.inspect_err(|why| log::info!("the window under the pop-up of {plugin} did not come back: {why:?}")).is_ok())
    }

    fn made(self: &Rc<Self>, at: &At, cx: &mut App) -> Option<Entity<Popup>> {
        let plugins = self.kernel()?.plugins();
        let manifest = plugins.iter().find(|one| one.id == at.plugin)?.manifest.as_ref()?;
        let point = manifest.points.iter().find(|point| point.id == at.surface.id && is_popup(point))?;
        let (width, height) = wanted(point);
        let window = Rc::default();
        let host = Inside { bridge: Rc::downgrade(self), at: at.clone(), window: Rc::clone(&window) };
        let locale = if self.chinese.get() { "zh-CN" } else { "en-US" };
        let spec = PopupSpec { name: point.title.get(locale).to_owned().into(), size: size(width, height), anchor: Anchor::Pointer, pinned: None, keep: Some(KEPT) };
        let popup = cx.new(|cx| Popup::new(spec, Rc::new(host), cx));
        let held = Held { popup: popup.clone(), room: (width as u32, height as u32), window };
        self.popups.borrow_mut().insert(at.clone(), held);
        Some(popup)
    }

    pub(super) fn popups_gone(&self, plugin: &Arc<str>, cx: &mut App) {
        let (gone, kept) = self.popups.take().into_iter().partition(|(at, _)| at.plugin == *plugin);
        self.popups.replace(kept);
        let gone: std::collections::HashMap<At, Held> = gone;
        for (at, held) in gone {
            self.shown.borrow_mut().remove(&at);
            held.popup.update(cx, Popup::close);
        }
    }

    pub(super) fn popup_room(&self, at: &At) -> Option<(u32, u32)> {
        self.popups.borrow().get(at).map(|held| held.room)
    }

    pub(super) fn tallest_list(&self, at: &At) -> Option<f32> {
        if at.surface.point == Point::Tray {
            return Some(app_shell_ui::tray::CARD_ROOM.1 as f32);
        }
        self.popup_room(at).map(|(_, height)| (height as f32 - AROUND_LIST).max(LEAST - AROUND_LIST))
    }

    pub(super) fn in_window(&self, at: &At, window: &mut Window, cx: &mut App, work: impl FnOnce(&mut Window, &mut App)) {
        if at.surface.point == Point::Tray {
            if let Some(own) = self.tray_window.get().filter(|_| self.shown.borrow().contains(at)) {
                drop(own.update(cx, |_, window, cx| {
                    work(window, cx);
                    window.refresh();
                }));
            }
            return;
        }
        if at.surface.point != Point::Window {
            return work(window, cx);
        }
        let own = self.popups.borrow().get(at).and_then(|held| held.window.get());
        if let Some(own) = own.filter(|_| self.shown.borrow().contains(at)) {
            drop(own.update(cx, |_, window, cx| work(window, cx)));
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn point(said: Value) -> PointEntry {
        serde_json::from_value(said).expect("a point")
    }

    #[test]
    fn a_pop_up_has_the_usual_size_unless_the_manifest_asks_for_another() {
        let usual = point(json!({ "kind": "plugin-window/v1", "id": "popup", "title": { "zh": "一", "en": "one" }, "window": "popup" }));
        assert!(is_popup(&usual));
        assert_eq!(wanted(&usual), USUAL);
        let wide = point(json!({ "kind": "plugin-window/v1", "id": "popup", "title": { "zh": "一", "en": "one" }, "window": "popup", "width": 640, "height": 90000 }));
        assert_eq!(wanted(&wide), (640.0, MOST));
    }

    #[test]
    fn other_windows_and_pages_are_no_pop_ups() {
        for other in [
            json!({ "kind": "plugin-window/v1", "id": "small", "title": { "zh": "一", "en": "one" }, "window": "panel" }),
            json!({ "kind": "island.page/v2", "id": "main", "title": { "zh": "一", "en": "one" }, "window": "popup" }),
        ] {
            assert!(!is_popup(&point(other)));
        }
    }
}
