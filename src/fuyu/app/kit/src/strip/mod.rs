mod captions;
mod drag;
mod swap;

use std::rc::Rc;

use gpui::{AnyElement, App, ElementId, Entity, FocusHandle, InteractiveElement, IntoElement, KeyDownEvent, MouseButton, ParentElement, RenderOnce, Role, SharedString, StatefulInteractiveElement, Styled, Window, WindowControlArea, div, prelude::FluentBuilder, px, transparent_black};

use crate::{control::{Choose, Press, Tip}, icon::Icon, theme::{Size, Theme, Tone, lively, scope, unit}, tween::Tween};

use captions::Captions;
pub(crate) use drag::SideDrag;
pub(crate) use swap::SwapIcon;

pub(crate) const WIDE: f32 = 28.0;
const HIGH: f32 = 26.0;
const APART: f32 = 2.0;
const EDGE: f32 = 8.0;
const BESIDE: f32 = 8.0;
const MIN_TRAIL: f32 = 120.0;
const AFTER_LIGHTS: f32 = 90.0;
const ROUND: f32 = 4.0;
const PRESSED: f32 = 0.86;
const IN_TURN: f32 = 0.12;
pub(crate) const RESTING: f32 = 0.62;

type Drawn = Rc<dyn Fn(f32) -> AnyElement>;

#[derive(IntoElement)]
pub struct Strip {
    clear: f32,
    left: Vec<Item>,
    right: Vec<Item>,
    trail: Option<(f32, AnyElement)>,
    captions: bool,
}

struct Item {
    wide: f32,
    shown: f32,
    drops: bool,
    inside: AnyElement,
}

#[derive(IntoElement)]
pub struct StripButton {
    id: ElementId,
    name: SharedString,
    tip: SharedString,
    draw: Drawn,
    expanded: Option<bool>,
    handle: Option<FocusHandle>,
    drag: Option<(Entity<SideDrag>, bool)>,
    on_press: Option<Press>,
    on_second_press: Option<Press>,
    on_arrow: Option<Choose<bool>>,
    on_hover: Option<Choose<bool>>,
}

fn between(from: f32, to: f32, at: f32) -> f32 {
    ((at - from) / (to - from)).clamp(0.0, 1.0)
}

impl Default for Strip {
    fn default() -> Self {
        Self::new()
    }
}

impl Strip {
    pub const HEIGHT: f32 = 52.0;
    pub const ICON: (f32, f32) = (17.0, 14.0);
    pub const LIGHTS_AT: (f32, f32) = (20.0, 19.0);

    pub const fn new() -> Self {
        let clear = if cfg!(target_os = "macos") { AFTER_LIGHTS } else { EDGE };
        Self { clear, left: Vec::new(), right: Vec::new(), trail: None, captions: false }
    }

    pub fn window_buttons(mut self) -> Self {
        self.captions = !cfg!(target_os = "macos");
        self
    }

    pub fn left(mut self, item: impl IntoElement) -> Self {
        self.left.push(Item::still(item));
        self
    }

    pub fn right(mut self, item: impl IntoElement) -> Self {
        self.right.push(Item::still(item));
        self
    }

    pub fn trail(mut self, from: f32, trail: impl IntoElement) -> Self {
        self.trail = Some((from, trail.into_any_element()));
        self
    }

    pub(crate) fn hushed(mut self, theme: &Rc<Theme>) -> Self {
        for item in self.left.iter_mut().chain(&mut self.right) {
            let inside = std::mem::replace(&mut item.inside, div().into_any_element());
            item.inside = scope(Rc::clone(theme), inside).still().into_any_element();
        }
        self
    }

    pub fn roaming(self, hop: f32, sides: [impl IntoElement; 2]) -> Self {
        self.coming(WIDE, [1.0 - hop, hop], sides)
    }

    pub fn coming(mut self, wide: f32, shown: [f32; 2], sides: [impl IntoElement; 2]) -> Self {
        let [on_left, on_right] = sides.map(IntoElement::into_any_element);
        self.left.insert(0, Item { wide, shown: shown[0], drops: true, inside: on_left });
        self.right.insert(0, Item { wide, shown: shown[1], drops: true, inside: on_right });
        self
    }

    pub(crate) fn fading(self, wide: f32, shown: [f32; 2], sides: [impl IntoElement; 2]) -> Self {
        let mut made = self.coming(wide, shown, sides);
        for item in [made.left.first_mut(), made.right.first_mut()].into_iter().flatten() {
            item.drops = false;
        }
        made
    }
}

impl Item {
    fn still(inside: impl IntoElement) -> Self {
        Self { wide: WIDE, shown: 1.0, drops: true, inside: inside.into_any_element() }
    }
}

fn room(shown: f32, steps_away: usize) -> f32 {
    let from = 0.25 - IN_TURN * steps_away.min(2) as f32;
    between(from, from + 0.5, shown)
}

fn taken(sizes: &[(f32, f32)]) -> f32 {
    let taken = sizes.iter().rev().enumerate().map(|(away, (wide, shown))| (wide + APART) * room(*shown, away));
    taken.sum()
}

fn sizes(items: &[Item]) -> Vec<(f32, f32)> {
    items.iter().map(|item| (item.wide, item.shown)).collect()
}

fn row(on_right: bool, start: f32, items: Vec<Item>) -> impl Iterator<Item = AnyElement> {
    let sizes = sizes(&items);
    let present = move |(_, item): &(usize, Item)| if on_right { item.shown > 0.5 } else { item.shown >= 0.5 };
    items.into_iter().enumerate().filter(present).map(move |(at, item)| {
        let along = start + taken(&sizes[..at]);
        let landed = between(0.5, 1.0, item.shown);
        div()
            .absolute()
            .top(unit(if item.drops { Strip::HEIGHT * (landed - 1.0) } else { 0.0 }))
            .map(|made| if on_right { made.right(unit(along)) } else { made.left(unit(along)) })
            .w(unit(item.wide))
            .h(unit(Strip::HEIGHT))
            .opacity(landed)
            .flex()
            .items_center()
            .justify_center()
            .child(item.inside)
            .into_any_element()
    })
}

impl RenderOnce for Strip {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self { clear, left, right, trail, captions } = self;
        let captions = captions && !window.is_fullscreen();
        let edge = if captions { Captions::TAKEN + EDGE } else { EDGE };
        let trail = trail.map(|(from, trail)| {
            let left = clear + taken(&sizes(&left)) + BESIDE;
            let right = edge + taken(&sizes(&right)) + BESIDE;
            let gap = div().min_w_0().w(unit((from - left).max(0.0)));
            let words = div().flex_1().min_w(unit(MIN_TRAIL * Theme::of(cx).font_scale)).flex().items_center().child(trail);
            div().absolute().top_0().left(unit(left)).right(unit(right)).h_full().flex().overflow_hidden().child(gap).child(words)
        });
        let grip = div().id("grip").window_control_area(WindowControlArea::Drag).absolute().inset_0().when(cfg!(target_os = "macos"), |made| {
            made.on_mouse_down(MouseButton::Left, |event, window, _| {
                if event.click_count == 2 {
                    window.titlebar_double_click();
                } else {
                    window.start_window_move();
                }
            })
        });
        div().relative().flex_none().w_full().h(unit(Self::HEIGHT)).overflow_hidden().child(grip).children(row(false, clear, left)).children(trail).children(row(true, edge, right).collect::<Vec<_>>().into_iter().rev()).children(captions.then_some(Captions))
    }
}

impl StripButton {
    pub fn new<E: IntoElement>(id: impl Into<ElementId>, name: impl Into<SharedString>, draw: impl Fn(f32) -> E + 'static) -> Self {
        let name = name.into();
        Self { id: id.into(), tip: name.clone(), name, draw: Rc::new(move |scale| draw(scale).into_any_element()), expanded: None, handle: None, drag: None, on_press: None, on_second_press: None, on_arrow: None, on_hover: None }
    }

    pub fn icon(id: impl Into<ElementId>, name: impl Into<SharedString>, icon: &'static str) -> Self {
        Self::new(id, name, move |scale| Icon::new(icon).size(Size::M).scale(scale).paint(Tone::Dim))
    }

    pub fn tip(mut self, tip: impl Into<SharedString>) -> Self {
        self.tip = tip.into();
        self
    }

    pub fn expanded(mut self, expanded: bool) -> Self {
        self.expanded = Some(expanded);
        self
    }

    pub fn focus(mut self, handle: FocusHandle) -> Self {
        self.handle = Some(handle);
        self
    }

    pub(crate) fn drag_to_side(mut self, drag: &Entity<SideDrag>, from_right: bool) -> Self {
        self.drag = Some((drag.clone(), from_right));
        self
    }

    pub fn on_press(mut self, press: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_press = Some(Rc::new(press));
        self
    }

    pub fn on_second_press(mut self, press: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_second_press = Some(Rc::new(press));
        self
    }

    pub fn on_arrow(mut self, arrow: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_arrow = Some(Rc::new(arrow));
        self
    }

    pub fn on_hover(mut self, hover: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_hover = Some(Rc::new(hover));
        self
    }
}

impl RenderOnce for StripButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Theme::of(cx);
        let colors = theme.colors;
        let squeeze = window.use_keyed_state((self.id.clone(), "squeeze"), cx, |_, _| Tween::new(1.0));
        let draggable = self.drag.is_some() && self.handle.is_some();
        let (pressed, held) = self.drag.as_ref().map_or((false, false), |(drag, _)| {
            let drag = drag.read(cx);
            (drag.pressed(), drag.held())
        });
        if draggable {
            let to = if pressed { PRESSED } else { 1.0 };
            squeeze.update(cx, |squeeze, cx| squeeze.aim(to, cx));
        }
        let scale = squeeze.read(cx).now(window, cx);
        let to = |scale: f32| {
            let squeeze = squeeze.clone();
            move |_: &mut Window, cx: &mut App| {
                squeeze.update(cx, |squeeze, cx| {
                    squeeze.aim(scale, cx);
                    cx.notify();
                });
            }
        };
        let (down, up, away) = (to(PRESSED), to(1.0), to(1.0));
        div()
            .id(self.id)
            .role(Role::Button)
            .aria_label(self.name)
            .when_some(self.expanded, StatefulInteractiveElement::aria_expanded)
            .map(|made| match &self.handle {
                Some(handle) => made.track_focus(&handle.clone().tab_index(0).tab_stop(lively(cx))),
                None => made.tab_index(0).tab_stop(lively(cx)),
            })
            .occlude()
            .w_full()
            .h(unit(HIGH))
            .rounded(unit(ROUND * 2.0))
            .border(px(1.5))
            .border_color(transparent_black())
            .focus_visible(move |style| style.border_color(colors.focus))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .hover(move |style| style.bg(colors.hover))
            .when(held, |made| made.border_color(colors.focus).bg(colors.press).cursor_grabbing())
            .map(|made| match (self.drag, self.handle) {
                (Some((drag, right)), Some(handle)) => SideDrag::bind(drag, made, handle, right, theme.motion.hold, self.on_press.clone(), self.on_arrow.clone()),
                _ => made
                    .on_mouse_down(MouseButton::Left, move |_, window, cx| down(window, cx))
                    .on_mouse_up(MouseButton::Left, move |_, window, cx| up(window, cx))
                    .on_mouse_up_out(MouseButton::Left, move |_, window, cx| away(window, cx)),
            })
            .when_some(self.on_second_press, |made, press| {
                made.on_mouse_down(MouseButton::Right, move |_, window, cx| {
                    cx.stop_propagation();
                    press(window, cx);
                })
            })
            .when_some(self.on_arrow, |made, arrow| {
                made.on_key_down(move |event: &KeyDownEvent, window, cx| {
                    if event.keystroke.modifiers.modified() {
                        return;
                    }
                    let to_right = match event.keystroke.key.as_str() {
                        "left" => false,
                        "right" => true,
                        _ => return,
                    };
                    cx.stop_propagation();
                    arrow(to_right, window, cx);
                })
            })
            .when_some(self.on_hover, |made, hover| made.on_hover(move |hovered, window, cx| hover(*hovered, window, cx)))
            .when_some(self.on_press, |made, press| made.on_click(move |event, window, cx| {
                if !draggable || !matches!(event, gpui::ClickEvent::Mouse(_)) {
                    press(window, cx);
                }
            }))
            .when(!pressed, |made| made.tip(self.tip, &theme))
            .group("strip-button")
            .child(div().opacity(RESTING).group_hover("strip-button", |style| style.opacity(1.0)).child((self.draw)(scale)))
    }
}

#[cfg(test)]
mod tests;
