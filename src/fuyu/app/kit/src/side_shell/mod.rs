mod guide;
mod icon;
mod sides;

use std::rc::Rc;

use gpui::{AnyElement, App, Bounds, Entity, InteractiveElement, IntoElement, ParentElement, Pixels, RenderOnce, Role, SharedString, StatefulInteractiveElement, Styled, Window, canvas, div, point, prelude::FluentBuilder, px};

use crate::{reach::Reached, glow::Glows, strip::{SideDrag, Strip, StripButton, WIDE}, theme::{Ground, Theme, scope, unit}, tween::Tween, words::Word};

pub use icon::SideIcon;
pub use sides::{Sides, SidesChanged};

const ROUND: f32 = 14.0;
const GAP: f32 = 6.0;
const BESIDE_TABS: f32 = 6.5;
const OVER_SIDEBAR: f32 = 6.0;
const BEFORE_WORDS: f32 = 6.5;
const ROOMY: f32 = 712.0;
const SCRIM: f32 = 0.3;

#[derive(Clone, Copy, Debug, Default)]
pub struct ShellStyle {
    pub radius: Option<f32>,
    pub gap: Option<f32>,
    pub font_scale: Option<f32>,
    pub accent: Option<u32>,
    pub ink: Option<u32>,
    pub sidebar: Option<u32>,
    pub sheet: Option<u32>,
}

impl ShellStyle {
    fn apply(self, mut theme: Theme, sheet: bool) -> Theme {
        if let Some(scale) = self.font_scale {
            theme.font_scale = if scale.is_finite() { scale.clamp(0.85, 1.25) } else { 1.0 };
        }
        theme.tinted(if sheet { self.sheet } else { self.sidebar }, self.accent, self.ink)
    }
}

struct Shift {
    to: Ground,
    along: Tween,
    from: Option<[Theme; 2]>,
    glow: (Ground, f32),
}

impl Shift {
    fn new(ground: Ground) -> Self {
        Self { to: ground, along: Tween::new(1.0), from: None, glow: (ground, 1.0) }
    }

    fn worn(&self, around: &Theme, style: ShellStyle, part: f32) -> [Theme; 2] {
        let there = [style.apply(around.on(self.to), false), style.apply(around.on_sheet(self.to), true)];
        match &self.from {
            Some([base, sheet]) if part < 1.0 => [base.between(&there[0], part), sheet.between(&there[1], part)],
            _ => there,
        }
    }

    fn glow(&self, part: f32) -> (Ground, f32) {
        let (from, shown) = self.glow;
        if from == self.to {
            (from, shown + (1.0 - shown) * part)
        } else if part < 0.5 {
            (from, shown * (1.0 - part * 2.0))
        } else {
            (self.to, part * 2.0 - 1.0)
        }
    }

    fn turn(&mut self, to: Ground, around: &Theme, style: ShellStyle, cx: &App) {
        if self.to == to {
            return;
        }
        let part = self.along.seen(cx);
        let (from, glow) = (self.worn(around, style, part), self.glow(part));
        let mut along = Tween::new(0.0);
        along.aim(1.0, cx);
        *self = Self { to, along, from: Some(from), glow };
    }
}

type Drawn = Box<dyn Fn(bool, &mut Window, &mut App) -> AnyElement>;
type DrawnSheet = Box<dyn FnOnce(&Rc<Theme>, &mut Window, &mut App) -> AnyElement>;

#[derive(IntoElement)]
struct Sheet(DrawnSheet);

impl RenderOnce for Sheet {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Theme::of(cx);
        (self.0)(&theme, window, cx)
    }
}

type Tabs = (f32, [AnyElement; 2]);

#[derive(IntoElement)]
pub struct SideShell {
    sides: Entity<Sides>,
    ground: Ground,
    style: ShellStyle,
    keys: SharedString,
    strip: Strip,
    tabs: Option<Tabs>,
    trail: Option<AnyElement>,
    shut: Option<[AnyElement; 2]>,
    name: SharedString,
    sidebar: Option<Drawn>,
    rail: Option<Drawn>,
    sheet: Option<Sheet>,
}

fn is_narrow(wide: Pixels, one: f32, theme: &Theme) -> bool {
    f32::from(wide) / one < ROOMY * theme.font_scale.max(1.0)
}

impl SideShell {
    pub const SIDE: f32 = 252.0;
    pub const INSET: f32 = 28.0;
    pub const RAIL: f32 = 52.0;

    pub fn still(sides: &Sides, wide: Pixels, window: &Window, cx: &App) -> (Pixels, Pixels, Pixels) {
        let one = f32::from(window.rem_size()) / 16.0;
        let side = px(if sides.stays_open() && !is_narrow(wide, one, &Theme::of(cx)) { Self::SIDE * one } else { Self::RAIL * one });
        let (left, right) = if sides.is_on_right() { (px(0.0), side) } else { (side, px(0.0)) };
        (px(Strip::HEIGHT * one), left, right)
    }

    pub fn new(sides: &Entity<Sides>, ground: Ground) -> Self {
        Self { sides: sides.clone(), ground, style: ShellStyle::default(), keys: SharedString::default(), strip: Strip::new(), tabs: None, trail: None, shut: None, name: SharedString::default(), sidebar: None, rail: None, sheet: None }
    }

    pub fn appearance(mut self, style: ShellStyle) -> Self {
        self.style = style;
        self
    }

    pub fn strip(mut self, strip: Strip) -> Self {
        self.strip = strip;
        self
    }

    pub fn tabs(mut self, wide: f32, sides: [impl IntoElement; 2]) -> Self {
        self.tabs = Some((wide, sides.map(IntoElement::into_any_element)));
        self
    }

    pub fn trail(mut self, trail: impl IntoElement) -> Self {
        self.trail = Some(trail.into_any_element());
        self
    }

    pub fn keys(mut self, keys: impl Into<SharedString>) -> Self {
        self.keys = keys.into();
        self
    }

    pub fn when_shut(mut self, sides: [impl IntoElement; 2]) -> Self {
        self.shut = Some(sides.map(IntoElement::into_any_element));
        self
    }

    pub fn sidebar<E: IntoElement>(mut self, name: impl Into<SharedString>, draw: impl Fn(bool, &mut Window, &mut App) -> E + 'static) -> Self {
        self.name = name.into();
        self.sidebar = Some(Box::new(move |on_right, window, cx| draw(on_right, window, cx).into_any_element()));
        self
    }

    pub fn rail<E: IntoElement>(mut self, draw: impl Fn(bool, &mut Window, &mut App) -> E + 'static) -> Self {
        self.rail = Some(Box::new(move |on_right, window, cx| draw(on_right, window, cx).into_any_element()));
        self
    }

    pub fn sheet<E: IntoElement>(mut self, draw: impl FnOnce(&Rc<Theme>, &mut Window, &mut App) -> E + 'static) -> Self {
        self.sheet = Some(Sheet(Box::new(move |theme, window, cx| draw(theme, window, cx).into_any_element())));
        self
    }
}

fn button(sides: Entity<Sides>, drag: &Entity<SideDrag>, on_right: bool, bar: f32, keys: &str, theme: &Theme, cx: &App) -> StripButton {
    let shown = sides.read(cx);
    let (open, now_on_right) = (shown.is_open(), shown.is_on_right());
    let words = if open { Word::SideHide } else { Word::SideShow };
    let other = if now_on_right { Word::SideToLeft } else { Word::SideToRight };
    let tip = format!("{}\n{}", format!("{} {keys}", words.text(theme.lang)).trim_end(), other.text(theme.lang));
    let (pressed, moved, turned) = (sides.clone(), sides.clone(), sides.clone());
    let made = StripButton::new(("side-button", usize::from(on_right)), words.shared(theme.lang), move |scale| SideIcon::new(bar, on_right).scale(scale))
        .tip(tip)
        .expanded(open)
        .focus(shown.handle.clone())
        .drag_to_side(drag, now_on_right)
        .on_press(move |_, cx| pressed.update(cx, Sides::toggle))
        .on_second_press(move |_, cx| moved.update(cx, |sides, cx| sides.put(!sides.is_on_right(), cx)))
        .on_arrow(move |to_right, _, cx| turned.update(cx, |sides, cx| sides.put(to_right, cx)));
    made.on_hover(move |hovered, _, cx| sides.update(cx, |sides, cx| sides.hover(hovered, cx)))
}

impl RenderOnce for SideShell {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self { sides, ground, style, keys, strip, tabs, trail, shut, name, sidebar, rail, sheet } = self;
        let radius = style.radius.unwrap_or(ROUND);
        let gap = style.gap.unwrap_or(GAP);
        let around = Theme::of(cx);
        let shift = window.use_keyed_state(("side-ground", sides.entity_id()), cx, |_, _| Shift::new(ground));
        shift.update(cx, |shift, cx| shift.turn(ground, &around, style, cx));
        let shift = shift.read(cx);
        let part = shift.along.now(window, cx);
        let [theme, inner] = shift.worn(&around, style, part).map(Rc::new);
        let (glowing, glows) = shift.glow(part);
        let one = f32::from(window.rem_size()) / 16.0;
        let kept = window.use_keyed_state(("side-glow", sides.entity_id()), cx, |_, _| Glows::default());
        let paint = kept.update(cx, |kept, cx| {
            kept.want(ground, radius * one, window, cx);
            kept.paint(glowing)
        });
        let is_narrow = is_narrow(window.viewport_size().width, one, &around);
        sides.update(cx, |sides, cx| sides.fit(is_narrow, window, cx));
        let (on_left, on_right) = sides.read(cx).shown(window, cx);
        let (slid, at_right) = (sides.read(cx).drawer(window, cx), sides.read(cx).is_on_right());
        let (hop, bar) = sides.read(cx).button(window, cx);
        let drag = window.use_keyed_state(("side-drag", sides.entity_id()), cx, |_, _| SideDrag::default());
        let watched = drag.clone();
        let tracker = canvas(|_, _, _| {}, move |whole, (), window, cx| SideDrag::watch(&watched, whole, window, cx));
        let spare = if rail.is_some() { (1.0 - on_left - on_right).clamp(0.0, 1.0) } else { 0.0 };
        let (rail_left, rail_right) = (spare * (1.0 - hop), spare * hop);
        let margin = move |shown: f32, rail: f32| gap * (1.0 - shown - rail).max(0.0);
        let wide = move |shown: f32, rail: f32| Self::SIDE * shown + Self::RAIL * rail;
        let taken = move |shown: f32, rail: f32| wide(shown, rail) + margin(shown, rail);
        let glow = canvas(
            |_, _, _| {},
            move |whole, (), window, _| {
                let Some(paint) = paint else { return };
                let from = whole.origin + point(px(taken(on_left, rail_left) * one), px(Strip::HEIGHT * one));
                let to = whole.bottom_right() - point(px(taken(on_right, rail_right) * one), px(gap * one));
                paint(Bounds::from_corners(from, to), window);
            },
        );
        let in_drawer = slid > 0.0 || sides.read(cx).is_drawer_open();
        let open = sides.read(cx).is_open();
        let compact = !open && spare > on_left + on_right;
        let (left, right) = if compact { (rail_left, rail_right) } else { (on_left, on_right) };
        let active_right = match (left > 0.0, right > 0.0) {
            (true, false) => false,
            (false, true) => true,
            _ => at_right,
        };
        let settled = |side: AnyElement, active: bool| {
            if active { side } else { scope(Rc::clone(&theme), side).still().into_any_element() }
        };
        let mut beside = |right: bool, shown: f32, narrowed: f32| {
            let active = !in_drawer && right == active_right;
            let inside = (shown > 0.0 || active && open).then(|| {
                let live = active && !compact;
                div()
                    .id(("sidebar", usize::from(right)))
                    .when(live, |made| made.role(Role::Navigation).aria_label(name.clone()).key_context(sides::PAGES))
                    .absolute()
                    .top(unit(OVER_SIDEBAR))
                    .bottom_0()
                    .map(|made| if right && rail.is_none() { made.right_0() } else { made.left_0() })
                    .w(unit(Self::SIDE))
                    .opacity(shown)
                    .children(sidebar.as_ref().map(|draw| settled(draw(right, window, cx), live)))
                    .when(!live, |made| made.child(div().absolute().inset_0().occlude()))
            });
            let icons = rail.as_ref().filter(|_| narrowed > 0.0 && slid <= 0.5).map(|draw| {
                let live = active && compact;
                div()
                    .id(("rail", usize::from(right)))
                    .when(live, |made| made.role(Role::Navigation).aria_label(name.clone()))
                    .absolute()
                    .top(unit(OVER_SIDEBAR))
                    .bottom_0()
                    .left_0()
                    .w(unit(Self::RAIL))
                    .opacity(narrowed)
                    .child(settled(draw(right, window, cx), live))
                    .when(!live, |made| made.child(div().absolute().inset_0().occlude()))
            });
            div().relative().flex_none().w(unit(wide(shown, narrowed))).h_full().overflow_hidden().children(inside).children(icons)
        };
        let (left_side, right_side) = (beside(false, on_left, rail_left), beside(true, on_right, rail_right));
        let drawer = in_drawer.then(|| {
            let close = sides.clone();
            let inside = sidebar.as_ref().map(|draw| draw(at_right, window, cx));
            let away = unit(gap - (Self::SIDE + gap * 5.0) * (1.0 - slid));
            let scrim = div().id("scrim").absolute().inset_0().occlude().bg(gpui::black().opacity(SCRIM * slid))
                .on_activate(move |_, _, cx| {
                    close.update(cx, |sides, cx| sides.close_drawer(cx));
                });
            let panel = div()
                .id("drawer")
                .role(Role::Dialog)
                .aria_label(name.clone())
                .absolute()
                .top_0()
                .bottom(unit(gap))
                .map(|made| if at_right { made.right(away) } else { made.left(away) })
                .w(unit(Self::SIDE))
                .pt(unit(OVER_SIDEBAR + 2.0))
                .rounded(unit(radius))
                .overflow_hidden()
                .occlude()
                .bg(theme.colors.base)
                .border_1()
                .border_color(theme.colors.line)
                .shadow_lg()
                .child(div().id("drawer-pages").role(Role::Navigation).aria_label(name.clone()).key_context(sides::PAGES).size_full().children(inside));
            div().absolute().top(unit(Strip::HEIGHT)).left_0().right_0().bottom_0().overflow_hidden().child(scrim).child(panel)
        });
        let card = div()
            .id("sheet")
            .role(Role::Main)
            .size_full()
            .rounded(unit(radius))
            .bg(inner.colors.base)
            .shadow(vec![inner.sheet_rim()])
            .overflow_hidden()
            .children(sheet);
        let sheet = div().flex_1().min_w_0().h_full().pl(unit(margin(on_left, rail_left))).pr(unit(margin(on_right, rail_right))).pb(unit(gap)).child(if slid > 0.5 { scope(inner, card).still() } else { scope(inner, card) });
        let (seen_left, seen_right) = if at_right {
            (on_left.min(1.0 - slid), on_right.max(slid))
        } else {
            (on_left.max(slid), on_right.min(1.0 - slid))
        };
        let strip = if slid > 0.5 { strip.hushed(&theme) } else { strip };
        let strip = match shut {
            Some(shut) => {
                let hidden = 1.0 - seen_left.max(seen_right);
                strip.fading(WIDE, [hidden * (1.0 - hop), hidden * hop], shut)
            }
            None => strip,
        };
        let strip = strip.roaming(hop, [false, true].map(|right| button(sides.clone(), &drag, right, bar, &keys, &theme, cx)));
        let strip = match tabs {
            Some((wide, [left, right])) => {
                let edge = || div().w_full().flex();
                strip.coming(wide + BESIDE_TABS, [seen_left, seen_right], [edge().child(left), edge().justify_end().child(right)])
            }
            None => strip,
        };
        let strip = match trail {
            Some(trail) => {
                let trail = scope(Rc::clone(&theme), trail);
                strip.trail(taken(on_left, rail_left) + Self::INSET - BEFORE_WORDS, if slid > 0.5 { trail.still() } else { trail })
            }
            None => strip,
        };
        let frame = div()
            .relative()
            .size_full()
            .overflow_hidden()
            .flex()
            .flex_col()
            .bg(theme.colors.base)
            .text_color(theme.colors.text)
            .child(tracker.absolute().size_full())
            .child(div().absolute().inset_0().opacity(glows).child(glow.size_full()))
            .child(strip)
            .child(div().flex_1().min_h_0().w_full().flex().child(left_side).child(sheet).child(right_side))
            .children(drawer)
            .when(drag.read(cx).held(), |made| {
                let mark = drag.read(cx).target().map(|right| guide::landing(right, &theme));
                made.child(div().absolute().inset_0().occlude().cursor_grabbing().children(mark))
            });
        scope(theme, frame)
    }
}

#[cfg(test)]
mod tests;
