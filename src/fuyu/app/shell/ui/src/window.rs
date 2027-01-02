use std::{cell::Cell, rc::Rc, time::Duration};

use app_shell_core::{
    arbiter::desk::Desk,
    open::scenes::Scene,
    place::{Edge, Stage, blocks_push, chosen_screen, place_sized, settle},
    settings::IslandSettings,
};
use app_shell_native::{Fullscreen, Kind, Panel, Point as Spot, Press, SceneSample, Screen, Signals, Told, nearest};
use gpui::{
    AppContext, AsyncApp, Bounds, Context, Keystroke, Modifiers, Window,
    WindowBackgroundAppearance, WindowBounds, WindowHandle, WindowKind, WindowOptions, point, px,
    size,
};

use crate::{
    drag::Ground,
    host::Host,
    island::{Island, Room, Seat},
    outline::SHOULDER,
};

const WIDEST: f32 = 1200.0;
const TALLEST: f32 = 760.0;
const MARGIN: f32 = 32.0;
const FALLBACK: Room = Room {
    width: 1920.0,
    height: 1080.0,
};

pub struct OpenIsland {
    pub host: Rc<dyn Host>,
    pub settings: IslandSettings,
    pub desk: Desk,
    pub signals: Signals,
    pub told: Told,
}

fn needed(settings: &IslandSettings, screen: &Screen) -> (f32, f32) {
    let whole = screen.work.width() as f32 / screen.scale;
    let tall = screen.work.height() as f32 / screen.scale;
    let panel = settings.largest_panel();
    let widest = (panel.width * settings.expanded_scale)
        .max(settings.widest_bar(f64::from(whole) / settings.collapsed_scale) * settings.collapsed_scale) as f32;
    (
        (widest + MARGIN + 2.0 * SHOULDER).max(WIDEST).min(whole),
        ((panel.height * settings.expanded_scale) as f32 + MARGIN).max(TALLEST).min(tall),
    )
}

fn room(settings: &IslandSettings, screen: Option<&Screen>) -> Room {
    screen.map_or(FALLBACK, |screen| {
        let (width, height) = needed(settings, screen);
        Room {
            width: f64::from(width - 2.0 * SHOULDER),
            height: f64::from(height),
        }
    })
}

pub(crate) fn closes_a_window(stroke: &Keystroke) -> bool {
    cfg!(target_os = "macos") && stroke.key == "w" && stroke.modifiers == Modifiers::command()
}

fn options() -> WindowOptions {
    let bounds = Bounds::new(point(px(0.0), px(0.0)), size(px(WIDEST), px(TALLEST)));
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: None,
        focus: false,
        show: false,
        kind: WindowKind::PopUp,
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        inactive_frame_interval: None,
        low_power_frame_interval: None,
        window_background: WindowBackgroundAppearance::Transparent,
        ..WindowOptions::default()
    }
}

#[derive(Clone)]
pub struct IslandRoute {
    relay: WindowHandle<Island>,
    current: Rc<Cell<Option<WindowHandle<Island>>>>,
}

impl From<WindowHandle<Island>> for IslandRoute {
    fn from(relay: WindowHandle<Island>) -> Self {
        Self { relay, current: Rc::default() }
    }
}

impl IslandRoute {
    pub fn handle(&self) -> WindowHandle<Island> {
        self.current.get().unwrap_or(self.relay)
    }

    pub fn relay(&self) -> WindowHandle<Island> {
        self.relay
    }
}

pub struct IslandWindows {
    pub route: IslandRoute,
    signals: Option<Rc<Signals>>,
    told: Told,
}

impl IslandWindows {
    pub async fn start(
        host: Rc<dyn Host>,
        settings: IslandSettings,
        desk: Desk,
        told: Told,
        cx: &mut AsyncApp,
    ) -> gpui::Result<Self> {
        let signals = Signals::listen(told.clone())
            .inspect_err(|error| log::error!("system messages unavailable: {error}"))
            .ok()
            .map(Rc::new);
        let mut options = options();
        let bounds = Bounds::new(point(px(0.0), px(0.0)), size(px(1.0), px(1.0)));
        options.window_bounds = Some(WindowBounds::Windowed(bounds));
        let relay = cx.update(|cx| cx.open_window(options, move |window, cx| {
            cx.new(|cx| {
                let mut island = Island::new(host, settings, desk, FALLBACK);
                island.relay = Some(window.window_handle());
                island.low_power = app_shell_native::low_power();
                island.set_hidden(true);
                island.set_ground(Ground::system(), cx);
                island.changed(window, cx);
                island
            })
        })).await?;
        Ok(Self { route: relay.into(), signals, told })
    }

    pub fn attached(&self) -> bool {
        self.route.current.get().is_some()
    }

    pub async fn attach(&self, cx: &mut AsyncApp) -> Result<(), String> {
        if self.attached() {
            return Ok(());
        }
        self.attach_panel(cx).await.inspect_err(|_| self.cancel_attach(cx))
    }

    fn cancel_attach(&self, cx: &mut AsyncApp) {
        drop(self.route.relay.update(cx, |island, _, _| {
            island.cancel_mount_focus();
            if island.has_panel() {
                island.unseat();
            }
        }));
    }

    async fn attach_panel(&self, cx: &mut AsyncApp) -> Result<(), String> {
        let (signals, told) = (self.signals.clone(), self.told.clone());
        let model = self.route.relay.update(cx, |_, _, cx| cx.entity())
            .map_err(|error| error.to_string())?;
        let handle = cx.update(|cx| cx.open_window(options(), move |window, cx| {
            let closing = told.clone();
            window.on_window_should_close(cx, move |_, _| {
                closing(app_shell_native::Moment::AskedToClose);
                false
            });
            match Panel::adopt(window, Kind::Island, told) {
                Ok(panel) => model.update(cx, |island, cx| {
                    island.sit_in(Seat { panel, signals });
                    #[cfg(target_os = "macos")]
                    island.arm_mac_haptic();
                    island.watch_carrying(window, cx);
                    island.sit(cx);
                }),
                Err(error) => log::error!("cannot attach the island: {error}"),
            }
            model
        })).await.map_err(|error| error.to_string())?;
        let ready = handle.update(cx, |island, window, cx| {
            if island.seat().is_none_or(|seat| !seat.panel.alive()) {
                window.remove_window();
                return false;
            }
            island.show(true, window, cx);
            island.finish_mount(window, cx);
            true
        }).unwrap_or(false);
        if !ready {
            return Err("the system could not attach the island".to_owned());
        }
        self.route.current.set(Some(handle));
        Ok(())
    }

    pub fn lost(&self, cx: &mut AsyncApp) {
        self.route.current.set(None);
        if let Some(signals) = &self.signals {
            signals.follow_presses(false);
        }
        drop(self.route.relay.update(cx, |island, window, cx| {
            island.unseat();
            island.set_hidden(true);
            island.fold(window, cx);
            island.show(false, window, cx);
        }));
    }

    pub fn detach(&self, cx: &mut AsyncApp) {
        let Some(handle) = self.route.current.take() else { return };
        if let Some(signals) = &self.signals {
            signals.follow_presses(false);
        }
        let panel = handle.update(cx, |island, _, _| island.seat().map(|seat| seat.panel.clone()));
        if let Ok(Some(panel)) = panel && panel.alive() && panel.in_front() {
            panel.give_back_keyboard(app_shell_native::Reason::Asked);
        }
        let removed = handle.update(cx, |island, window, cx| {
            island.show(false, window, cx);
            island.unseat();
            window.remove_window();
        });
        drop(self.route.relay.update(cx, |island, window, cx| {
            if removed.is_err() {
                island.unseat();
            }
            island.changed(window, cx);
        }));
    }
}

pub async fn open(asked: OpenIsland, cx: &mut AsyncApp) -> gpui::Result<WindowHandle<Island>> {
    let opening = cx.update(|cx| {
        cx.open_window(options(), move |window, cx| {
            let OpenIsland {
                host,
                settings,
                desk,
                signals,
                told,
            } = asked;
            let panel = Panel::adopt(window, Kind::Island, told).inspect_err(|error| {
                log::error!("nobody can look after the island window: {error}")
            });
            cx.new(|cx| {
                let mut island = Island::new(host, settings, desk, FALLBACK);
                #[cfg(target_os = "macos")]
                island.arm_mac_haptic();
                let seated = panel.map(|panel| island.sit_in(Seat { panel, signals: Some(Rc::new(signals)) }));
                island.set_ground(Ground::system(), cx);
                island.watch_carrying(window, cx);
                if seated.is_ok() {
                    island.set_hidden(true);
                    island.show(true, window, cx);
                }
                island
            })
        })
    });
    opening.await
}

impl Island {
    pub fn sit(&mut self, cx: &mut Context<Self>) {
        self.settle(false, cx);
    }

    pub(crate) fn settle(&mut self, after_draw: bool, cx: &mut Context<Self>) {
        let Some(layout) = self.put.layout().filter(|_| !self.put.is_dragging()) else {
            return;
        };
        let follows = self.follows() != app_shell_core::place::MonitorFollow::Primary
            && layout.real.len() > 1;
        if !follows
            || self
                .follow
                .at
                .is_some_and(|at| !layout.known.iter().any(|screen| screen.frame.contains(at)))
        {
            self.follow.clear();
        }
        let stage = self.stage_to_place();
        let settled = settle(&stage, &layout.known);
        let chosen = chosen_screen(&settled, &layout.known, layout.primary);
        let screen = chosen.map(|index| &layout.real[index]);
        let placed = screen.and_then(|screen| {
            let (width, height) = needed(self.settings(), screen);
            let size = (f64::from(width), f64::from(height));
            #[cfg(windows)]
            let stage = if !stage.under_menu_bar && app_shell_native::taskbar_at_top(screen.area, screen.work) {
                Stage { under_menu_bar: true, ..stage }
            } else {
                stage
            };
            let stage = Stage {
                resize_reach: (size.0 / stage.expanded_scale, size.1 / stage.expanded_scale),
                ..stage
            };
            place_sized(&stage, &layout.known, layout.primary, size)
        });
        if let Some(placed) = &placed {
            let scale = layout.known[placed.screen].scale;
            let at_once = self.put.sat(placed, scale, after_draw);
            if let (Some(area), Some(seat)) = (at_once, self.seat()) {
                seat.panel.soon(move |panel| panel.place(area));
            }
            if self.follow.position.is_none() && placed.save.is_some() {
                self.keep_position(placed.save, cx);
            }
        }
        let notch = placed.and_then(|placed| placed.stage.notch);
        self.set_notch(notch, cx);
        self.set_room(room(self.settings(), screen), cx);
        self.follow_screens(cx);
    }

    pub fn show(&mut self, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        if on {
            if !self.is_hidden() || self.relay == Some(window.window_handle()) {
                return;
            }
            if self.seat().map_or(self.relay.is_some(), |seat| !seat.panel.alive()) {
                return;
            }
            self.read_scene_before_show(window, cx);
            self.set_hidden(false);
            self.changed(window, cx);
            self.appear(true, window, cx);
        } else {
            self.cancel_mount_focus();
            self.appear(false, window, cx);
            if !self.is_hidden() {
                self.set_hidden(true);
                self.changed(window, cx);
            }
        }
    }

    fn on_target_screen(&self, panel: &Panel) -> bool {
        let Some(layout) = self.put.layout() else { return false };
        let Some(index) = chosen_screen(self.put.stage(), &layout.known, layout.primary) else {
            return false;
        };
        let target = &layout.real[index];
        let frame = panel.frame();
        target.area.overlap(&frame).is_some()
            && nearest(&layout.real, app_shell_native::Spot::Over(frame)) == Some(target)
    }

    fn read_scene_before_show(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(seat) = self.seat() else { return };
        let scenes = &self.settings().scenes;
        let fullscreen = scenes.watches_fullscreen()
            || (scenes.tucks_in.contains(&Scene::Apps)
                && scenes.apps.iter().any(|rule| rule.action.tucks()));
        if (fullscreen || self.watches_front()) && !self.on_target_screen(&seat.panel) {
            return;
        }
        let sample = self.read_scene(fullscreen);
        self.scene_on_show(sample, window, cx);
    }

    pub fn close_up(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.cancel_mount_focus();
        self.appear(false, window, cx);
        self.stop_showing(cx);
    }

    pub(crate) fn appear(&mut self, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        if on {
            self.follow_screens(cx);
        } else {
            self.end_resize(cx);
            self.reset_grip();
            self.set_down(cx);
            self.put_down(window, cx);
            self.follow.stop();
            self.pointer_moved(None, window, cx);
            self.end_at_rest();
            #[cfg(target_os = "macos")]
            self.forget_mac_hover();
        }
        if let Some(seat) = self.seat() {
            seat.panel.soon(move |panel| panel.show(on));
        }
    }

    fn read_fullscreen(&self, panel: &Panel) -> Fullscreen {
        panel.fullscreen(&self.never_fullscreen(), self.fullscreen)
    }

    fn read_scene(&self, fullscreen: bool) -> SceneSample {
        let mut sample = SceneSample { fullscreen: self.fullscreen, ..SceneSample::default() };
        let Some(seat) = self.seat() else { return sample };
        let panel = &seat.panel;
        match (fullscreen, self.watches_front()) {
            (true, true) => return panel.scene(&self.never_fullscreen(), self.fullscreen, self.front_app.clone()),
            (true, false) => sample.fullscreen = self.read_fullscreen(panel),
            (false, true) => sample.front = panel.front_app(self.front_app.clone()),
            (false, false) => {}
        }
        sample
    }

    pub fn hold_top(&mut self, at: Duration) {
        let Some(seat) = self.seat().filter(|seat| seat.panel.visible()) else {
            return;
        };
        let full = self.read_fullscreen(&seat.panel);
        self.keep_top(seat, full, at);
        self.fullscreen = full;
    }

    fn keep_top(&self, seat: &Seat, full: Fullscreen, at: Duration) {
        let rests = full.here || self.is_behind();
        let stage = self.put.stage();
        let above = stage.attached_edge == Some(Edge::Top) && !stage.under_menu_bar
            && !self.put.is_dragging();
        let target = self.put.window();
        if let Some(frame) = (cfg!(windows) && above && !rests).then(|| seat.panel.frame())
            && frame.top != target.top && let Some(layout) = self.put.layout()
            && let Some(index) = chosen_screen(stage, &layout.known, layout.primary)
        {
            let intended = (target.left, target.top);
            if blocks_push(stage, &layout.known[index], target.top, Some(intended), (frame.left, frame.top)) {
                log::info!(target: "app_island_visibility", "restoring top edge");
                seat.panel.soon(move |panel| panel.move_to(Spot { x: target.left, y: target.top }));
            }
        }
        seat.panel.soon(move |panel| {
            if let Some(note) = panel.hold_top(rests, above, at) {
                log::info!(target: "app_island_visibility", "top {note:?}");
                log::info!("staying on top: {note:?}");
            }
        });
    }

    pub fn look_above(&mut self, at: Duration, window: &mut Window, cx: &mut Context<Self>) {
        self.sample_low_power(app_shell_native::low_power(), cx);
        let visible = self.seat().filter(|seat| seat.panel.visible());
        let sample = self.read_scene(visible.is_some());
        if let Some(seat) = visible {
            self.keep_top(seat, sample.fullscreen, at);
        }
        self.look_around_with(sample, window, cx);
    }

    pub fn pressed(&mut self, press: Press, window: &mut Window, cx: &mut Context<Self>) {
        let Some(seat) = self.seat() else { return };
        let Some(at) = seat.signals.as_ref().and_then(|signals| signals.press_position(press)) else { return };
        if !self.accepts_presses(window) || !seat.panel.alive() || !seat.panel.visible() {
            return;
        }
        let (frame, scale) = (seat.panel.frame(), seat.panel.scale());
        let spot = (
            (at.x - frame.left) as f32 / scale,
            (at.y - frame.top) as f32 / scale,
        );
        if !self.reaches(spot) {
            self.pressed_outside(window, cx);
        }
    }
}
