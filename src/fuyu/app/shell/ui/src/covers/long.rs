use std::{cell::{Cell, RefCell}, rc::Rc};

use app_kit::{
    Theme,
    screen_pick::{LongAct, LongBar, LongShown},
    stage,
};
use app_shell_core::place::Rect;
use app_shell_native::{Kind, Moment, Panel, Pixels, Reason, Told, screens};
use futures::channel::oneshot;
use gpui::{
    AnyWindowHandle, App, AppContext, Bounds, Context, Entity, EventEmitter, Focusable, IntoElement, ParentElement, Render, Styled, Subscription, Window,
    WindowBackgroundAppearance, WindowBounds, WindowKind, WindowOptions, canvas, div, point, px, size,
};

const BORDER: i32 = 2;
const GAP: i32 = 12;
const EDGE: i32 = 8;
const GUESS: (f32, f32) = (232.0, 320.0);

pub(crate) fn bar_place(area: Rect, screen: Rect, bar: (i32, i32), gap: i32, edge: i32) -> (i32, i32) {
    let (width, height) = bar;
    let right = area.left + area.width + gap;
    let left = area.left - gap - width;
    let across = if right + width <= screen.left + screen.width - edge {
        right
    } else if left >= screen.left + edge {
        left
    } else {
        (area.left + area.width - width - gap).min(screen.left + screen.width - width - edge).max(screen.left + edge)
    };
    let down = area.top.min(screen.top + screen.height - height - edge).max(screen.top + edge);
    (across, down)
}

struct Spot {
    area: Rect,
    screen: Rect,
    scale: f32,
    measured: (i32, i32),
}

struct Kept {
    window: AnyWindowHandle,
    panel: Option<Panel>,
}

pub struct Longs {
    bar: Entity<LongBar>,
    spot: Spot,
    frame: Option<Kept>,
    sheet: Option<Kept>,
    over: Rc<Cell<bool>>,
    _heard: Subscription,
}

impl EventEmitter<LongAct> for Longs {}

struct Border;

impl Render for Border {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::of(cx);
        let accent = theme.colors.accent;
        stage(theme, div().size_full().border_2().border_color(accent))
    }
}

struct Sheet {
    bar: Entity<LongBar>,
    longs: gpui::WeakEntity<Longs>,
}

impl Render for Sheet {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let longs = self.longs.clone();
        let measure = canvas(
            move |bounds, _, cx| {
                let (width, height) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
                cx.defer(move |cx| drop(longs.update(cx, |longs, _| longs.measured(width, height))));
            },
            |_, (), _, _| {},
        )
        .absolute()
        .size_full();
        stage(Theme::of(cx), div().flex().items_start().child(div().relative().child(self.bar.clone()).child(measure)))
    }
}

fn holding(area: Rect) -> (Rect, f32) {
    let middle = (area.left + area.width / 2, area.top + area.height / 2);
    let found = screens().into_iter().find(|screen| middle.0 >= screen.area.left && middle.0 < screen.area.right && middle.1 >= screen.area.top && middle.1 < screen.area.bottom);
    let Some(screen) = found else { return (area, 1.0) };
    let scale = if cfg!(target_os = "macos") { 1.0 } else { screen.scale.max(0.1) };
    let whole = screen.area;
    (Rect::new(whole.left, whole.top, whole.width(), whole.height()), scale)
}

fn pixels(area: Rect) -> Pixels {
    Pixels { left: area.left, top: area.top, right: area.left + area.width, bottom: area.top + area.height }
}

fn options(area: Rect, scale: f32) -> WindowOptions {
    let logical = |length: i32| px(length as f32 / scale);
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(point(logical(area.left), logical(area.top)), size(logical(area.width), logical(area.height))))),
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

fn adopt(window: &Window, kind: Kind, told: Told) -> Option<Panel> {
    Panel::adopt(window, kind, told).inspect_err(|error| log::warn!("nobody can look after a long screenshot window: {error}")).ok()
}

impl Longs {
    pub fn open(area: Rect, cx: &mut App) -> Entity<Self> {
        let (screen, scale) = holding(area);
        let bar = cx.new(LongBar::new);
        cx.new(|cx| {
            let heard = cx.subscribe(&bar, |_: &mut Self, _, act: &LongAct, cx| cx.emit(*act));
            cx.on_release(|longs: &mut Self, cx| longs.remove(cx)).detach();
            let around = Rect::new(area.left - BORDER, area.top - BORDER, area.width + BORDER * 2, area.height + BORDER * 2);
            let guess = ((GUESS.0 * scale) as i32, (GUESS.1 * scale) as i32);
            let (left, top) = bar_place(area, screen, guess, GAP, EDGE);
            let longs = Self { bar: bar.clone(), spot: Spot { area, screen, scale, measured: (0, 0) }, frame: None, sheet: None, over: Rc::default(), _heard: heard };
            Self::make_frame(around, scale, cx);
            Self::make_sheet(Rect::new(left, top, guess.0, guess.1), scale, bar, cx);
            longs
        })
    }

    pub fn show(&mut self, shown: LongShown, cx: &mut Context<Self>) {
        self.bar.update(cx, |bar, cx| bar.show(shown, cx));
    }

    pub fn bar(&self) -> &Entity<LongBar> {
        &self.bar
    }

    pub fn windows(&self) -> usize {
        usize::from(self.frame.is_some()) + usize::from(self.sheet.is_some())
    }

    pub fn close(&mut self, cx: &mut Context<Self>) {
        self.over.set(true);
        self.remove(cx);
    }

    fn remove(&mut self, cx: &mut App) {
        self.over.set(true);
        for kept in [self.frame.take(), self.sheet.take()].into_iter().flatten() {
            let window = kept.window;
            if let Some(panel) = kept.panel {
                let (sender, answer) = oneshot::channel();
                panel.soon(move |panel| {
                    panel.give_back_keyboard(Reason::Asked);
                    panel.show(false);
                    _ = sender.send(());
                });
                cx.spawn(async move |cx| {
                    _ = answer.await;
                    drop(panel);
                    cx.update(|cx| drop(window.update(cx, |_, window, _| window.remove_window())));
                })
                .detach();
            } else {
                cx.defer(move |cx| drop(window.update(cx, |_, window, _| window.remove_window())));
            }
        }
    }

    fn make_frame(around: Rect, scale: f32, cx: &mut Context<Self>) {
        let panel: Rc<RefCell<Option<Panel>>> = Rc::default();
        let slot = Rc::clone(&panel);
        let opening = cx.open_window(options(around, scale), move |window: &mut Window, cx| {
            *slot.borrow_mut() = adopt(window, Kind::Popup, Rc::new(|_| {}));
            cx.new(|_| Border)
        });
        cx.spawn(async move |longs, cx| {
            let Ok(window) = opening.await.inspect_err(|error| log::error!("the frame of a long screenshot did not open: {error:#}")) else { return };
            let kept = Kept { window: window.into(), panel: panel.borrow_mut().take() };
            Self::finish_open(&longs, cx, kept, false, move |panel, over| {
                if let Some(panel) = panel {
                    panel.soon(move |panel| {
                        if over.get() {
                            return;
                        }
                        panel.keep_out_of_pictures(true);
                        panel.pass_through(true);
                        panel.fit(pixels(around));
                        panel.show(true);
                    });
                }
            });
        })
        .detach();
    }

    fn make_sheet(at: Rect, scale: f32, bar: Entity<LongBar>, cx: &mut Context<Self>) {
        let panel: Rc<RefCell<Option<Panel>>> = Rc::default();
        let slot = Rc::clone(&panel);
        let longs = cx.weak_entity();
        let (heard, app) = (longs.clone(), cx.to_async());
        let told: Told = Rc::new(move |moment: Moment| {
            if moment == Moment::ScreensChanged {
                let longs = heard.clone();
                app.spawn(async move |cx| drop(longs.update(cx, |_, cx| cx.emit(LongAct::Cancel)))).detach();
            }
        });
        let opening = cx.open_window(options(at, scale), move |window: &mut Window, cx| {
            *slot.borrow_mut() = adopt(window, Kind::Pin, told);
            window.focus(&bar.focus_handle(cx), cx);
            cx.new(|_| Sheet { bar, longs })
        });
        cx.spawn(async move |longs, cx| {
            let Ok(window) = opening.await.inspect_err(|error| log::error!("the bar of a long screenshot did not open: {error:#}")) else {
                drop(longs.update(cx, |_, cx| cx.emit(LongAct::Cancel)));
                return;
            };
            let kept = Kept { window: window.into(), panel: panel.borrow_mut().take() };
            Self::finish_open(&longs, cx, kept, true, move |panel, over| {
                if let Some(panel) = panel {
                    panel.soon(move |panel| {
                        if over.get() {
                            return;
                        }
                        panel.keep_out_of_pictures(true);
                        panel.fit(pixels(at));
                        panel.show(true);
                        panel.take_keyboard(Reason::Asked);
                    });
                }
            });
        })
        .detach();
    }

    fn finish_open(
        longs: &gpui::WeakEntity<Self>,
        cx: &mut gpui::AsyncApp,
        kept: Kept,
        sheet: bool,
        present: impl FnOnce(Option<&Panel>, Rc<Cell<bool>>),
    ) {
        let panel = kept.panel.clone();
        match Self::keep(longs, cx, kept, sheet) {
            Ok(over) => present(panel.as_ref(), over),
            Err(kept) => {
                cx.update(|cx| drop(kept.window.update(cx, |_, window, _| window.remove_window())));
            }
        }
    }

    fn keep(longs: &gpui::WeakEntity<Self>, cx: &mut gpui::AsyncApp, kept: Kept, sheet: bool) -> Result<Rc<Cell<bool>>, Kept> {
        let mut spare = Some(kept);
        let mut over = None;
        drop(longs.update(cx, |longs, _| {
            if !longs.over.get() {
                let place = if sheet { &mut longs.sheet } else { &mut longs.frame };
                *place = spare.take();
                over = Some(Rc::clone(&longs.over));
            }
        }));
        match (spare, over) {
            (None, Some(over)) => Ok(over),
            (Some(kept), _) => Err(kept),
            (None, None) => unreachable!(),
        }
    }

    fn measured(&mut self, width: f32, height: f32) {
        let spot = &mut self.spot;
        let wanted = ((width * spot.scale).ceil() as i32, (height * spot.scale).ceil() as i32);
        let Some(panel) = self.sheet.as_ref().and_then(|kept| kept.panel.clone()) else { return };
        if wanted == spot.measured || wanted.0 <= 0 || wanted.1 <= 0 {
            return;
        }
        spot.measured = wanted;
        let (left, top) = bar_place(spot.area, spot.screen, wanted, GAP, EDGE);
        let at = Rect::new(left, top, wanted.0, wanted.1);
        panel.soon(move |panel| panel.fit(pixels(at)));
    }
}

#[cfg(test)]
mod tests {
    use app_kit::{Spec, Theme, install};
    use gpui::TestAppContext;

    use super::*;

    #[gpui::test]
    fn cancelled_open_never_schedules_panel_show_and_active_open_gets_cancel_flag(
        cx: &mut TestAppContext,
    ) {
        let longs = cx.update(|cx| {
            install(Theme::new(&Spec::default()), cx);
            let longs = Longs::open(Rect::new(100, 100, 400, 300), cx);
            longs.update(cx, Longs::close);
            longs
        });
        cx.run_until_parked();
        let extra = cx.add_window(|_, _| Border);
        let presented = Rc::new(Cell::new(false));
        let mark = Rc::clone(&presented);
        let weak = longs.downgrade();
        let mut async_cx = cx.to_async();
        Longs::finish_open(
            &weak,
            &mut async_cx,
            Kept { window: extra.into(), panel: None },
            true,
            move |_, _| mark.set(true),
        );
        cx.run_until_parked();
        assert!(!presented.get());
        assert!(cx.windows().is_empty());

        let live = cx.update(|cx| Longs::open(Rect::new(100, 100, 400, 300), cx));
        cx.run_until_parked();
        cx.update(|cx| {
            if let Some(old) = live.update(cx, |longs, _| longs.sheet.take()) {
                drop(old.window.update(cx, |_, window, _| window.remove_window()));
            }
        });
        let extra = cx.add_window(|_, _| Border);
        let flag = Rc::new(RefCell::new(None));
        let seen = Rc::clone(&flag);
        let weak = live.downgrade();
        Longs::finish_open(
            &weak,
            &mut async_cx,
            Kept { window: extra.into(), panel: None },
            true,
            move |_, over| *seen.borrow_mut() = Some(over),
        );
        let over = flag.borrow_mut().take().expect("active open should present");
        assert!(!over.get());
        cx.update(|cx| live.update(cx, Longs::close));
        cx.run_until_parked();
        assert!(over.get());
        assert!(cx.windows().is_empty());
    }
}
