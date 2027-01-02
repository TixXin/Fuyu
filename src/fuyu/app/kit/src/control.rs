use std::{cell::Cell, rc::Rc, time::{Duration, Instant}};

use gpui::{AbsoluteLength, AnyElement, App, Bounds, BoxShadow, Context, Div, ElementId, FontFeatureTag, FontFeatures, Global, Hsla, IntoElement, InteractiveElement, MouseMoveEvent, ParentElement, Pixels, Point, Render, SharedString, StatefulInteractiveElement, Styled, StyledText, TextOverflow, Window, WindowId, canvas, div, point, prelude::FluentBuilder, px, transparent_black};

use crate::{icon::{Icon, IconSource}, popup::placed, theme::{Radius, Size, Theme, area, unit}};

pub type Press = Rc<dyn Fn(&mut Window, &mut App)>;
pub type Choose<T> = Rc<dyn Fn(T, &mut Window, &mut App)>;
pub type Draw = Rc<dyn Fn(&mut Window, &mut App) -> AnyElement>;

const POINTER: f32 = 20.0;
const TIP_GAP: f32 = 6.0;
const TIP_EDGE: f32 = 8.0;
const TIP_WIDEST: f32 = 280.0;
const TALL: f32 = 64.0;
pub(crate) const RING: f32 = 1.5;
pub(crate) const FADED: f32 = 0.45;
pub(crate) const STRONG_RING: f32 = 3.0;
const EDGE: f32 = 1.5;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Opt {
    pub id: SharedString,
    pub label: SharedString,
    pub hint: SharedString,
    pub icon: Option<IconSource>,
    pub group: SharedString,
}

impl Opt {
    pub fn new(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self { id: id.into(), label: label.into(), ..Self::default() }
    }

    pub fn hint(mut self, hint: impl Into<SharedString>) -> Self {
        self.hint = hint.into();
        self
    }

    pub fn icon(mut self, icon: IconSource) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn group(mut self, group: impl Into<SharedString>) -> Self {
        self.group = group.into();
        self
    }
}

pub trait Ring: InteractiveElement + Styled + Sized {
    fn ring(self, theme: &Theme) -> Self {
        let (focus, gap) = (theme.colors.focus, theme.rim(theme.colors.base));
        self.border(ring_width(theme)).border_color(transparent_black()).focus_visible(move |style| style.border_color(focus).lined(STRONG_RING + EDGE, gap))
    }

    fn ring_when(self, shown: bool, theme: &Theme) -> Self {
        let gap = if shown { theme.rim(theme.colors.base) } else { transparent_black() };
        self.border(ring_width(theme)).border_color(if shown { theme.colors.focus } else { transparent_black() }).lined(STRONG_RING + EDGE, gap)
    }
}

impl<E: InteractiveElement + Styled> Ring for E {}

pub(crate) fn ring_width(theme: &Theme) -> AbsoluteLength {
    if theme.contrast { px(STRONG_RING).into() } else { unit(RING).into() }
}

pub(crate) trait Edged: Styled + Sized {
    fn edged(self, edge: Hsla) -> Self {
        self.lined(EDGE, edge)
    }

    fn lined(self, width: f32, color: Hsla) -> Self {
        if color.a == 0.0 { self } else { self.shadow(vec![BoxShadow::new(px(0.0), px(0.0), color).spread_radius(px(width)).inset()]) }
    }
}

impl<E: Styled> Edged for E {}

pub(crate) trait Outlined: ParentElement + Styled + Sized {
    fn outlined(mut self, edge: Hsla) -> Self {
        if edge.a == 0.0 {
            return self;
        }
        let mut line = div().absolute().inset_0().border(px(EDGE)).border_color(edge);
        line.style().corner_radii = self.style().corner_radii.clone();
        self.child(line)
    }

    fn chosen(self, on: bool, theme: &Theme) -> Self {
        self.outlined(if on { theme.colors.edge_on } else { transparent_black() })
    }
}

impl<E: ParentElement + Styled> Outlined for E {}

struct ClockOrigin(Instant);

impl Global for ClockOrigin {}

pub(crate) fn init_clock(cx: &mut App) {
    if !cx.has_global::<ClockOrigin>() {
        cx.set_global(ClockOrigin(cx.background_executor().now()));
    }
}

pub fn monotonic(cx: &App) -> Duration {
    let now = cx.background_executor().now();
    let origin = cx.try_global::<ClockOrigin>().map_or(now, |kept| kept.0);
    now.saturating_duration_since(origin)
}

pub(crate) fn clock(cx: &App) -> Duration {
    monotonic(cx)
}

pub(crate) fn by_keyboard(handle: &gpui::FocusHandle, window: &Window) -> bool {
    handle.is_focused(window) && window.last_input_was_keyboard()
}

#[derive(Default)]
struct PressedAt(Option<(WindowId, Point<Pixels>)>);

impl Global for PressedAt {}

const STILL: f32 = 12.0;

fn near(a: Point<Pixels>, b: Point<Pixels>) -> bool {
    (a.x - b.x).abs().max((a.y - b.y).abs()) < px(STILL)
}

pub(crate) fn note_press(window: &Window, at: Point<Pixels>, cx: &mut App) {
    cx.set_global(PressedAt(Some((window.window_handle().window_id(), at))));
}

fn note_move(window: &Window, at: Point<Pixels>, cx: &mut App) {
    let here = window.window_handle().window_id();
    if cx.try_global::<PressedAt>().and_then(|pressed| pressed.0).is_some_and(|(id, origin)| id == here && !near(at, origin)) {
        cx.global_mut::<PressedAt>().0 = None;
    }
}

pub(crate) fn watch_pointer() -> impl IntoElement {
    canvas(
        |_, _, _| {},
        |_, (), window, _| {
            window.on_mouse_event(|event: &MouseMoveEvent, phase, window, cx| {
                if phase.capture() {
                    note_move(window, event.position, cx);
                }
            });
        },
    )
    .absolute()
    .size_0()
}

fn rests_after_press(window: &Window, cx: &App) -> bool {
    let (here, at) = (window.window_handle().window_id(), window.mouse_position());
    cx.try_global::<PressedAt>().and_then(|pressed| pressed.0).is_some_and(|(id, origin)| id == here && near(at, origin))
}

#[derive(Clone, Copy, Debug, Default)]
struct Around {
    control: Bounds<Pixels>,
    area: Bounds<Pixels>,
}

impl Around {
    fn spot(&self, pointer: Point<Pixels>, size: gpui::Size<Pixels>) -> Point<Pixels> {
        let (gap, edge) = (px(TIP_GAP), px(TIP_EDGE));
        let tall = self.control.is_empty() || self.control.size.height > px(TALL);
        let (top, bottom) = if tall { (pointer.y, pointer.y) } else { (self.control.top(), self.control.bottom()) };
        let below = (bottom + gap).max(pointer.y + px(POINTER));
        let above = (top.min(pointer.y) - gap) - size.height;
        let lowest = self.area.bottom() - edge - size.height;
        let y = if below <= lowest {
            below
        } else if above >= self.area.top() {
            above
        } else {
            lowest.max(self.area.top())
        };
        let right = pointer.x.min(self.area.right() - edge);
        point((right - size.width).max(self.area.left() + edge), y)
    }
}

pub trait Tip: StatefulInteractiveElement + ParentElement + Sized {
    fn tip(self, words: SharedString, theme: &Rc<Theme>) -> Self {
        if words.is_empty() {
            return self;
        }
        let theme = Rc::clone(theme);
        let delay = theme.motion.tooltip;
        let around = Rc::new(Cell::new(Around::default()));
        let seen = Rc::clone(&around);
        let watch = canvas(
            move |bounds, window, cx| {
                let control = bounds.intersect(&window.content_mask().bounds);
                seen.set(Around { control, area: area(window, cx) });
            },
            |_, (), _, _| {},
        );
        self.child(watch.absolute().top_0().left_0().size_full()).tooltip_show_delay(delay).tooltip(move |window, cx| {
            use gpui::AppContext;
            if rests_after_press(window, cx) {
                return cx.new(|_| gpui::Empty).into();
            }
            let (around, pointer) = (around.get(), window.mouse_position());
            cx.new(|_| Bubble { words: words.clone(), theme: Rc::clone(&theme), around, pointer }).into()
        })
    }
}

impl<E: StatefulInteractiveElement + ParentElement> Tip for E {}

struct Bubble {
    words: SharedString,
    theme: Rc<Theme>,
    around: Around,
    pointer: Point<Pixels>,
}

impl Render for Bubble {
    fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let (around, pointer) = (self.around, self.pointer);
        let room = (around.area.size.width - px(TIP_EDGE * 2.0)).max(px(0.0));
        let bubble = frame(&self.theme)
            .debug_selector(|| "tip".into())
            .max_w(unit(TIP_WIDEST).to_pixels(window.rem_size()).min(room))
            .px(self.theme.space(Size::M))
            .py(self.theme.space(Size::Xs))
            .rounded(self.theme.radius(Radius::Small))
            .bg(self.theme.colors.popup)
            .border_1()
            .border_color(self.theme.colors.line)
            .sized(&self.theme, Size::S)
            .child(self.words.clone());
        placed(move |size| around.spot(pointer, size)).child(bubble)
    }
}

pub(crate) trait Lettered: Styled + Sized {
    fn sized(self, theme: &Theme, size: Size) -> Self {
        self.text_size(theme.text_size(size)).line_height(theme.line_height(size))
    }
}

impl<E: Styled> Lettered for E {}

pub(crate) fn clipped(id: impl Into<ElementId>, label: SharedString, window: &mut Window, cx: &mut App) -> (Div, SharedString) {
    let is_cut = window.use_keyed_state((id.into(), "cut"), cx, |_, _| false);
    let tip = if *is_cut.read(cx) { label.clone() } else { SharedString::default() };
    let styled = StyledText::new(label.clone());
    let layout = styled.layout().clone();
    let watch = canvas(
        move |_, _, cx| {
            let over = layout.len() != label.len() || layout.text() != label.as_ref();
            if *is_cut.read(cx) != over {
                cx.defer(move |cx| is_cut.update(cx, |cut, cx| {
                    *cut = over;
                    cx.notify();
                }));
            }
        },
        |_, (), _, _| {},
    );
    (div().min_w_0().cut().child(styled).child(watch.absolute().size_0()), tip)
}

pub(crate) const DOTS: SharedString = SharedString::new_static("...");

pub trait Cut: Styled + Sized {
    fn cut(self) -> Self {
        self.whitespace_nowrap().dotted()
    }

    fn dotted(self) -> Self {
        self.overflow_hidden().text_overflow(TextOverflow::Truncate(DOTS))
    }
}

impl<E: Styled> Cut for E {}

pub(crate) fn frame(theme: &Theme) -> Div {
    use gpui::FontFallbacks;
    #[cfg(target_os = "macos")]
    const FALLBACKS: &[&str] = &["PingFang SC", "Apple Color Emoji"];
    #[cfg(not(target_os = "macos"))]
    const FALLBACKS: &[&str] = &["Microsoft YaHei UI", "Microsoft YaHei", "Segoe UI Emoji"];
    let mut made = div().sized(theme, Size::M).text_color(theme.colors.text);
    let style = made.text_style();
    style.font_family = Some(theme.font.clone());
    style.font_fallbacks = Some(FontFallbacks::from_fonts(FALLBACKS.iter().map(|name| (*name).to_owned()).collect()));
    made
}

pub(crate) fn mark(on: bool, multiple: bool, theme: &Theme) -> Div {
    let colors = theme.colors;
    div()
        .flex_none()
        .size(unit(16.0))
        .flex()
        .items_center()
        .justify_center()
        .map(|mark| if multiple { mark.rounded(unit(4.0)) } else { mark.rounded_full() })
        .border(unit(1.5))
        .border_color(if on { colors.accent } else { colors.faint })
        .when(on, |mark| mark.bg(colors.accent).text_color(colors.on_accent))
        .when(on && multiple, |mark| mark.child(Icon::new("check").size(Size::Xs)))
        .when(on && !multiple, |mark| mark.child(div().size(unit(6.0)).rounded_full().bg(colors.on_accent)))
}

pub(crate) fn even_digits() -> FontFeatures {
    FontFeatures::new("tnum".parse::<FontFeatureTag>().ok().map(|tag| (tag, 1)))
}

pub fn plain_key(event: &gpui::KeyDownEvent) -> Option<&str> {
    let held = event.keystroke.modifiers;
    (!held.control && !held.alt && !held.platform && !held.function).then_some(event.keystroke.key.as_str())
}

pub(crate) fn step_index(key: &str, at: usize, count: usize) -> Option<usize> {
    if count == 0 {
        return None;
    }
    let last = count - 1;
    Some(match key {
        "left" | "up" => at.checked_sub(1).unwrap_or(last),
        "right" | "down" => if at >= last { 0 } else { at + 1 },
        "home" => 0,
        "end" => last,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_edge_is_drawn_only_in_high_contrast() {
        let made = |contrast| {
            let theme = Theme::new(&crate::Spec { contrast, ..crate::Spec::default() });
            let mut style = gpui::StyleRefinement::default().edged(theme.colors.edge_over);
            (style.style().box_shadow.clone(), ring_width(&theme))
        };
        let (plain, thin) = made(false);
        let (strong, thick) = made(true);
        assert!(plain.is_none());
        let line = strong.expect("there is an edge").remove(0);
        assert!(line.inset && line.spread_radius >= px(1.0) && line.color.a == 1.0);
        assert!(thick.to_pixels(px(16.0)) >= thin.to_pixels(px(16.0)) * 2.0);
    }

    fn block(x: f32, y: f32, width: f32, height: f32) -> Bounds<Pixels> {
        Bounds::new(point(px(x), px(y)), gpui::size(px(width), px(height)))
    }

    #[test]
    fn a_tip_hangs_at_the_lower_left_of_the_pointer_and_never_under_it() {
        let area = block(100.0, 0.0, 400.0, 300.0);
        let spot = |control, x, y, width, height| Around { control, area }.spot(point(px(x), px(y)), gpui::size(px(width), px(height)));
        let button = block(300.0, 10.0, 36.0, 36.0);
        assert_eq!(spot(button, 318.0, 20.0, 60.0, 26.0), point(px(258.0), px(52.0)));
        assert_eq!(spot(button, 318.0, 40.0, 60.0, 26.0), point(px(258.0), px(60.0)), "clear of the pointer at the lower edge");
        let first = block(104.0, 10.0, 36.0, 36.0);
        assert_eq!(spot(first, 120.0, 28.0, 60.0, 26.0), point(px(108.0), px(52.0)), "no room to the left");
        let last = block(464.0, 10.0, 36.0, 36.0);
        assert_eq!(spot(last, 498.0, 28.0, 60.0, 26.0), point(px(432.0), px(52.0)), "kept off the right edge");
        let low = block(300.0, 260.0, 36.0, 36.0);
        assert_eq!(spot(low, 318.0, 278.0, 60.0, 26.0), point(px(258.0), px(228.0)), "above when there is no room below");
        let tall = block(300.0, 10.0, 180.0, 200.0);
        assert_eq!(spot(tall, 400.0, 50.0, 60.0, 26.0), point(px(340.0), px(70.0)), "beside the pointer on a tall control");
    }

    #[test]
    fn arrows_go_round_and_other_keys_do_nothing() {
        assert_eq!(step_index("right", 2, 3), Some(0));
        assert_eq!(step_index("left", 0, 3), Some(2));
        assert_eq!(step_index("end", 0, 3), Some(2));
        assert_eq!(step_index("home", 2, 3), Some(0));
        assert_eq!(step_index("a", 0, 3), None);
        assert_eq!(step_index("right", 0, 0), None);
    }
}
