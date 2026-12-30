mod corner;
pub(crate) mod dock;
mod foot;
mod grips;
mod keys;
mod shine;
mod stuck;
mod wall;

use std::rc::Rc;

use gpui::{AnyElement, App, Bounds, ElementId, FocusHandle, InteractiveElement, IntoElement, KeyDownEvent, ParentElement, Pixels, RenderOnce, Role, SharedString, Size, StatefulInteractiveElement, Styled, Window, div};

use crate::{control::{Choose, Press, Ring, Tip, plain_key, step_index}, popup::{notify_later, watch_bounds}, shortcut, theme::{Theme, lively, scope, unit}, tween::Tween};

use corner::Corner;
use dock::Dock;
use foot::{Back, Foot, Hint, OnFoot};
use grips::{Grips, OnPull};
use shine::Shine;

pub use grips::Pull;
pub use shine::Glow;
pub use wall::Wall;

const ROUND: f32 = 20.0;

type Picture = Box<dyn Fn(Size<Pixels>, &mut Window, &mut App) -> AnyElement>;

type Hover = Rc<dyn Fn(bool, &mut Window, &mut App)>;

struct Spot {
    at: Bounds<Pixels>,
    name: SharedString,
    press: Press,
}

struct Mark {
    key: SharedString,
    spot: Spot,
    hover: Hover,
}

struct Worn {
    from: Rc<Theme>,
    to: Rc<Theme>,
    along: Tween,
}

impl Worn {
    fn new(theme: Rc<Theme>) -> Self {
        Self { from: Rc::clone(&theme), to: theme, along: Tween::new(1.0) }
    }

    fn wear(&mut self, theme: Rc<Theme>, window: &Window, cx: &App) -> Rc<Theme> {
        if self.to.colors != theme.colors {
            self.from = self.now(window, cx);
            self.along = Tween::new(0.0);
            self.along.aim(1.0, cx);
        }
        self.to = theme;
        self.now(window, cx)
    }

    fn now(&self, window: &Window, cx: &App) -> Rc<Theme> {
        let part = self.along.now(window, cx);
        if part < 1.0 { Rc::new(self.from.between(&self.to, part)) } else { Rc::clone(&self.to) }
    }
}

#[derive(IntoElement)]
pub struct DeskCard {
    id: ElementId,
    name: SharedString,
    tall: f32,
    wall: Wall,
    theme: Option<Rc<Theme>>,
    picture: Option<Picture>,
    spot: Option<Spot>,
    marks: Vec<Mark>,
    pulls: Option<(Bounds<Pixels>, bool, OnPull)>,
    foot: Option<OnFoot>,
    above: Option<AnyElement>,
    hint: Option<Hint>,
    back: Option<Back>,
    glow: Option<(Bounds<Pixels>, Glow)>,
    options: Vec<(SharedString, SharedString)>,
    picked: SharedString,
    on_pick: Option<Choose<SharedString>>,
    corner: Option<Corner>,
    lead: Option<AnyElement>,
}

impl DeskCard {
    pub const DOCK: f32 = dock::HIGH + 10.0;
    pub const FOOT: f32 = foot::HIGH + foot::GAP;
    pub const ABOVE: f32 = 30.0;

    pub fn new(id: impl Into<ElementId>, name: impl Into<SharedString>, tall: f32) -> Self {
        Self { id: id.into(), name: name.into(), tall, wall: Wall::Drawn, theme: None, picture: None, spot: None, marks: Vec::new(), pulls: None, foot: None, above: None, hint: None, back: None, glow: None, options: Vec::new(), picked: SharedString::default(), on_pick: None, corner: None, lead: None }
    }

    pub fn wall(mut self, wall: Wall) -> Self {
        self.wall = wall;
        self
    }

    pub fn picture(mut self, theme: Rc<Theme>, draw: impl Fn(Size<Pixels>, &mut Window, &mut App) -> AnyElement + 'static) -> Self {
        self.theme = Some(theme);
        self.picture = Some(Box::new(draw));
        self
    }

    pub fn spot(mut self, at: Bounds<Pixels>, name: impl Into<SharedString>, press: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.spot = Some(Spot { at, name: name.into(), press: Rc::new(press) });
        self
    }

    pub fn mark(
        mut self,
        key: impl Into<SharedString>,
        at: Bounds<Pixels>,
        name: impl Into<SharedString>,
        press: impl Fn(&mut Window, &mut App) + 'static,
        hover: impl Fn(bool, &mut Window, &mut App) + 'static,
    ) -> Self {
        let spot = Spot { at, name: name.into(), press: Rc::new(press) };
        self.marks.push(Mark { key: key.into(), spot, hover: Rc::new(hover) });
        self
    }

    pub fn pulls(mut self, at: Bounds<Pixels>, pull: impl Fn(Pull, &mut Window, &mut App) + 'static) -> Self {
        self.pulls = Some((at, true, Rc::new(pull)));
        self
    }

    pub fn pull_bottom(mut self, bottom: bool) -> Self {
        if let Some((_, keep, _)) = &mut self.pulls {
            *keep = bottom;
        }
        self
    }

    pub fn foot(mut self, draw: impl FnOnce(f32, &mut Window, &mut App) -> AnyElement + 'static) -> Self {
        self.foot = Some(Box::new(draw));
        self
    }

    pub fn above(mut self, child: impl IntoElement) -> Self {
        self.above = Some(child.into_any_element());
        self
    }

    pub fn lead(mut self, child: Option<AnyElement>) -> Self {
        self.lead = child;
        self
    }

    pub fn corner(mut self, stamp: u64, child: Option<AnyElement>) -> Self {
        self.corner = Some(Corner { stamp, child, idle: None });
        self
    }

    pub fn corner_rest(mut self, idle: Option<AnyElement>) -> Self {
        if let Some(corner) = &mut self.corner {
            corner.idle = idle;
        }
        self
    }

    pub fn hint(mut self, text: impl Into<SharedString>, held: bool) -> Self {
        self.hint = Some(Hint { text: text.into(), held });
        self
    }

    pub fn back(mut self, label: impl Into<SharedString>, name: impl Into<SharedString>, press: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.back = Some(Back { label: label.into(), name: name.into(), press: Rc::new(press) });
        self
    }

    pub fn glow(mut self, glow: Option<(Bounds<Pixels>, Glow)>) -> Self {
        self.glow = glow;
        self
    }

    pub fn option(mut self, id: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        self.options.push((id.into(), label.into()));
        self
    }

    pub fn picked(mut self, id: impl Into<SharedString>) -> Self {
        self.picked = id.into();
        self
    }

    pub fn on_pick(mut self, pick: impl Fn(SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.on_pick = Some(Rc::new(pick));
        self
    }
}

fn with_arrow_entry(child: impl IntoElement, handles: &[FocusHandle]) -> AnyElement {
    let (Some(first), Some(last)) = (handles.first(), handles.last()) else { return child.into_any_element() };
    let (first, last) = (first.clone(), last.clone());
    div().absolute().inset_0()
        .on_key_down(move |event: &KeyDownEvent, window, cx| {
            let target = match plain_key(event) {
                Some("down") => &first,
                Some("up") => &last,
                _ => return,
            };
            cx.stop_propagation();
            window.focus(target, cx);
        })
        .child(child)
        .into_any_element()
}

impl RenderOnce for DeskCard {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self { id, name, tall, wall, theme, picture, spot, marks, pulls, foot, above, hint, back, glow, options, picked, on_pick, corner, lead } = self;
        let around = Theme::of(cx);
        let seen = window.use_keyed_state((id.clone(), "size"), cx, |_, _| None::<Size<Pixels>>);
        let size = *seen.read(cx);
        let watched = seen.downgrade();
        let watch = watch_bounds(move |bounds, cx| {
            let _ = watched.update(cx, |seen, cx| {
                if *seen != Some(bounds.size) {
                    *seen = Some(bounds.size);
                    notify_later(cx);
                }
            });
        });
        let shown = size.zip(picture).map(|(size, draw)| {
            let inside = draw(size, window, cx);
            let theme = theme.unwrap_or_else(|| Rc::clone(&around));
            let worn = window.use_keyed_state((id.clone(), "worn"), cx, |_, _| Worn::new(Rc::clone(&theme)));
            let theme = worn.update(cx, |worn, cx| worn.wear(theme, window, cx));
            div().absolute().inset_0().child(scope(theme, div().size_full().child(inside)).still())
        });
        let interactive = lively(cx) && !shortcut::is_measuring(window, cx);
        let can_pick = interactive && on_pick.is_some() && options.windows(2).any(|pair| pair[0].0 != pair[1].0);
        let spot = spot.filter(|_| interactive).and_then(|mut spot| {
            if let Some(size) = size {
                spot.at = spot.at.intersect(&Bounds::new(Default::default(), size));
            }
            (!spot.at.is_empty()).then_some(spot)
        });
        let tab_marks = spot.is_none() && !can_pick;
        let mut handles = Vec::new();
        let mut button = |key: SharedString, spot: Spot| {
            let focus = window.use_keyed_state((id.clone(), key.clone()), cx, |_, cx| cx.focus_handle());
            let handle = focus.read(cx).clone().tab_stop(tab_marks);
            handles.push(handle.clone());
            keys::button(key, spot, cx)
                .track_focus(&handle)
                .ring(&around)
                .capture_key_down(|event, window, cx| {
                    if event.is_held && matches!(plain_key(event), Some("enter" | "space")) {
                        window.prevent_default();
                        cx.stop_propagation();
                    }
                })
        };
        let (body, overlay) = if can_pick { (None, spot) } else { (spot, None) };
        let overlay = overlay.map(|spot| button("spot".into(), spot).rounded(unit(ROUND)).into_any_element());
        let wash = around.wash(crate::Tone::Accent);
        let marks = marks.into_iter().filter(|_| interactive).map(|Mark { key, spot, hover }| {
            let name = spot.name.clone();
            button(format!("mark-{key}").into(), spot)
                .rounded_full()
                .occlude()
                .hover(move |style| style.bg(wash))
                .on_hover(move |over, window, cx| hover(*over, window, cx))
                .tip(name, &around)
        }).collect::<Vec<_>>();
        let spot = body.map(|spot| with_arrow_entry(keys::body(spot, true, &around, cx), &handles)).or(overlay);
        let shine = Shine { id: id.clone(), at: glow };
        let dock = (!options.is_empty()).then(|| {
            let dock = Dock { name: name.clone(), options, picked, on_pick };
            if can_pick { with_arrow_entry(dock, &handles) } else { keys::inactive(dock, around).into_any_element() }
        });
        div()
            .id(id)
            .role(Role::Group)
            .aria_label(name)
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                let Some(key) = plain_key(event) else { return };
                let Some(at) = handles.iter().position(|handle| handle.is_focused(window)) else { return };
                if let Some(to) = step_index(key, at, handles.len()) {
                    cx.stop_propagation();
                    window.focus(&handles[to], cx);
                }
            })
            .relative()
            .flex_none()
            .w_full()
            .h(unit(tall))
            .rounded(unit(ROUND))
            .overflow_hidden()
            .child(watch)
            .child(wall::Hung { wall, round: ROUND })
            .children(shown)
            .child(div().absolute().inset_0().occlude())
            .child(shine)
            .children(spot)
            .children(marks)
            .children(pulls.map(|(at, bottom, on_pull)| Grips { at, bottom, on_pull }))
            .children(dock)
            .children(size.filter(|_| foot.is_some() || above.is_some() || hint.is_some() || back.is_some()).map(|size| Foot { wide: size.width, foot, above, hint, back }))
            .children(corner)
            .children(lead.map(corner::leading))
    }
}

#[cfg(test)]
mod tests;
