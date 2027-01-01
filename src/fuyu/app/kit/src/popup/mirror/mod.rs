#[cfg(target_os = "macos")]
mod mac;
#[cfg(not(target_os = "macos"))]
mod none;

use std::rc::Rc;

use gpui::{AnyElement, App, AppContext, Bounds, Context, Entity, IntoElement, ParentElement, Pixels, Render, RenderOnce, Styled, Subscription, WeakEntity, Window, WindowBackgroundAppearance, WindowBounds, WindowHandle, WindowKind, WindowOptions, div, px, size, transparent_black};

#[cfg(target_os = "macos")]
use mac::{Seat, can};
#[cfg(not(target_os = "macos"))]
use none::{Seat, can};

use super::CORNER;
use crate::{control::frame, glass, theme::{Radius, Theme, glassy, scope, unit}};

const PAD: f32 = 32.0;

pub(crate) type Drawn = Rc<dyn Fn(&mut Window, &mut App) -> AnyElement>;

pub(crate) struct Mirror {
    theme: Rc<Theme>,
    rem: Pixels,
    draw: Drawn,
    watch: Watch,
    at: Option<Bounds<Pixels>>,
    opening: bool,
    failed: bool,
    shown: Option<(WindowHandle<Image>, Seat)>,
    _closes: Subscription,
}

type Watch = Rc<dyn Fn(&mut Context<Image>) -> Subscription>;

struct Image {
    of: WeakEntity<Mirror>,
    _seen: [Subscription; 2],
}

#[derive(IntoElement)]
struct Body(Drawn);

impl RenderOnce for Body {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        (self.0)(window, cx)
    }
}

impl Render for Image {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(mirror) = self.of.upgrade() else { return div().into_any_element() };
        let mirror = mirror.read(cx);
        let (theme, draw) = (Rc::clone(&mirror.theme), Rc::clone(&mirror.draw));
        window.set_rem_size(mirror.rem);
        let sheet = frame(&theme)
            .size_full()
            .rounded(theme.around(Radius::Small, unit(CORNER)))
            .border_1()
            .border_color(transparent_black())
            .overflow_hidden()
            .bg(glass::lens(&theme))
            .child(Body(draw));
        scope(theme, div().size_full().p(px(PAD)).child(sheet)).into_any_element()
    }
}

pub(crate) fn mirror<T: 'static>(theme: &Rc<Theme>, of: &Entity<T>, draw: Drawn, window: &mut Window, cx: &mut App) -> Option<Entity<Mirror>> {
    if !glassy(cx) || theme.contrast || !can() {
        return None;
    }
    let rem = window.rem_size();
    let (first, weak, drawn) = (Rc::clone(theme), of.downgrade(), Rc::clone(&draw));
    let mirror = window.use_keyed_state("mirror", cx, move |_, cx: &mut Context<Mirror>| {
        let closes = cx.on_release(|mirror, cx| {
            if let Some(shown) = mirror.shown.take() {
                close(shown, cx);
            }
        });
        let watch: Watch = Rc::new(move |cx| weak.upgrade().map_or_else(|| Subscription::new(|| {}), |of| cx.observe(&of, |_, _, cx| cx.notify())));
        Mirror { theme: first, rem, draw: drawn, watch, at: None, opening: false, failed: false, shown: None, _closes: closes }
    });
    mirror.update(cx, |mirror, cx| {
        mirror.draw = draw;
        if mirror.rem != rem || !Rc::ptr_eq(&mirror.theme, theme) {
            mirror.rem = rem;
            mirror.theme = Rc::clone(theme);
            cx.notify();
        }
    });
    (!mirror.read(cx).failed).then_some(mirror)
}

fn close((window, seat): (WindowHandle<Image>, Seat), cx: &mut App) {
    cx.spawn(async move |cx| {
        seat.leave();
        drop(window.update(cx, |_, window, _| window.remove_window()));
    })
    .detach();
}

impl Mirror {
    pub(crate) fn follow(this: &Entity<Self>, at: Bounds<Pixels>, window: &Window, cx: &mut App) {
        let moved = this.update(cx, |mirror, _| mirror.at.replace(at) != Some(at));
        if !moved {
            return;
        }
        let weak = this.downgrade();
        window.defer(cx, move |window, cx| {
            drop(weak.update(cx, |mirror, cx| mirror.place(window, cx)));
        });
    }

    fn place(&mut self, over: &Window, cx: &mut Context<Self>) {
        let Some(at) = self.at else { return };
        let radius = self.theme.around(Radius::Small, unit(CORNER)).to_pixels(self.rem);
        if let Some((_, seat)) = &self.shown {
            let seat = seat.clone();
            cx.spawn(async move |_, _| seat.fit(at, px(PAD), radius)).detach();
            return;
        }
        if std::mem::replace(&mut self.opening, true) {
            return;
        }
        let Some(ground) = Seat::ground(over) else {
            self.fail(cx);
            return;
        };
        let whole = size(at.size.width + px(PAD * 2.0), at.size.height + px(PAD * 2.0));
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::new(gpui::Point::default(), whole))),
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
        };
        let (of, look, watch) = (cx.entity().downgrade(), self.theme.look, Rc::clone(&self.watch));
        cx.spawn(async move |mirror, cx| {
            let seated = Rc::new(std::cell::RefCell::new(None));
            let (kept, source) = (Rc::clone(&seated), of);
            let opening = cx.update(|cx| {
                let source = source.upgrade()?;
                Some(cx.open_window(options, move |window, cx| {
                    *kept.borrow_mut() = Seat::take(window, ground, look);
                    cx.new(|cx| Image { _seen: [cx.observe(&source, |_, _, cx| cx.notify()), watch(cx)], of: source.downgrade() })
                }))
            });
            let Some(opening) = opening else { return };
            let window = opening.await.ok();
            let seat = seated.borrow_mut().take();
            let Some(shown) = window.zip(seat.clone()) else {
                if let Some(window) = window {
                    drop(window.update(cx, |_, window, _| window.remove_window()));
                }
                drop(mirror.update(cx, |mirror, cx| mirror.fail(cx)));
                return;
            };
            let at = mirror.update(cx, |mirror, _| {
                mirror.shown = Some(shown);
                mirror.at
            });
            match (at, seat) {
                (Ok(Some(at)), Some(seat)) => seat.fit(at, px(PAD), radius),
                _ => drop(window.map(|window| window.update(cx, |_, window, _| window.remove_window()))),
            }
        })
        .detach();
    }

    fn fail(&mut self, cx: &mut Context<Self>) {
        self.failed = true;
        cx.notify();
        cx.refresh_windows();
    }
}
