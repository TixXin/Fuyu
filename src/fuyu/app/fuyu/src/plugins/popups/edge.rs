use std::{cell::RefCell, rc::Rc, sync::Arc};

use app_kernel::{Kernel, Status};
use app_kit::{Size as Step, Theme, scope};
use app_shell_core::{place::{Edge, Rect}, popup::{Anchor, EdgeBar, EdgeOwner, WindowStyle}};
use app_shell_native::keeps_out_of_pictures;
use app_shell_ui::{Popup, PopupSpec, Stays};
use fuyu_api::{Caller, Failure, PointEntry, Signal, SignalKind};
use fuyu_contracts_island::{EdgeSide, EdgeWindow, WindowAt, WindowKind};
use fuyu_system_capture::screen::{Displays, ScreenV1};
use futures::{StreamExt, channel::mpsc};
use gpui::{
    AnyElement, App, AppContext, Context, Entity, InteractiveElement, IntoElement, ParentElement,
    SharedString, StatefulInteractiveElement, Styled, canvas, div, size,
};

use super::{At, Bridge, Inside, KEPT, missing, stays, unsupported, wanted};

pub(super) fn fixed() -> Failure {
    Failure::new(Failure::UNSUPPORTED, "edge controls window position and size, omit at and bounds")
}

#[derive(Clone, PartialEq, Eq)]
pub(super) struct Plan {
    pub(super) stays: Stays,
    pub(super) aim: Anchor,
    edge: Option<EdgeBar>,
    display: Option<String>,
    auto_hide: bool,
    resizable: bool,
}

impl Plan {
    pub(super) fn new(point: &PointEntry, at: Option<WindowAt>, anchor: impl FnOnce(Stays) -> Anchor) -> Result<Self, Failure> {
        let edge = EdgeWindow::of(point)?;
        let stays = stays(point).ok_or_else(unsupported)?;
        let Some(edge) = edge else {
            return Ok(Self { stays, aim: anchor(stays), edge: None, display: None, auto_hide: false, resizable: false });
        };
        if at.is_some() {
            return Err(fixed());
        }
        Ok(Self {
            stays,
            aim: Anchor::Center,
            edge: Some(layout(&edge)?),
            display: edge.display.filter(|id| id != "primary"),
            auto_hide: edge.auto_hide,
            resizable: edge.resizable,
        })
    }

    pub(super) fn size(&self, point: &PointEntry) -> (u32, u32) {
        let Some(edge) = self.edge else {
            let (width, height) = wanted(point);
            return (width as u32, height as u32);
        };
        let length = edge.length.unwrap_or(1);
        if edge.side.is_side() { (edge.thickness, length) } else { (length, edge.thickness) }
    }

    pub(super) fn make(
        self, bridge: &Bridge, host: &Rc<Inside>, parent: Option<(At, Entity<Popup>)>, cx: &mut App,
    ) -> Result<Entity<Popup>, Failure> {
        let info = host.info.borrow();
        let private = info.hide_from_capture;
        if private && !keeps_out_of_pictures() {
            return Err(unsupported());
        }
        let style = WindowStyle { normal: info.kind == WindowKind::Normal, topmost: info.topmost, click_through: info.click_through };
        let pinned = bridge.places.put.borrow().get(&host.at.name()).copied().filter(|_| self.stays != Stays::UntilClosed);
        let spec = PopupSpec {
            name: info.title.clone().into(),
            size: size(info.bounds.width as f32, info.bounds.height as f32),
            anchor: self.aim, pinned, keep: Some(KEPT), stays: self.stays,
        };
        drop(info);
        let native = bridge.places.connected.get();
        let dock = self.edge.map(|bar| bridge.kernel().map(|kernel| (bar, kernel)).ok_or_else(missing)).transpose()?;
        let popup = cx.new(|cx| {
            let mut popup = Popup::new(spec, host.clone(), cx).managed(style, native);
            popup.hide_from_capture(private);
            let Some((bar, kernel)) = dock else { return popup };
            let mut popup = popup.on_edge(bar, self.display.is_some());
            if self.auto_hide || self.resizable {
                let check = owner(Arc::clone(&kernel), host.at.clone(), self.clone());
                if self.auto_hide {
                    popup = popup.auto_hide_edge(check.clone());
                }
                if self.resizable {
                    popup = popup.resizable_edge(check);
                }
            }
            watch(kernel, self.display, cx);
            popup
        });
        if let Some((_, source)) = parent {
            let frame = source.read(cx).frame_on_screen().ok_or_else(unsupported)?;
            popup.update(cx, |popup, cx| popup.beside(frame, cx));
        }
        Ok(popup)
    }
}

fn owner(kernel: Arc<Kernel>, at: At, declared: Plan) -> impl Fn(bool) -> EdgeOwner + Clone {
    let current = {
        let kernel = Arc::clone(&kernel);
        let plugin = at.plugin.clone();
        move || kernel.plugins().into_iter().find(|one| one.id == plugin).and_then(|one| one.manifest)
    };
    let previous = Rc::new(RefCell::new(current().map(|manifest| Arc::downgrade(&manifest))));
    move |confirm| {
        match kernel.status(&at.plugin) {
            Some(Status::Idle | Status::Running) => {}
            Some(Status::Starting | Status::Waiting { .. } | Status::Updating) => return EdgeOwner::Paused,
            _ => return EdgeOwner::Replaced,
        }
        if !confirm && previous.borrow().as_ref().is_some_and(|last| last.strong_count() > 0) {
            return EdgeOwner::Active;
        }
        let Some(manifest) = current() else { return EdgeOwner::Replaced };
        let next = Arc::downgrade(&manifest);
        if previous.borrow().as_ref().is_some_and(|last| last.ptr_eq(&next)) {
            return EdgeOwner::Active;
        }
        let id = at.surface.id.split('#').next().unwrap_or_default();
        let plan = manifest.points.iter().find(|point| point.kind == fuyu_api::Point::Window && point.id == id)
            .and_then(|point| Plan::new(point, None, |_| Anchor::Center).ok());
        if plan.as_ref() == Some(&declared) {
            *previous.borrow_mut() = Some(next);
            EdgeOwner::Paused
        } else {
            EdgeOwner::Replaced
        }
    }
}

fn layout(edge: &EdgeWindow) -> Result<EdgeBar, Failure> {
    let side = match edge.side {
        EdgeSide::Top => Edge::Top,
        EdgeSide::Bottom => Edge::Bottom,
        EdgeSide::Left => Edge::Left,
        EdgeSide::Right => Edge::Right,
        _ => return Err(unsupported()),
    };
    Ok(EdgeBar { side, thickness: edge.thickness, length: edge.length })
}

fn selected(displays: &Displays, id: &str) -> Option<Rect> {
    let area = displays.displays.iter().find(|display| display.id == id)?.bounds;
    Some(Rect::new(area.x, area.y, area.width, area.height))
}

fn watch(kernel: Arc<Kernel>, display: Option<String>, cx: &mut Context<Popup>) {
    let (send, mut events) = mpsc::unbounded();
    let changed = send.clone();
    let screens = kernel.listen(ScreenV1::displays(), &(), move |all| {
        _ = changed.unbounded_send(Some(all));
    }).inspect_err(|why| log::warn!("cannot watch displays for edge windows: {why}"));
    if display.is_some() {
        _ = send.unbounded_send(None);
    }
    let wake = Signal::<(), ()>::new("power/v1", "wake", SignalKind::Event);
    let power = kernel.listen(wake, &(), move |()| {
        _ = send.unbounded_send(None);
    }).inspect_err(|why| log::warn!("cannot watch resume for edge windows: {why}"));
    let task = cx.spawn(async move |popup, cx| {
        let _subscriptions = (screens, power);
        while let Some(event) = events.next().await {
            let area = if let Some(id) = display.as_deref() {
                let all = match event {
                    Some(all) => Some(all),
                    None => kernel.service::<ScreenV1>().displays(Caller::new(), ()).await.ok(),
                };
                all.and_then(|all| selected(&all, id))
            } else {
                None
            };
            if popup.update(cx, |popup, cx| popup.edge_screen(area, cx)).is_err() {
                break;
            }
        }
    });
    cx.on_release(move |_, _| drop(task)).detach();
}

impl Bridge {
    pub(super) fn is_edge(&self, at: &At, cx: &App) -> bool {
        self.popup(at).is_some_and(|popup| popup.read(cx).is_edge())
    }
}

impl Inside {
    pub(super) fn popup_content(&self, cx: &mut App) -> AnyElement {
        let bridge = self.bridge();
        let inside = bridge.as_ref().and_then(|bridge| bridge.element(&self.at));
        let toasts = inside.as_ref().and_then(|view| view.read(cx).toasts());
        if let Some(popup) = bridge.and_then(|bridge| bridge.popup(&self.at))
            && popup.read(cx).is_edge()
        {
            let content = div().relative().size_full().overflow_hidden().children(inside).children(toasts);
            if let Some(layers) = popup.read(cx).edge_layers() {
                layers.clear();
                let mouse = popup.downgrade();
                let keys = popup.downgrade();
                let content = content
                    .capture_any_mouse_down(move |_, _, cx| drop(mouse.update(cx, |popup, _| popup.edge_interaction())))
                    .capture_key_down(move |_, _, cx| drop(keys.update(cx, |popup, _| popup.edge_interaction())));
                return scope(Theme::of(cx), content).track_popups(Some(layers)).into_any_element();
            }
            return content.into_any_element();
        }
        let theme = Theme::of(cx);
        let (host, at) = (self.bridge.clone(), self.at.clone());
        let measure = canvas(move |bounds, window, cx| {
            let Some(bridge) = host.upgrade() else { return };
            let own = bridge.popups.borrow().get(&at).and_then(|held| held.host.window.get());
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
}

#[cfg(test)]
mod tests {
    use fuyu_api::{Point, Words};
    use fuyu_system_capture::screen::{Display, Rect as Area};
    use serde_json::json;

    use super::*;

    #[test]
    fn an_edge_window_ignores_saved_positions_and_rejects_temporary_anchors() {
        let mut point = PointEntry::new(Point::Window, "bar".to_owned(), Words::default());
        point.extra.insert("window".into(), json!("small"));
        let plain = Plan::new(&point, None, |_| Anchor::At((130, 50))).unwrap();
        assert!(!plain.auto_hide);
        assert_eq!(plain.stays, Stays::UntilClosedWhereItWasPut);
        assert_eq!(plain.aim, Anchor::At((130, 50)));
        point.extra.insert("edge".into(), json!({"side":"right", "thickness":28, "length":1200, "display":"21"}));
        let plan = Plan::new(&point, None, |_| panic!("free placement")).unwrap();
        assert!(!plan.auto_hide);
        assert!(!plan.resizable);
        assert_eq!(plan.size(&point), (28, 1200));
        assert_eq!(plan.stays, Stays::UntilClosed);
        assert_eq!(plan.display.as_deref(), Some("21"));
        point.extra.get_mut("edge").unwrap()["auto_hide"] = json!(true);
        let auto = Plan::new(&point, None, |_| panic!("free placement")).unwrap();
        assert!(auto.auto_hide);
        assert_eq!(auto.size(&point), (28, 1200));
        point.extra.get_mut("edge").unwrap()["resizable"] = json!(true);
        let adjustable = Plan::new(&point, None, |_| panic!("free placement")).unwrap();
        assert!(adjustable.auto_hide && adjustable.resizable && adjustable != auto);
        assert_eq!(adjustable.size(&point), (28, 1200));
        point.extra.get_mut("edge").unwrap()["auto_hide"] = json!(false);
        let always = Plan::new(&point, None, |_| panic!("free placement")).unwrap();
        assert!(always.resizable && !always.auto_hide && always != adjustable);
        for at in [WindowAt::Center, WindowAt::Pointer] {
            let error = Plan::new(&point, Some(at), |_| Anchor::Pointer).err().unwrap();
            assert!(error.is(Failure::UNSUPPORTED) && error.message.contains("edge"));
        }
    }

    #[test]
    fn a_display_id_uses_the_desktop_frame_without_rescaling_or_subtracting_system_bars() {
        let main = Area::new(0, 0, 1440, 900);
        let other = Area::new(-1680, -50, 1680, 1050);
        let work = Area::new(-1680, -22, 1680, 960);
        let displays = Displays::new(vec![
            Display::new("7".into(), main, main, 1.0, true),
            Display::new("21".into(), other, work, 2.0, false),
        ]);
        assert_eq!(selected(&displays, "21"), Some(Rect::new(-1680, -50, 1680, 1050)));
        assert_eq!(selected(&displays, "gone"), None);
    }
}
