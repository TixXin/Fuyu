use std::{rc::Rc, time::Duration};

use app_shell_core::{
    arbiter::desk::Desk,
    open::scenes::Front,
    place::{MonitorFollow, Notch},
    settings::IslandSettings,
};
use app_shell_native::{
    Kind, Panel, Pixels as Area, Point as Spot, Screen, Signals, Told, screens,
};
use gpui::{
    AppContext, AsyncApp, Bounds, Context, Window, WindowBackgroundAppearance, WindowBounds,
    WindowHandle, WindowKind, WindowOptions, point, px, size,
};

use crate::{
    follow::Follow,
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

fn home(follow: &Follow, by: MonitorFollow) -> Option<Screen> {
    follow.home(&screens(), by).cloned()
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

const fn top(screen: &Screen) -> i32 {
    if cfg!(windows) {
        screen.work.top
    } else {
        screen.area.top
    }
}

fn stage_area(settings: &IslandSettings, screen: &Screen) -> Area {
    let whole = |length: f32| (length * screen.scale).round() as i32;
    let (width, height) = needed(settings, screen);
    let width = whole(width).min(screen.area.width());
    let height = whole(height).min(screen.area.height());
    let left = screen.area.left + (screen.area.width() - width) / 2;
    Area::new(left, top(screen), width, height)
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
            let room = room(
                &settings,
                home(&Follow::default(), settings.screen).as_ref(),
            );
            let panel = Panel::adopt(window, Kind::Island, told).inspect_err(|error| {
                log::error!("nobody can look after the island window: {error}")
            });
            cx.new(|cx| {
                let mut island = Island::new(host, settings, desk, room);
                if let Ok(panel) = panel {
                    island.sit_in(Seat { panel, signals }, room, cx);
                    island.sit(cx);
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
        let screen = home(&self.follow, self.follows());
        if let (Some(seat), Some(screen)) = (self.seat(), &screen) {
            let area = stage_area(self.settings(), screen);
            seat.panel.soon(move |panel| panel.place(area));
        }
        let notch = screen.as_ref().and_then(|screen| {
            let notch = screen.notch.as_ref()?;
            let side = |length: i32| f64::from(length as f32 / screen.scale);
            Some(Notch::real(side(notch.width()), side(notch.height())))
        });
        self.set_notch(notch, cx);
        self.set_room(room(self.settings(), screen.as_ref()), cx);
        self.follow_screens(cx);
    }

    pub fn show(&mut self, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        if on {
            self.follow_screens(cx);
        } else {
            self.follow.stop();
            self.pointer_moved(None, window, cx);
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
        seat.panel.soon(move |panel| {
            if let Some(note) = panel.hold_top(full.here, false, at) {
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
