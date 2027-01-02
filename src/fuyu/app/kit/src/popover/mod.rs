use std::{rc::Rc, time::Duration};

use gpui::{AnyElement, App, Bounds, Context, ElementId, FocusHandle, InteractiveElement, IntoElement, KeyDownEvent, KeyUpEvent, MouseButton, MouseDownEvent, ParentElement, Pixels, RenderOnce, Role, SharedString, StatefulInteractiveElement, Styled, Subscription, Task, Window, anchored, canvas, div, prelude::FluentBuilder};
use gpui_base::input::Escape;

use crate::{reach::Reached, button::Button, control::{Choose, Draw, Ring, plain_key}, popup::{give_back, notify_later, popup, raise, sheet, watch_bounds}, shortcut::{EditorFocus, editor_focus, has_active_confirmation, is_measuring, on_floor, picking::{Picking, interactive}, try_cancel_confirmation}, stage::{NextField, PreviousField}, theme::{lively, Radius, Size, Theme, area, layer, pressed_layer, unit}};

const WIDE: f32 = 320.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum How {
    #[default]
    Click,
    Hover,
    Hold,
}

enum Trigger {
    None,
    Button(Box<Button>),
    Plain(AnyElement),
}

#[derive(IntoElement)]
pub struct Popover {
    id: ElementId,
    name: SharedString,
    trigger: Trigger,
    content: Draw,
    how: How,
    middle: bool,
    own_shortcuts: bool,
    open: Option<bool>,
    width: f32,
    bare: bool,
    on_open: Option<Choose<bool>>,
}

struct Shown {
    open: bool,
    check_focus: bool,
    takes: bool,
    leaves_with_window: bool,
    picking: Option<Rc<Picking>>,
    target: Bounds<Pixels>,
    inside: FocusHandle,
    end: FocusHandle,
    outside: FocusHandle,
    before: Option<FocusHandle>,
    over: (bool, bool),
    wait: Option<Task<()>>,
    tell: Option<Choose<bool>>,
    held: Option<bool>,
    trapping: bool,
    _left: Subscription,
    _activation: Subscription,
}

impl Popover {
    fn made(id: impl Into<ElementId>, trigger: Trigger, content: impl Fn(&mut Window, &mut App) -> AnyElement + 'static) -> Self {
        Self { id: id.into(), name: SharedString::default(), trigger, content: Rc::new(content), how: How::Click, middle: false, own_shortcuts: false, open: None, width: WIDE, bare: false, on_open: None }
    }

    pub fn new(id: impl Into<ElementId>, trigger: impl IntoElement, content: impl Fn(&mut Window, &mut App) -> AnyElement + 'static) -> Self {
        Self::made(id, Trigger::Plain(trigger.into_any_element()), content)
    }

    pub fn button(id: impl Into<ElementId>, button: Button, content: impl Fn(&mut Window, &mut App) -> AnyElement + 'static) -> Self {
        Self::made(id, Trigger::Button(Box::new(button)), content)
    }

    pub fn middle(id: impl Into<ElementId>, open: bool, content: impl Fn(&mut Window, &mut App) -> AnyElement + 'static) -> Self {
        Self { middle: true, open: Some(open), ..Self::made(id, Trigger::None, content) }
    }

    pub fn name(mut self, name: impl Into<SharedString>) -> Self {
        self.name = name.into();
        self
    }

    pub fn how(mut self, how: How) -> Self {
        self.how = how;
        self
    }

    pub fn in_the_middle(mut self) -> Self {
        self.middle = true;
        self
    }

    pub fn own_shortcuts(mut self) -> Self {
        self.own_shortcuts = true;
        self
    }

    pub fn open(mut self, open: bool) -> Self {
        self.open = Some(open);
        self
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    pub fn bare(mut self) -> Self {
        self.bare = true;
        self
    }

    pub fn on_open(mut self, tell: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_open = Some(Rc::new(tell));
        self
    }
}

impl Shown {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let inside = cx.focus_handle();
        let left = cx.on_focus_out(&inside, window, |this, _, window, cx| {
            if this.trapping || !window.is_window_active() {
                return;
            }
            let Some(focused) = window.focused(cx) else {
                return;
            };
            if !focused.is_rendered(window) {
                this.check_focus = true;
                cx.notify();
                return;
            }
            if !on_floor(window, cx) {
                this.before = None;
            }
            this.set(false, window, cx);
        });
        let activation = cx.observe_window_activation(window, |this, window, cx| {
            if this.leaves_with_window && !window.is_window_active() {
                this.set(false, window, cx);
            }
        });
        Self {
            open: false,
            check_focus: false,
            takes: false,
            leaves_with_window: false,
            picking: None,
            target: Bounds::default(),
            inside,
            end: cx.focus_handle(),
            outside: cx.focus_handle(),
            before: None,
            over: (false, false),
            wait: None,
            tell: None,
            held: None,
            trapping: false,
            _left: left,
            _activation: activation,
        }
    }

    fn set(&mut self, open: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.wait = None;
        if self.shows() == open {
            return;
        }
        if self.held.is_none() {
            self.turn(open, window, cx);
        }
        if let Some(tell) = self.tell.clone() {
            window.defer(cx, move |window, cx| tell(open, window, cx));
        }
    }

    fn shows(&self) -> bool {
        self.open
    }

    fn sync_picking(&mut self, window: &Window, cx: &App) {
        if is_measuring(window, cx) {
            return;
        }
        if self.open && self.takes && interactive(window, cx) {
            self.picking.get_or_insert_with(|| Picking::start(window, cx));
        } else {
            self.picking = None;
        }
    }

    fn turn(&mut self, open: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.open = open;
        self.check_focus = false;
        self.sync_picking(window, cx);
        if !open {
            let inner = self.inside.contains_focused(window, cx) || on_floor(window, cx);
            if let Some(before) = self.before.take().filter(|_| inner) {
                give_back(before, window, cx);
            }
            self.over.1 = false;
        }
        cx.notify();
    }

    fn take_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.before = window.focused(cx).or_else(|| Some(self.outside.clone()));
        window.focus(&self.inside, cx);
    }

    fn later(&mut self, open: bool, wait: Duration, window: &mut Window, cx: &mut Context<Self>) {
        self.wait = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(wait).await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.wait = None;
                this.set(open, window, cx);
            });
        }));
    }

    fn hover(&mut self, over: (bool, bool), waits: (Duration, Duration), window: &mut Window, cx: &mut Context<Self>) {
        if self.over == over {
            return;
        }
        self.over = over;
        let want = over.0 || over.1;
        if want == self.shows() {
            self.wait = None;
        } else {
            self.later(want, if want { waits.0 } else { waits.1 }, window, cx);
        }
    }
}

impl RenderOnce for Popover {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Theme::of(cx);
        let state = window.use_keyed_state((self.id.clone(), "popover"), cx, Shown::new);
        let takes = self.how == How::Click;
        let live = interactive(window, cx);
        if !is_measuring(window, cx) {
            state.update(cx, |state, cx| {
                state.tell = self.on_open;
                state.held = self.open;
                state.takes = takes;
                state.leaves_with_window = self.own_shortcuts && !self.middle;
                if let Some(open) = self.open.filter(|open| *open != state.open) {
                    state.turn(open, window, cx);
                    if open && takes && live {
                        state.take_focus(window, cx);
                    }
                } else {
                    state.sync_picking(window, cx);
                }
            });
        }
        let (open, check_focus, target, inside, end, outside) = {
            let state = state.read(cx);
            (state.open, state.check_focus, state.target, state.inside.clone(), state.end.clone(), state.outside.clone())
        };
        let waits = (theme.motion.rest, theme.motion.rest);
        let how = self.how;
        let toggle = {
            let state = state.downgrade();
            move |window: &mut Window, cx: &mut App| {
                let _ = state.update(cx, |state, cx| {
                    let open = !state.shows();
                    state.set(open, window, cx);
                    if open && state.shows() && takes {
                        state.take_focus(window, cx);
                    }
                });
            }
        };
        let layer_here = layer(cx);
        let body = open.then(|| {
            let area = area(window, cx);
            let tallest = (area.size.height * if self.middle { 0.86 } else { 0.7 }).max(gpui::px(48.0));
            let (out, pointer, escape, key) = (state.downgrade(), state.downgrade(), state.downgrade(), state.downgrade());
            let pressed = pressed_layer(cx);
            let close = state.downgrade();
            let top = crate::theme::popup_layer(cx, move |window, cx| {
                let _ = close.update(cx, |shown, cx| shown.set(false, window, cx));
            });
            let content = (self.content)(window, cx);
            let content = if takes && self.own_shortcuts && live {
                crate::theme::scope(Rc::clone(&theme), content).shortcut_layer(state.entity_id()).into_any_element()
            } else {
                content
            };
            let (next_state, prev_state, next_inside, prev_inside, prev_end) = (
                state.downgrade(), state.downgrade(), inside.clone(), inside.clone(), end.clone(),
            );
            let is_middle_trap = self.middle && takes;
            let inner = div()
                .id("sheet")
                .role(if takes { Role::Dialog } else { Role::Tooltip })
                .aria_label(self.name.clone())
                .track_focus(&inside)
                .max_h(tallest)
                .overflow_y_scroll()
                .when(!self.bare, |made| made.p(theme.space(Size::L)))
                .child(content)
                .when(check_focus, |made| {
                    let verify = state.downgrade();
                    made.child(
                        canvas(
                            |_, _, _| {},
                            move |_, (), window, cx| {
                                let verify = verify.clone();
                                window.defer(cx, move |window, cx| {
                                    let _ = verify.update(cx, |this, cx| {
                                        if !this.check_focus {
                                            return;
                                        }
                                        this.check_focus = false;
                                        if !this.trapping && this.shows() && !this.inside.contains_focused(window, cx) && window.focused(cx).is_some() {
                                            if !on_floor(window, cx) {
                                                this.before = None;
                                            }
                                            this.set(false, window, cx);
                                        }
                                    });
                                });
                            },
                        )
                        .absolute()
                        .size_0(),
                    )
                })
                .when(is_middle_trap, |made| made.child(div().size_0().track_focus(&end)))
                .when(is_middle_trap, |made| {
                    made.on_action(move |_: &NextField, window, cx| {
                        if editor_focus(window, cx) == EditorFocus::Composing {
                            return;
                        }
                        cx.stop_propagation();
                        let _ = next_state.update(cx, |shown, _| shown.trapping = true);
                        window.focus_next(cx);
                        if !next_inside.contains_focused(window, cx) {
                            window.focus(&next_inside, cx);
                            window.focus_next(cx);
                            if !next_inside.contains_focused(window, cx) {
                                window.focus(&next_inside, cx);
                            }
                        }
                        let _ = next_state.update(cx, |shown, _| shown.trapping = false);
                    })
                    .on_action(move |_: &PreviousField, window, cx| {
                        if editor_focus(window, cx) == EditorFocus::Composing {
                            return;
                        }
                        cx.stop_propagation();
                        let _ = prev_state.update(cx, |shown, _| shown.trapping = true);
                        window.focus_prev(cx);
                        if !prev_inside.contains_focused(window, cx) || prev_inside.is_focused(window) {
                            window.focus(&prev_end, cx);
                            window.focus_prev(cx);
                            if !prev_inside.contains_focused(window, cx) {
                                window.focus(&prev_inside, cx);
                            }
                        }
                        let _ = prev_state.update(cx, |shown, _| shown.trapping = false);
                    })
                })
                .on_mouse_down_out(move |event: &MouseDownEvent, window, cx| {
                    if !top() { return; }
                    let at = event.position;
                    pressed.set(0);
                    let (pressed, out) = (Rc::clone(&pressed), out.clone());
                    window.defer(cx, move |window, cx| {
                        if pressed.get() > layer_here + 1 {
                            return;
                        }
                        let _ = out.update(cx, |state, cx| {
                            if state.shows() && !(how == How::Click && state.target.contains(&at)) {
                                state.set(false, window, cx);
                            }
                        });
                    });
                })
                .when(how == How::Hover, |made| {
                    made.on_hover(move |over, window, cx| {
                        let _ = pointer.update(cx, |state, cx| state.hover((state.over.0, *over), waits, window, cx));
                    })
                })
                .on_action(move |_: &Escape, window, cx| {
                    if editor_focus(window, cx) == EditorFocus::Composing || has_active_confirmation(window, cx) {
                        if editor_focus(window, cx) != EditorFocus::Composing {
                            cx.propagate();
                        }
                        return;
                    }
                    cx.stop_propagation();
                    let _ = escape.update(cx, |state, cx| state.set(false, window, cx));
                })
                .on_key_down(move |event: &KeyDownEvent, window, cx| {
                    if plain_key(event) == Some("escape") && !event.is_held {
                        if editor_focus(window, cx) == EditorFocus::Composing || try_cancel_confirmation(event, window, cx) {
                            return;
                        }
                        cx.stop_propagation();
                        let _ = key.update(cx, |state, cx| state.set(false, window, cx));
                    }
                });
            if self.middle {
                let shell = sheet(&theme).w(unit(self.width)).max_w(gpui::relative(0.94)).rounded(theme.radius(Radius::Large)).child(inner);
                let whole = div().occlude().w(area.size.width).h(area.size.height).bg(theme.colors.shadow.opacity(0.45)).flex().items_center().justify_center().child(shell);
                raise(&theme, anchored().position(area.origin), whole, cx)
            } else {
                popup(&theme, target, self.width, inner, window, cx)
            }
        });

        let watched = state.downgrade();
        let watch = watch_bounds(move |bounds, cx| {
            let _ = watched.update(cx, |state, cx| {
                if state.target != bounds {
                    state.target = bounds;
                    if state.open {
                        notify_later(cx);
                    }
                }
            });
        });
        let whole = div().id(self.id).relative().min_w_0().child(watch).children(body);
        let trigger = match self.trigger {
            Trigger::None => return whole,
            Trigger::Button(button) if how == How::Click => return whole.flex_none().child(button.expanded(open).on_press(toggle)),
            Trigger::Button(button) => button.into_any_element(),
            Trigger::Plain(trigger) => trigger,
        };
        let holder = div()
            .id("trigger")
            .aria_label(self.name)
            .aria_expanded(open)
            .track_focus(&outside.clone().tab_stop(lively(cx)))
            .rounded(theme.radius(Radius::Small))
            .ring(&theme)
            .child(trigger);
        let (hover, escape) = (state.downgrade(), state.downgrade());
        let holder = match how {
            How::Click => holder.role(Role::Button).cursor_pointer().on_activate(move |_, window, cx| {
                cx.stop_propagation();
                toggle(window, cx);
            }),
            How::Hover => {
                let again = toggle;
                holder
                    .role(Role::Button)
                    .on_hover(move |over, window, cx| {
                        let _ = hover.update(cx, |state, cx| state.hover((*over, state.over.1), waits, window, cx));
                    })
                    .on_key_down(move |event: &KeyDownEvent, window, cx| {
                        if matches!(plain_key(event), Some("enter" | "space")) {
                            cx.stop_propagation();
                            again(window, cx);
                        }
                    })
            }
            How::Hold => {
                let wait = theme.motion.hold;
                let press = {
                    let state = state.downgrade();
                    move |window: &mut Window, cx: &mut App| {
                        let _ = state.update(cx, |state, cx| {
                            if !state.shows() && state.wait.is_none() {
                                state.later(true, wait, window, cx);
                            }
                        });
                    }
                };
                let lift = {
                    let state = state.downgrade();
                    move |window: &mut Window, cx: &mut App| {
                        let _ = state.update(cx, |state, cx| state.set(false, window, cx));
                    }
                };
                let (key, up, out) = (press.clone(), lift.clone(), lift.clone());
                holder
                    .role(Role::Button)
                    .on_mouse_down(MouseButton::Left, move |_, window, cx| press(window, cx))
                    .on_mouse_up(MouseButton::Left, move |_, window, cx| lift(window, cx))
                    .on_mouse_up_out(MouseButton::Left, move |_, window, cx| out(window, cx))
                    .on_key_down(move |event: &KeyDownEvent, window, cx| {
                        if plain_key(event) == Some("space") {
                            cx.stop_propagation();
                            key(window, cx);
                        }
                    })
                    .on_key_up(move |event: &KeyUpEvent, window, cx| {
                        if event.keystroke.key == "space" {
                            up(window, cx);
                        }
                    })
            }
        };
        whole.child(holder.on_key_down(move |event: &KeyDownEvent, window, cx| {
            if plain_key(event) == Some("escape") && escape.upgrade().is_some_and(|state| state.read(cx).shows()) {
                cx.stop_propagation();
                let _ = escape.update(cx, |state, cx| state.set(false, window, cx));
            }
        }))
    }
}

#[cfg(test)]
mod tests;
