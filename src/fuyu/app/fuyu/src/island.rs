use std::time::{Duration, Instant};

use app_shell_native::{Fullscreen, Kind, Outline, Panel, Pixels as Area, Point as Spot, Reason, Screen, Signals, Told, screens};
use gpui::{
    App, AppContext, Bounds, Context, Entity, Focusable, FontWeight, InteractiveElement, IntoElement, KeyDownEvent, MouseButton, ParentElement, Render,
    StatefulInteractiveElement, Styled, Window, WindowBackgroundAppearance, WindowBounds, WindowKind, WindowOptions, black, div, point, px, size, white,
};
use gpui_base::{Input, input::InputState};

use crate::words::{Lang, Word};

const ROOM: (f32, f32) = (560.0, 300.0);
const FOLDED: (f32, f32) = (220.0, 36.0);
const OPEN: (f32, f32) = (520.0, 260.0);
const ROUND: (f32, f32) = (18.0, 28.0);
const TAKES: Duration = Duration::from_millis(240);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mood {
    Usual,
    Reopened,
    Safe,
}

pub struct Island {
    panel: Option<Panel>,
    signals: Signals,
    typed: Entity<InputState>,
    lang: Lang,
    mood: Mood,
    open: bool,
    share: f32,
    from: f32,
    moved: Option<Instant>,
    full: Fullscreen,
}

pub fn options() -> WindowOptions {
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(point(px(0.0), px(0.0)), size(px(ROOM.0), px(ROOM.1))))),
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

fn seat(screen: &Screen) -> Area {
    let whole = |length: f32| (length * screen.scale).round() as i32;
    let width = whole(ROOM.0);
    Area::new(screen.area.left + (screen.area.width() - width) / 2, screen.area.top, width, whole(ROOM.1))
}

fn ease(time: f32) -> f32 {
    1.0 - (1.0 - time.clamp(0.0, 1.0)).powi(3)
}

fn shape(share: f32) -> Outline {
    let between = |(from, to): (f32, f32)| from + (to - from) * share;
    let width = between((FOLDED.0, OPEN.0));
    Outline {
        left: (ROOM.0 - width) / 2.0,
        top: 0.0,
        width,
        height: between((FOLDED.1, OPEN.1)),
        top_radius: 0.0,
        bottom_radius: between(ROUND),
        shoulder: 0.0,
    }
}

fn on_shape(at: Spot, frame: Area, scale: f32, outline: &Outline) -> bool {
    let outline = outline.scaled(scale);
    let (x, y) = ((at.x - frame.left) as f32 - outline.left, (at.y - frame.top) as f32 - outline.top);
    (0.0..outline.width).contains(&x) && (0.0..outline.height).contains(&y)
}

impl Island {
    pub fn new(signals: Signals, told: Told, mood: Mood, lang: Lang, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let typed = cx.new(|cx| InputState::new(window, cx).placeholder(Word::TypeHere.text(lang)));
        let panel = Panel::adopt(window, Kind::Island, told).inspect_err(|error| log::error!("the island window cannot be looked after: {error}")).ok();
        let island = Self { panel, signals, typed, lang, mood, open: false, share: 0.0, from: 0.0, moved: None, full: Fullscreen::default() };
        island.sit();
        island.cut();
        if let Some(panel) = &island.panel {
            panel.soon(|panel| panel.show(true));
        }
        island
    }

    pub fn sit(&self) {
        let screens = screens();
        let screen = screens.iter().find(|screen| screen.primary).or_else(|| screens.first());
        if let (Some(panel), Some(screen)) = (&self.panel, screen) {
            let seat = seat(screen);
            panel.soon(move |panel| panel.place(seat));
        }
    }

    fn cut(&self) {
        if let Some(panel) = &self.panel {
            let outline = shape(self.share);
            panel.soon(move |panel| panel.outline(&[outline]));
        }
    }

    pub fn look_around(&mut self, at: Duration) {
        if let Some(panel) = &self.panel {
            let full = panel.fullscreen(&[], self.full);
            if full != self.full {
                log::info!("full screen: {full:?}");
                self.full = full;
            }
            panel.soon(move |panel| {
                if let Some(note) = panel.hold_top(full.here, false, at) {
                    log::info!("staying on top: {note:?}");
                }
            });
        }
    }

    pub fn unfold(&mut self, open: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.open == open {
            return;
        }
        self.open = open;
        self.from = self.share;
        self.moved = Some(Instant::now());
        self.signals.follow_presses(open);
        if !open && let Some(panel) = &self.panel {
            panel.soon(|panel| panel.give_back_keyboard(Reason::Asked));
            window.blur(cx);
        }
        cx.on_next_frame(window, Self::step);
    }

    fn step(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(moved) = self.moved else { return };
        let time = moved.elapsed().as_secs_f32() / TAKES.as_secs_f32();
        let to = if self.open { 1.0 } else { 0.0 };
        self.share = self.from + (to - self.from) * ease(time);
        if time >= 1.0 {
            self.moved = None;
        } else {
            cx.on_next_frame(window, Self::step);
        }
        self.cut();
        cx.notify();
    }

    pub fn pressed(&mut self, at: Spot, window: &mut Window, cx: &mut Context<Self>) {
        let outside = self.panel.as_ref().is_some_and(|panel| !on_shape(at, panel.frame(), panel.scale(), &shape(self.share)));
        if self.open && outside {
            self.unfold(false, window, cx);
        }
    }

    fn type_here(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(panel) = &self.panel {
            panel.soon(|panel| {
                if !panel.take_keyboard(Reason::Asked) {
                    log::warn!("the system would not hand over the keyboard");
                }
            });
            let field = self.typed.focus_handle(cx);
            window.focus(&field, cx);
        }
    }

    fn title(&self) -> &'static str {
        match self.mood {
            Mood::Usual => Word::Name,
            Mood::Reopened => Word::Reopened,
            Mood::Safe => Word::Safe,
        }
        .text(self.lang)
    }

    fn inside(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let field = div()
            .id("field")
            .p(px(10.0))
            .rounded(px(10.0))
            .bg(white().opacity(0.12))
            .on_mouse_down(MouseButton::Left, cx.listener(|island, _, window, cx| island.type_here(window, cx)))
            .child(Input::new(&self.typed));
        let fold = div()
            .id("fold")
            .px(px(12.0))
            .py(px(6.0))
            .rounded(px(8.0))
            .bg(white().opacity(0.12))
            .child(Word::Fold.text(self.lang))
            .on_click(cx.listener(|island, _, window, cx| island.unfold(false, window, cx)));
        div()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .p(px(20.0))
            .child(div().font_weight(FontWeight::SEMIBOLD).child(self.title()))
            .child(div().text_color(white().opacity(0.6)).child(Word::Pretend.text(self.lang)))
            .child(field)
            .child(div().flex().child(fold))
    }
}

impl Render for Island {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let outline = shape(self.share);
        let body = if self.open || self.share > 0.0 {
            div().w(px(OPEN.0)).opacity(self.share).child(self.inside(cx)).into_any_element()
        } else {
            div().size_full().flex().items_center().justify_center().child(self.title()).into_any_element()
        };
        let island = div()
            .id("island")
            .absolute()
            .left(px(outline.left))
            .top(px(outline.top))
            .w(px(outline.width))
            .h(px(outline.height))
            .rounded_b(px(outline.bottom_radius))
            .overflow_hidden()
            .bg(black())
            .text_color(white())
            .text_size(px(13.0))
            .on_click(cx.listener(|island, _, window, cx| {
                if !island.open && island.moved.is_none() {
                    island.unfold(true, window, cx);
                }
            }))
            .child(body);
        div()
            .size_full()
            .relative()
            .on_key_down(cx.listener(|island, key: &KeyDownEvent, window, cx| {
                if key.keystroke.key == "escape" {
                    island.unfold(false, window, cx);
                }
            }))
            .child(island)
    }
}

pub fn install(cx: &mut App) {
    gpui_base::init(cx);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_sits_in_the_middle_of_the_top_edge_at_any_scale() {
        let screen = |left, width, scale| {
            let area = Area::new(left, 0, width, 1080);
            Screen { id: String::new(), area, work: area, scale, primary: true, notch: None }
        };
        assert_eq!(seat(&screen(0, 1920, 1.0)), Area::new(680, 0, 560, 300));
        assert_eq!(seat(&screen(-3840, 3840, 1.5)), Area::new(-2340, 0, 840, 450));
    }

    #[test]
    fn a_press_beside_the_shape_is_outside() {
        let frame = Area::new(1000, 0, 840, 450);
        let folded = shape(0.0);
        assert!(on_shape(Spot { x: 1420, y: 10 }, frame, 1.5, &folded));
        assert!(!on_shape(Spot { x: 1420, y: 60 }, frame, 1.5, &folded));
        assert!(!on_shape(Spot { x: 1010, y: 10 }, frame, 1.5, &folded));
        assert!(on_shape(Spot { x: 1040, y: 300 }, frame, 1.5, &shape(1.0)));
    }

    #[test]
    fn the_shape_stays_inside_the_window() {
        for at in 0..=10 {
            let outline = shape(ease(at as f32 / 10.0));
            assert!(outline.left >= 0.0 && outline.left + outline.width <= ROOM.0 && outline.height <= ROOM.1);
        }
    }
}
