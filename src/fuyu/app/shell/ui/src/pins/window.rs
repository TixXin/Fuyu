use std::rc::Rc;

use app_kit::context_menu::Menu;
use app_shell_native::{Kind, Moment, Panel, Point, Screen, Spot, Told, nearest};
use gpui::{
    App, AppContext, Bounds, Context, Task, Window, WindowBackgroundAppearance, WindowBounds,
    WindowHandle, WindowKind, WindowOptions, point, px, size,
};

use super::{Eyes, Pin, PinDeed, PinSpec, ink::Ink, rules};

fn scale_at(at: Point, screens: &[Screen]) -> f32 {
    nearest(screens, Spot::At(at)).map_or(1.0, |screen| screen.scale)
}

fn options(width: f32, height: f32) -> WindowOptions {
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(
            point(px(0.0), px(0.0)),
            size(px(width), px(height)),
        ))),
        titlebar: None,
        focus: false,
        show: false,
        kind: WindowKind::PopUp,
        is_movable: true,
        is_resizable: false,
        is_minimizable: false,
        inactive_frame_interval: None,
        low_power_frame_interval: None,
        window_background: WindowBackgroundAppearance::Transparent,
        ..WindowOptions::default()
    }
}

pub fn open_pin(spec: PinSpec, eyes: Eyes, cx: &mut App) -> Task<gpui::Result<WindowHandle<Pin>>> {
    let (width, height) = (
        spec.natural.0.clamp(16, 800) as f32,
        spec.natural.1.clamp(16, 600) as f32,
    );
    cx.open_window(options(width, height), move |window, cx| {
        cx.new(|cx| Pin::new(spec, eyes, window, cx))
    })
}

impl Pin {
    fn ears(window: &Window, cx: &mut Context<Self>) -> Told {
        let (pin, handle, app) = (cx.weak_entity(), window.window_handle(), cx.to_async());
        Rc::new(move |moment: Moment| {
            let pin = pin.clone();
            app.spawn(async move |cx| {
                drop(handle.update(cx, |_, window, cx| {
                    drop(pin.update(cx, |pin, cx| pin.hear(moment, window, cx)));
                }));
            })
            .detach();
        })
    }

    fn new(spec: PinSpec, eyes: Eyes, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let screens = (eyes.screens)();
        let pointer = (eyes.cursor)();
        let near = spec.at.or(pointer).unwrap_or_default();
        let (unit, backing) = if eyes.points {
            (1.0, window.scale_factor().max(0.1))
        } else {
            (scale_at(near, &screens).max(0.1), 1.0)
        };
        let zoom = rules::zoom(spec.zoom);
        let most = nearest(&screens, Spot::At(near)).map_or(f32::INFINITY, |screen| {
            rules::most_zoom(screen, spec.natural, backing)
        });
        let opened = rules::sized(spec.natural, zoom.min(most), backing);
        let extent = if spec.folded {
            rules::folded(opened, unit)
        } else {
            opened
        };
        let origin = match spec.at {
            Some(at) => rules::reached(rules::placed(at, extent), &screens),
            None => rules::by_pointer(pointer, extent, &screens),
        };
        let menu = cx.new(Menu::new);
        cx.subscribe(&menu, |pin, _, picked, cx| pin.picked(picked, cx))
            .detach();
        cx.observe_in(&menu, window, |pin, _, window, cx| {
            pin.menu_gone(window, cx)
        })
        .detach();
        let closing = cx.weak_entity();
        window.on_window_should_close(cx, move |_, cx| {
            drop(closing.update(cx, |_, cx| cx.emit(PinDeed::Closed)));
            false
        });
        cx.on_release(|pin, cx| {
            if let Some(texture) = pin.texture.take() {
                cx.drop_image(texture, None);
            }
        })
        .detach();
        let panel = Panel::adopt(window, Kind::Pin, Self::ears(window, cx))
            .inspect_err(|error| log::warn!("nobody can look after a pin window: {error}"))
            .ok();
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let mut pin = Self {
            eyes,
            source: spec.source,
            natural: spec.natural,
            name: spec.name,
            entries: spec.menu,
            zoom,
            most,
            opacity: rules::opacity(spec.opacity),
            folded: spec.folded,
            through: false,
            hidden: spec.hidden,
            origin,
            unit,
            backing,
            room: None,
            panel,
            focus,
            menu,
            drag: None,
            pressed: None,
            born: cx.background_executor().now(),
            wheeled: 0.0,
            texture: None,
            wanted: (0, 0),
            loading: None,
            settling: None,
            said: None,
            ink: Ink::Off,
        };
        pin.apply(window, cx);
        pin.load(window, cx);
        let frame = pin.frame();
        if let Some(panel) = &pin.panel
            && !pin.hidden
        {
            panel.soon(move |panel| {
                panel.fit(frame);
                panel.show(true);
            });
            if spec.focus {
                pin.take_keys(window, cx);
            }
        }
        pin
    }

    pub(super) fn watch_backing(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let scale = window.scale_factor().max(0.1);
        if self.eyes.points && scale != self.backing {
            self.backing = scale;
            cx.defer_in(window, |pin, window, cx| {
                pin.bound();
                pin.reach();
                pin.apply(window, cx);
                pin.load(window, cx);
            });
        }
    }
}
