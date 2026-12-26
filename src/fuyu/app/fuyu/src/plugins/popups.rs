use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    rc::{Rc, Weak},
    sync::Arc,
    time::Duration,
};

use app_kernel::{Kernel, WindowAt};
use app_kit::{Size as Step, Theme};
use app_shell_core::popup::Anchor;
use app_shell_ui::{Popup, PopupDeed, PopupHost, PopupSpec, Stays};
use fuyu_api::{Point, PointEntry};
use gpui::{
    AnyElement, AnyWindowHandle, App, AppContext, Entity, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled,
    Task, Window, canvas, div, size,
};
use serde_json::Value;

use super::bridge::{At, Bridge};

const POPUP: &str = "popup";
const SMALL: &str = "small";
const CENTER: &str = "center";
const USUAL: (f32, f32) = (380.0, 559.0);
const LEAST: f32 = 240.0;
const MOST: f32 = 900.0;
const AROUND_LIST: f32 = 140.0;
const KEPT: Duration = Duration::from_secs(60);

pub(super) struct Held {
    popup: Entity<Popup>,
    window: Rc<Cell<Option<AnyWindowHandle>>>,
}

type Keep = Rc<dyn Fn(Put, &mut App)>;
pub type Put = BTreeMap<String, (i32, i32)>;

#[derive(Default)]
pub(super) struct Places {
    put: RefCell<Put>,
    keep: RefCell<Option<Keep>>,
}

fn stays(point: &PointEntry) -> Option<Stays> {
    let window = point.extra.get("window").and_then(Value::as_str).filter(|_| point.kind == Point::Window)?;
    let aimed = ["at", "at_setting"].iter().any(|name| point.extra.contains_key(*name));
    match window {
        POPUP => Some(Stays::WhileUsed),
        SMALL if aimed => Some(Stays::UntilClosed),
        SMALL => Some(Stays::UntilClosedWhereItWasPut),
        _ => None,
    }
}

fn anchor(kernel: &Kernel, plugin: &str, point: &PointEntry, stays: Stays) -> Anchor {
    match kernel.chosen(plugin, &point.extra, "at").as_deref() {
        Some(CENTER) => Anchor::Center,
        None if stays != Stays::WhileUsed => Anchor::Center,
        _ => Anchor::Pointer,
    }
}

fn wanted(point: &PointEntry) -> (f32, f32) {
    let side = |name: &str, usual: f32| {
        let asked = point.extra.get(name).and_then(Value::as_f64).map(|side| side as f32);
        asked.unwrap_or(usual).clamp(LEAST, MOST)
    };
    (side("width", USUAL.0), side("height", USUAL.1))
}

struct Inside {
    bridge: Weak<Bridge>,
    at: At,
    window: Rc<Cell<Option<AnyWindowHandle>>>,
    stays: Stays,
}

impl PopupHost for Inside {
    fn content(&self, _: &mut Window, cx: &mut App) -> AnyElement {
        let theme = Theme::of(cx);
        let inside = self.bridge.upgrade().and_then(|bridge| bridge.element(&self.at));
        let toasts = inside.as_ref().and_then(|view| view.read(cx).toasts());
        let (host, at) = (self.bridge.clone(), self.at.clone());
        let measure = canvas(move |bounds, window, cx| {
            let Some(bridge) = host.upgrade() else { return };
            let own = bridge.popups.borrow().get(&at).and_then(|held| held.window.get());
            if own == Some(window.window_handle()) {
                bridge.measured(&at, (f32::from(bounds.size.width) as u32, f32::from(bounds.size.height) as u32), cx);
            }
        }, |_, (), _, _| {}).absolute().size_full();
        let body = div()
            .id(SharedString::from(format!("plugin-popup {}#{}", self.at.plugin, self.at.surface.id)))
            .size_full()
            .overflow_y_scroll()
            .children(inside);
        let content = div().relative().size_full().child(measure).child(body).children(toasts);
        div().size_full().px(theme.space(Step::S)).pb(theme.space(Step::S)).child(content).into_any_element()
    }

    fn escape(&self, _: &mut App) -> bool {
        self.bridge.upgrade().is_some_and(|bridge| bridge.takes_escape(&self.at))
    }

    fn told(&self, deed: PopupDeed, window: &mut Window, cx: &mut App) {
        let Some(bridge) = self.bridge.upgrade() else { return };
        if !bridge.popups.borrow().get(&self.at).is_some_and(|held| Rc::ptr_eq(&held.window, &self.window)) {
            return;
        }
        self.window.set(Some(window.window_handle()));
        if let PopupDeed::Pinned(place) = deed
            && self.stays != Stays::UntilClosed
        {
            bridge.put_down(&self.at, place, cx);
        }
        if let PopupDeed::Seen(seen) = deed {
            bridge.surface_seen(&self.at, seen, cx);
            if !seen {
                bridge.views.borrow_mut().remove(&self.at);
                bridge.rooms.borrow_mut().remove(&self.at);
                self.window.set(None);
            }
            window.refresh();
        }
    }
}

impl Bridge {
    pub fn press_popup(self: &Rc<Self>, plugin: &str, id: &str, cx: &mut App) {
        if let Some((popup, anchor)) = self.aimed(plugin, id, cx) {
            popup.update(cx, |popup, cx| {
                popup.aim_from(anchor);
                popup.press(cx);
            });
        }
    }

    pub(super) fn open_popup(&self, plugin: &str, id: &str, at: Option<WindowAt>, cx: &mut App) {
        let Some(me) = self.me.upgrade() else { return };
        let asked = at.map(|at| match at {
            WindowAt::Pointer => Anchor::Pointer,
            WindowAt::Center => Anchor::Center,
        });
        if let Some((popup, anchor)) = me.aimed(plugin, id, cx) {
            popup.update(cx, |popup, cx| {
                popup.aim_from(anchor);
                popup.open_at(asked, cx);
            });
        }
    }

    fn aimed(self: &Rc<Self>, plugin: &str, id: &str, cx: &mut App) -> Option<(Entity<Popup>, Anchor)> {
        let at = At::new(plugin, Point::Window, id);
        let kernel = self.kernel()?;
        let plugins = kernel.plugins();
        let manifest = plugins.iter().find(|one| one.id == at.plugin)?.manifest.as_ref()?;
        let point = manifest.points.iter().find(|point| point.id == id)?;
        let stays = stays(point)?;
        let held = self.popups.borrow().get(&at).map(|held| held.popup.clone());
        let popup = held.unwrap_or_else(|| self.made(&at, point, stays, cx));
        Some((popup, anchor(&kernel, plugin, point, stays)))
    }

    pub fn keeps_windows(&self, put: Put, keep: impl Fn(Put, &mut App) + 'static) {
        *self.places.put.borrow_mut() = put;
        *self.places.keep.borrow_mut() = Some(Rc::new(keep));
    }

    fn put_down(&self, at: &At, place: Option<(i32, i32)>, cx: &mut App) {
        let key = at.name();
        let latest = {
            let mut put = self.places.put.borrow_mut();
            match place {
                Some(place) => put.insert(key, place),
                None => put.remove(&key),
            };
            put.clone()
        };
        let keep = self.places.keep.borrow().clone();
        if let Some(keep) = keep {
            keep(latest, cx);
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

    fn made(self: &Rc<Self>, at: &At, point: &PointEntry, stays: Stays, cx: &mut App) -> Entity<Popup> {
        let (width, height) = wanted(point);
        let window = Rc::default();
        let host = Inside { bridge: Rc::downgrade(self), at: at.clone(), window: Rc::clone(&window), stays };
        let pinned = self.places.put.borrow().get(&at.name()).copied().filter(|_| stays != Stays::UntilClosed);
        let spec = PopupSpec { name: point.title.get(self.locale()).to_owned().into(), size: size(width, height), anchor: Anchor::Pointer, pinned, keep: Some(KEPT), stays };
        let popup = cx.new(|cx| Popup::new(spec, Rc::new(host), cx));
        let held = Held { popup: popup.clone(), window };
        self.popups.borrow_mut().insert(at.clone(), held);
        popup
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
        self.rooms.borrow().get(at).copied().filter(|_| at.surface.point == Point::Window)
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
        if let Some(own) = self.wings.window_of(at) {
            drop(own.update(cx, |_, window, cx| {
                work(window, cx);
                window.refresh();
            }));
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
        assert_eq!(stays(&usual), Some(Stays::WhileUsed));
        assert_eq!(wanted(&usual), USUAL);
        let wide = point(json!({ "kind": "plugin-window/v1", "id": "popup", "title": { "zh": "一", "en": "one" }, "window": "popup", "width": 640, "height": 90000 }));
        assert_eq!(wanted(&wide), (640.0, MOST));
    }

    #[gpui::test]
    fn where_a_window_was_put_is_kept_and_forgotten_when_unpinned(cx: &mut gpui::TestAppContext) {
        let kept: Rc<RefCell<Put>> = Rc::default();
        let hears = Rc::clone(&kept);
        let (bridge, _teller) = Bridge::new(true);
        bridge.keeps_windows(Put::from([("@a/one#small".into(), (40, 60))]), move |put, _| *hears.borrow_mut() = put);
        let popup = At::new("@a/one", Point::Window, "popup");
        cx.update(|cx| bridge.put_down(&popup, Some((70, 80)), cx));
        assert_eq!(*kept.borrow(), Put::from([("@a/one#small".into(), (40, 60)), ("@a/one#popup".into(), (70, 80))]));
        cx.update(|cx| bridge.put_down(&popup, None, cx));
        assert_eq!(*kept.borrow(), Put::from([("@a/one#small".into(), (40, 60))]));
    }

    #[test]
    fn other_windows_and_pages_are_no_pop_ups() {
        for other in [
            json!({ "kind": "plugin-window/v1", "id": "small", "title": { "zh": "一", "en": "one" }, "window": "panel" }),
            json!({ "kind": "island.page/v2", "id": "main", "title": { "zh": "一", "en": "one" }, "window": "popup" }),
        ] {
            assert_eq!(stays(&point(other)), None);
        }
    }

    #[test]
    fn a_small_window_remembers_its_place_unless_the_manifest_says_where_it_goes() {
        let small = |more: &str| {
            let said = format!(r#"{{ "kind": "plugin-window/v1", "id": "w", "title": {{ "zh": "一", "en": "one" }}, "window": "small"{more} }}"#);
            stays(&serde_json::from_str(&said).expect("a point"))
        };
        assert_eq!(small(""), Some(Stays::UntilClosedWhereItWasPut));
        assert_eq!(small(r#", "at": "center""#), Some(Stays::UntilClosed));
        assert_eq!(small(r#", "at_setting": "place""#), Some(Stays::UntilClosed));
    }
}
