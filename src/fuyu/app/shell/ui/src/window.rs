use std::{rc::Rc, time::Duration};

use app_shell_core::{
    arbiter::desk::Desk,
    open::scenes::Front,
    place::{Stage, chosen_screen, place_sized, settle},
    settings::IslandSettings,
};
use app_shell_native::{Kind, Panel, Point as Spot, Screen, Signals, Told};
use gpui::{
    AppContext, AsyncApp, Bounds, Context, Keystroke, Modifiers, Window,
    WindowBackgroundAppearance, WindowBounds, WindowHandle, WindowKind, WindowOptions, point, px,
    size,
};

use crate::{
    drag::{Ground, notch_of},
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
    let whole = screen.area.width() as f32 / screen.scale;
    let tall = screen.work.height() as f32 / screen.scale;
    let panel = settings.largest_panel();
    let widest = panel.width.max(settings.widest_bar(f64::from(whole))) as f32;
    (
        (widest + MARGIN + 2.0 * SHOULDER).max(WIDEST).min(whole),
        (panel.height as f32 + MARGIN).max(TALLEST).min(tall),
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
                let seated = panel.map(|panel| island.sit_in(Seat { panel, signals }));
                island.set_ground(Ground::system(), cx);
                island.watch_carrying(window, cx);
                if seated.is_ok() {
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
        let stage = self.stage_to_place();
        let settled = settle(&stage, &layout.known);
        let chosen = chosen_screen(&settled, &layout.known, layout.primary);
        let screen = chosen.map(|index| &layout.real[index]);
        let placed = screen.and_then(|screen| {
            let (width, height) = needed(self.settings(), screen);
            let size = (f64::from(width), f64::from(height));
            let stage = Stage {
                resize_reach: size,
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
            if placed.save.is_some() {
                self.keep_position(placed.save, cx);
            }
        }
        let notch = screen.filter(|_| self.put.is_home()).and_then(notch_of);
        self.set_notch(notch, cx);
        self.set_room(room(self.settings(), screen), cx);
        self.follow_screens(cx);
    }

    pub fn show(&mut self, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.appear(on, window, cx);
        if self.is_hidden() == on {
            self.set_hidden(!on);
            self.changed(window, cx);
        }
    }

    pub fn close_up(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.appear(false, window, cx);
        self.stop_showing(cx);
    }

    pub(crate) fn appear(&mut self, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        if on {
            self.follow_screens(cx);
        } else {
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

    pub fn hold_top(&mut self, at: Duration) {
        let Some(seat) = self.seat().filter(|seat| seat.panel.visible()) else {
            return;
        };
        let never = self.never_fullscreen();
        let full = seat.panel.fullscreen(&never, self.fullscreen);
        let rests = full.here || self.is_behind();
        seat.panel.soon(move |panel| {
            if let Some(note) = panel.hold_top(rests, false, at) {
                log::info!("staying on top: {note:?}");
            }
        });
        self.fullscreen = full;
    }

    pub fn look_above(&mut self, at: Duration, window: &mut Window, cx: &mut Context<Self>) {
        self.hold_top(at);
        let app = self
            .seat()
            .filter(|_| self.watches_front())
            .and_then(|seat| seat.panel.front_app(self.front_app.clone()));
        let front = app.clone().map(|app| Front {
            process: app.process,
            here: app.here,
            maximized: app.maximized,
            browser: app.browser,
        });
        self.front_app = app;
        self.look_around(front.as_ref(), window, cx);
    }

    pub fn pressed(&mut self, at: Spot, window: &mut Window, cx: &mut Context<Self>) {
        let outside = self.seat().is_some_and(|seat| {
            let (frame, scale) = (seat.panel.frame(), seat.panel.scale());
            let spot = (
                (at.x - frame.left) as f32 / scale,
                (at.y - frame.top) as f32 / scale,
            );
            !self.covers(spot)
        });
        if outside {
            self.pressed_outside(window, cx);
        }
    }
}
