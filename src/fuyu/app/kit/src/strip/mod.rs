use std::rc::Rc;

use gpui::{AnyElement, App, ElementId, FocusHandle, InteractiveElement, IntoElement, KeyDownEvent, MouseButton, ParentElement, RenderOnce, Role, SharedString, StatefulInteractiveElement, Styled, Window, WindowControlArea, div, prelude::FluentBuilder, px, transparent_black};

use crate::{control::{Choose, Press, Tip}, icon::Icon, theme::{Size, Theme, Tone, unit}, tween::Tween};

const WIDE: f32 = 28.0;
const HIGH: f32 = 26.0;
const STEP: f32 = WIDE + 2.0;
const EDGE: f32 = 8.0;
const AFTER_LIGHTS: f32 = 84.0;
const ROUND: f32 = 4.0;
const PRESSED: f32 = 0.86;
const IN_TURN: f32 = 0.12;

type Drawn = Rc<dyn Fn(f32) -> AnyElement>;
type Roaming = (f32, [AnyElement; 2]);

#[derive(IntoElement)]
pub struct Strip {
    clear: f32,
    left: Vec<AnyElement>,
    right: Vec<AnyElement>,
    roaming: Option<Roaming>,
}

#[derive(IntoElement)]
pub struct StripButton {
    id: ElementId,
    name: SharedString,
    tip: SharedString,
    draw: Drawn,
    expanded: Option<bool>,
    handle: Option<FocusHandle>,
    on_press: Option<Press>,
    on_second_press: Option<Press>,
    on_arrow: Option<Choose<bool>>,
    on_hover: Option<Choose<bool>>,
}

#[derive(Default, IntoElement)]
pub struct StripSlot;

fn between(from: f32, to: f32, at: f32) -> f32 {
    ((at - from) / (to - from)).clamp(0.0, 1.0)
}

impl Default for Strip {
    fn default() -> Self {
        Self::new()
    }
}

impl Strip {
    pub const HEIGHT: f32 = 42.0;
    pub const ICON: (f32, f32) = (17.0, 14.0);
    pub const LIGHTS_AT: (f32, f32) = (15.0, 14.0);

    pub const fn new() -> Self {
        let clear = if cfg!(target_os = "macos") { AFTER_LIGHTS } else { EDGE };
        Self { clear, left: Vec::new(), right: Vec::new(), roaming: None }
    }

    pub fn left(mut self, item: impl IntoElement) -> Self {
        self.left.push(item.into_any_element());
        self
    }

    pub fn right(mut self, item: impl IntoElement) -> Self {
        self.right.push(item.into_any_element());
        self
    }

    pub fn roaming(mut self, hop: f32, sides: [impl IntoElement; 2]) -> Self {
        self.roaming = Some((hop, sides.map(IntoElement::into_any_element)));
        self
    }
}

fn place(on_right: bool, along: f32, landed: f32, item: AnyElement) -> impl IntoElement {
    div()
        .absolute()
        .top(unit(Strip::HEIGHT * (landed - 1.0) + (Strip::HEIGHT - HIGH) / 2.0))
        .map(|made| if on_right { made.right(unit(along)) } else { made.left(unit(along)) })
        .w(unit(WIDE))
        .h(unit(HIGH))
        .opacity(landed)
        .flex()
        .items_center()
        .justify_center()
        .child(item)
}

impl RenderOnce for Strip {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let Self { clear, left, right, roaming } = self;
        let last = right.len().saturating_sub(1);
        let hop = roaming.as_ref().map(|(hop, _)| *hop);
        let closed = |from: f32| hop.map_or(1.0, |hop| between(from, from + 0.5, hop));
        let opened = |from: f32| hop.map_or(0.0, |hop| between(from, from + 0.5, hop));
        let on_left = left.into_iter().enumerate().map(|(at, item)| {
            let at = at as f32;
            place(false, clear + STEP * (at + 1.0 - closed(0.25 + IN_TURN * at)), 1.0, item)
        });
        let on_right = right.into_iter().enumerate().map(|(at, item)| {
            let turn = 0.1 + IN_TURN * last.saturating_sub(at) as f32;
            place(true, EDGE + STEP * (at as f32 + opened(turn)), 1.0, item)
        });
        let moving = roaming.into_iter().flat_map(|(hop, [on_left, on_right])| {
            let (gone, come) = (between(0.0, 0.5, hop), between(0.5, 1.0, hop));
            let left = (gone < 1.0).then(|| place(false, clear, 1.0 - gone, on_left));
            let right = (come > 0.0).then(|| place(true, EDGE, come, on_right));
            left.into_iter().chain(right)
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
        div().relative().flex_none().w_full().h(unit(Self::HEIGHT)).overflow_hidden().child(grip).children(on_left).children(on_right).children(moving)
    }
}

impl StripButton {
    pub fn new<E: IntoElement>(id: impl Into<ElementId>, name: impl Into<SharedString>, draw: impl Fn(f32) -> E + 'static) -> Self {
        let name = name.into();
        Self { id: id.into(), tip: name.clone(), name, draw: Rc::new(move |scale| draw(scale).into_any_element()), expanded: None, handle: None, on_press: None, on_second_press: None, on_arrow: None, on_hover: None }
    }

    pub fn icon(id: impl Into<ElementId>, name: impl Into<SharedString>, icon: &'static str) -> Self {
        Self::new(id, name, move |scale| Icon::new(icon).size(if scale < 1.0 { Size::S } else { Size::M }).paint(Tone::Dim))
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
                Some(handle) => made.track_focus(&handle.clone().tab_index(0).tab_stop(true)),
                None => made.tab_index(0),
            })
            .occlude()
            .size_full()
            .rounded(unit(ROUND * 2.0))
            .border(px(1.5))
            .border_color(transparent_black())
            .focus_visible(move |style| style.border_color(colors.focus))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .hover(move |style| style.bg(colors.hover))
            .on_mouse_down(MouseButton::Left, move |_, window, cx| down(window, cx))
            .on_mouse_up(MouseButton::Left, move |_, window, cx| up(window, cx))
            .on_mouse_up_out(MouseButton::Left, move |_, window, cx| away(window, cx))
            .when_some(self.on_second_press, |made, press| {
                made.on_mouse_down(MouseButton::Right, move |_, window, cx| {
                    cx.stop_propagation();
                    press(window, cx);
                })
            })
            .when_some(self.on_arrow, |made, arrow| {
                made.on_key_down(move |event: &KeyDownEvent, window, cx| {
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
            .when_some(self.on_press, |made, press| made.on_click(move |_, window, cx| press(window, cx)))
            .tip(self.tip, &theme)
            .child((self.draw)(scale))
    }
}

impl RenderOnce for StripSlot {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let (wide, high) = Strip::ICON;
        div().w(unit(wide)).h(unit(high)).rounded(unit(ROUND)).border_1().border_dashed().border_color(Theme::of(cx).colors.line_strong)
    }
}

#[cfg(test)]
mod tests;
