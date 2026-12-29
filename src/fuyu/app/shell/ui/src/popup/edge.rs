use std::rc::Rc;

use app_shell_core::{
    place::Rect,
    popup::{EdgeBar, EdgeRegion, edge_frame, logical},
};
use app_shell_native::{Screen, screens};
use gpui::{Context, size};

use super::{Popup, Stays, edge_drag::Resize, look::rect, reveal::AutoHide};

#[cfg(test)]
mod retarget;

pub(super) struct Docked {
    bar: EdgeBar,
    screen: Option<String>,
    requested: Option<Rect>,
    pub(super) waiting: bool,
    repairing: bool,
    moving: Option<Rc<()>>,
    pub(super) auto: Option<AutoHide>,
    pub(super) resize: Option<Resize>,
}

impl Docked {
    pub(super) fn current(&self) -> EdgeBar {
        let thickness = self.resize.as_ref().and_then(Resize::thickness).unwrap_or(self.bar.thickness);
        EdgeBar { thickness, ..self.bar }
    }

    pub(super) fn target<'a>(&mut self, screens: &'a [Screen]) -> Option<&'a Screen> {
        if let Some(area) = self.requested
            && let Some(screen) = screens.iter().find(|screen| rect(screen.area) == area)
        {
            self.screen = Some(screen.id.clone());
            self.requested = None;
        }
        screens.iter()
            .filter(|screen| screen.area.overlap(&screen.work).is_some() && screen.scale.is_finite() && screen.scale > 0.0)
            .max_by_key(|screen| (Some(&screen.id) == self.screen.as_ref(), screen.primary))
    }
}

impl Popup {
    pub fn on_edge(mut self, bar: EdgeBar, waiting: bool) -> Self {
        self.spec.stays = Stays::UntilClosed;
        self.spec.pinned = None;
        self.edge = Some(Docked { bar, screen: None, requested: None, waiting, repairing: false, moving: None, auto: None, resize: None });
        self
    }

    pub fn is_edge(&self) -> bool {
        self.edge.is_some()
    }

    pub fn retarget_edge(&mut self, area: Option<Rect>, cx: &mut Context<Self>) {
        let Some(edge) = &mut self.edge else { return };
        edge.screen = None;
        edge.moving = None;
        self.edge_screen(area, cx);
    }

    pub fn edge_screen(&mut self, area: Option<Rect>, cx: &mut Context<Self>) {
        let Some(edge) = &mut self.edge else { return };
        edge.requested = area;
        let first = std::mem::take(&mut edge.waiting);
        if first && self.is_open() {
            self.aim_edge();
            self.present(cx);
        } else {
            self.realign(cx);
        }
    }

    pub(super) fn aim_edge(&mut self) {
        if self.edge.as_ref().is_none_or(|edge| edge.waiting) {
            return;
        }
        self.aim_edge_among(&screens());
    }

    fn aim_edge_among(&mut self, screens: &[Screen]) {
        let Some(edge) = &mut self.edge else { return };
        if edge.resize.is_some() {
            self.at = None;
        }
        let Some(screen) = edge.target(screens) else {
            if let Some(auto) = &mut edge.auto {
                auto.layout(None);
            }
            return;
        };
        self.aim_edge_on(screen);
    }

    pub(super) fn aim_edge_on(&mut self, screen: &Screen) {
        let Some(edge) = &mut self.edge else { return };
        let Some(work) = screen.area.overlap(&screen.work) else { return };
        let scale = f64::from(screen.scale);
        let bar = edge.current();
        let frame = if let Some(auto) = &mut edge.auto {
            let region = EdgeRegion::new(bar, rect(screen.area), rect(work), scale);
            auto.layout(region.map(|region| (region, screen.scale)));
            region.map(|region| region.frame)
        } else {
            edge_frame(bar, rect(work), scale)
        };
        let Some(frame) = frame else { return };
        let room = logical(frame, screen.scale);
        self.spec.size = size(room.width as f32, room.height as f32);
        self.at = Some(frame);
    }

    pub(super) fn realign(&mut self, cx: &mut Context<Self>) {
        if !self.is_open() {
            return;
        }
        self.realign_among(&screens(), cx);
    }

    pub(super) fn realign_among(&mut self, screens: &[Screen], cx: &mut Context<Self>) {
        self.stop_edge_drag();
        let Some(edge) = &mut self.edge else { return };
        edge.moving = None;
        if edge.waiting {
            return;
        }
        edge.repairing = false;
        self.aim_edge_among(screens);
        if self.at.is_none() {
            return;
        }
        if self.edge_tucked() {
            self.report(cx);
            return;
        }
        if self.window.is_some() {
            if self.frame() != self.at {
                self.place_edge(cx);
            }
            self.moved(cx);
        }
    }

    fn place_edge(&mut self, cx: &mut Context<Self>) {
        let (Some(edge), Some(panel), Some(frame)) = (&mut self.edge, &self.panel, self.at) else { return };
        if edge.resize.is_some() {
            return self.put_edge(cx);
        }
        let pending = Rc::downgrade(edge.moving.insert(Rc::new(())));
        panel.soon(move |panel| {
            if pending.upgrade().is_some() && panel.alive() {
                Self::fit_panel(panel, frame);
            }
        });
    }

    pub(super) fn settle_edge(&mut self, cx: &mut Context<Self>) {
        if self.edge_tucked() {
            return;
        }
        if self.dragging_edge() {
            if self.frame() == self.at {
                self.report(cx);
            }
            return;
        }
        self.aim_edge();
        if self.at.is_none() {
            return;
        }
        if self.frame() != self.at && let Some(edge) = &mut self.edge && !edge.repairing {
            edge.repairing = true;
            self.place_edge(cx);
            self.moved(cx);
            return;
        }
        if let Some(edge) = &mut self.edge {
            edge.repairing = false;
        }
        self.report(cx);
    }
}

#[cfg(test)]
mod tests {
    use std::{cell::RefCell, rc::Rc};

    use app_kit::{Spec, Theme, install};
    use app_shell_core::{place::Edge, popup::{Anchor, WindowStyle}};
    use app_shell_native::{Moment, Pixels};
    use gpui::{
        AnyElement, App, AppContext, ExternalPaths, FileDropEvent, InteractiveElement, IntoElement, Modifiers, MouseButton,
        StatefulInteractiveElement, Styled, TestAppContext, VisualTestContext, Window, div, point, px,
    };

    use super::*;
    use crate::{PopupDeed, PopupHost, PopupSpec, popup::Looked};

    #[test]
    fn unplugging_never_replaces_the_requested_display_with_the_fallback() {
        let screen = |id: &str, primary: bool, x: i32| Screen {
            id: id.to_owned(), area: Pixels::new(x, 0, 1000, 800), work: Pixels::new(x, 20, 1000, 750),
            scale: 1.0, primary, notch: None,
        };
        let mut connected = vec![screen("main", true, 0), screen("external", false, -1000)];
        let mut dock = Docked {
            bar: EdgeBar { side: Edge::Right, thickness: 48, length: None },
            screen: None, waiting: false, repairing: false, moving: None, auto: None, resize: None,
            requested: Some(Rect::new(-1000, 0, 1000, 800)),
        };
        let mut pick = |screens: &[Screen]| dock.target(screens).map(|screen| screen.id.clone());
        assert_eq!(pick(&connected[..1]).as_deref(), Some("main"));
        assert_eq!(pick(&connected).as_deref(), Some("external"));
        assert_eq!(pick(&connected[..1]).as_deref(), Some("main"));
        connected[1].work = Pixels::default();
        assert_eq!(pick(&connected).as_deref(), Some("main"));
        connected[1] = screen("external", false, 1000);
        assert_eq!(pick(&connected).as_deref(), Some("external"));
        assert!(pick(&[]).is_none());
    }

    #[derive(Default)]
    struct Clicks(Rc<RefCell<Vec<MouseButton>>>, Rc<RefCell<Vec<std::path::PathBuf>>>);

    impl PopupHost for Clicks {
        fn content(&self, _: &mut Window, _: &mut App) -> AnyElement {
            let (left, right) = (self.0.clone(), self.0.clone());
            let files = self.1.clone();
            div()
                .id("plugin-content").role(gpui::Role::Group)
                .aria_label("content")
                .size_full()
                .on_drop(move |paths: &ExternalPaths, _, _| files.borrow_mut().extend_from_slice(paths.paths()))
                .on_mouse_down(MouseButton::Left, move |_, _, _| left.borrow_mut().push(MouseButton::Left))
                .on_mouse_down(MouseButton::Right, move |_, _, _| right.borrow_mut().push(MouseButton::Right))
                .into_any_element()
        }

        fn told(&self, _: PopupDeed, _: &mut Window, _: &mut App) {}
    }

    #[gpui::test]
    fn a_resizable_bar_passes_through_content_clicks_and_inner_edge_menus_and_files(cx: &mut TestAppContext) {
        let clicks = Rc::new(Clicks::default());
        let popup = cx.update(|cx| {
            install(Theme::new(&Spec::default()), cx);
            let spec = PopupSpec {
                name: "bar".into(), size: size(60.0, 200.0), anchor: Anchor::Center,
                pinned: None, keep: None, stays: Stays::UntilClosed,
            };
            let bar = EdgeBar { side: Edge::Right, thickness: 60, length: Some(200) };
            cx.new(|cx| Popup::seeing(Rc::new(Looked::default), spec, clicks.clone(), cx)
                .managed(WindowStyle::default(), false)
                .on_edge(bar, false)
                .resizable_edge(|_| app_shell_core::popup::EdgeOwner::Active))
        });
        cx.update(|cx| popup.update(cx, Popup::open));
        cx.run_until_parked();
        let mut view = VisualTestContext::from_window(cx.windows()[0], cx);
        view.update(|window, _| window.refresh());
        view.run_until_parked();
        let position = point(px(2.0), px(50.0));
        for (at, button) in [(point(px(20.0), px(50.0)), MouseButton::Left), (position, MouseButton::Right)] {
            view.simulate_mouse_down(at, button, Modifiers::default());
            view.simulate_mouse_up(at, button, Modifiers::default());
        }
        assert_eq!(*clicks.0.borrow(), [MouseButton::Left, MouseButton::Right]);
        let file = std::path::PathBuf::from("sample.txt");
        let paths = ExternalPaths(vec![file.clone()].into());
        view.simulate_event(FileDropEvent::Entered { position, paths });
        view.simulate_event(FileDropEvent::Pending { position });
        view.simulate_event(FileDropEvent::Submit { position });
        assert_eq!(*clicks.1.borrow(), [file]);
    }

    #[gpui::test]
    fn corners_belong_to_the_plugin_and_reopening_does_not_pin_or_duplicate(cx: &mut TestAppContext) {
        let clicks = Rc::new(Clicks::default());
        let bar = EdgeBar { side: Edge::Top, thickness: 36, length: Some(256) };
        let popup = cx.update(|cx| {
            install(Theme::new(&Spec::default()), cx);
            let spec = PopupSpec {
                name: "bar".into(),
                size: size(256.0, 36.0),
                anchor: Anchor::Pointer,
                pinned: Some((-400, 44)),
                keep: None,
                stays: Stays::UntilClosedWhereItWasPut,
            };
            cx.new(|cx| {
                Popup::seeing(Rc::new(Looked::default), spec, clicks.clone(), cx)
                    .managed(WindowStyle::default(), false)
                    .on_edge(bar, true)
            })
        });
        cx.update(|cx| popup.update(cx, Popup::open));
        cx.run_until_parked();
        assert!(cx.windows().is_empty());
        cx.update(|cx| popup.update(cx, |popup, cx| popup.edge_screen(None, cx)));
        cx.run_until_parked();
        let handle = cx.windows()[0];
        {
            let mut view = VisualTestContext::from_window(handle, cx);
            view.update(|window, _| window.refresh());
            view.run_until_parked();
            let room = view.update(|window, _| window.viewport_size());
            let first = point(px(2.0), px(2.0));
            let last = point(room.width - px(2.0), room.height - px(2.0));
            for position in [first, point(first.x, last.y), point(last.x, first.y), last] {
                let button = MouseButton::Left;
                view.simulate_mouse_down(position, button, Modifiers::default());
                view.simulate_mouse_up(position, button, Modifiers::default());
            }
            view.simulate_mouse_down(first, MouseButton::Right, Modifiers::default());
            view.simulate_mouse_up(first, MouseButton::Right, Modifiers::default());
        }
        assert_eq!(clicks.0.borrow()[..4], [MouseButton::Left; 4]);
        assert_eq!(clicks.0.borrow()[4..], [MouseButton::Right]);
        cx.update(|cx| popup.update(cx, |popup, cx| {
            popup.hear(Moment::Deactivated, cx);
            assert!(popup.is_open());
            popup.open(cx);
            popup.hear(Moment::Resumed, cx);
            assert!(!popup.is_pinned());
        }));
        cx.run_until_parked();
        assert_eq!(cx.windows(), [handle]);
        cx.update(|cx| popup.update(cx, Popup::close));
        assert!(!cx.read(|cx| popup.read(cx).is_open()));
    }
}
