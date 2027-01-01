use std::{rc::Rc, sync::Arc};

use gpui::{AnyElement, App, Bounds, Context, ElementId, FocusHandle, InteractiveElement, IntoElement, ParentElement, Pixels, RenderImage, RenderOnce, Role, SharedString, StatefulInteractiveElement, Styled, Task, Window, div, px};

use crate::{
    control::plain_key,
    image::{Decoded, Fit, Image, Source, drawn},
    popup::{beside, notify_later, watch_bounds},
    theme::{Radius, Size, Theme, area, lively, unit},
};

const WIDE: f32 = 420.0;
const NARROWEST: f32 = 120.0;
const AWAY: f32 = 12.0;
const LONGEST: u32 = 2048;
const STEP: u32 = 128;
const FLATTEST: f32 = 3.0;
const TALLEST: f32 = 0.4;

#[derive(Clone)]
pub struct Shot {
    pub key: SharedString,
    pub name: SharedString,
    pub width: u32,
    pub height: u32,
}

pub type LoadShot = Rc<dyn Fn(usize, u32, &mut App) -> Task<Option<Decoded>>>;

#[derive(IntoElement)]
pub struct Peek {
    id: ElementId,
    name: SharedString,
    shots: Vec<Shot>,
    load: LoadShot,
    child: AnyElement,
}

struct Over {
    focus: FocusHandle,
    target: Bounds<Pixels>,
    pointer: bool,
    keys: bool,
    shown: bool,
    wait: Option<Task<()>>,
}

struct Held {
    pictures: Vec<Option<Arc<RenderImage>>>,
    _work: Task<()>,
}

fn ratio(width: u32, height: u32) -> f32 {
    (width.max(1) as f32 / height.max(1) as f32).clamp(TALLEST, FLATTEST)
}

fn sizes(ratios: &[f32], wide: f32, tall: f32, gap: f32) -> Vec<(f32, f32)> {
    let Some((&first, rest)) = ratios.split_first() else { return Vec::new() };
    let cells = rest.len().max(2) as f32;
    let cell = (wide - gap * (cells - 1.0)) / cells;
    let mut made = vec![(wide, wide / first)];
    made.extend(rest.iter().map(|ratio| (cell, cell / ratio)));
    let row = made.iter().skip(1).map(|size| size.1).fold(0.0, f32::max);
    let between = if rest.is_empty() { 0.0 } else { gap };
    let shrink = ((tall - between) / (made[0].1 + row)).min(1.0);
    if wide * shrink < NARROWEST {
        return Vec::new();
    }
    made.into_iter().map(|(width, height)| (width * shrink, height * shrink)).collect()
}

impl Peek {
    pub fn new(id: impl Into<ElementId>, name: impl Into<SharedString>, shots: Vec<Shot>, load: LoadShot, child: impl IntoElement) -> Self {
        Self { id: id.into(), name: name.into(), shots, load, child: child.into_any_element() }
    }
}

impl Over {
    fn new(cx: &mut Context<Self>) -> Self {
        Self { focus: cx.focus_handle(), target: Bounds::default(), pointer: false, keys: false, shown: false, wait: None }
    }

    fn want(&mut self, pointer: bool, keys: bool, cx: &mut Context<Self>) {
        let newly = pointer && !self.pointer || keys && !self.keys;
        (self.pointer, self.keys) = (pointer, keys);
        if !(pointer || keys) {
            self.put_away(cx);
            return;
        }
        if !newly || self.shown {
            return;
        }
        let rest = Theme::of(cx).motion.rest;
        self.wait = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(rest).await;
            let _ = this.update(cx, |this, cx| {
                this.shown = true;
                cx.notify();
            });
        }));
    }

    fn put_away(&mut self, cx: &mut Context<Self>) {
        self.wait = None;
        if std::mem::take(&mut self.shown) {
            cx.notify();
        }
    }
}

impl Held {
    fn new(count: usize, longest: u32, load: LoadShot, cx: &mut Context<Self>) -> Self {
        cx.on_release(|this, cx| {
            for picture in this.pictures.drain(..).flatten() {
                cx.drop_image(picture, None);
            }
        })
        .detach();
        let work = cx.spawn(async move |this, cx| {
            for at in 0..count {
                let coming = cx.update(|cx| load(at, longest, cx));
                let Some(mut decoded) = coming.await else { continue };
                decoded.frames.truncate(1);
                let Ok((shown, _)) = drawn(decoded) else { continue };
                let kept = this.update(cx, |this, cx| {
                    this.pictures[at] = Some(shown.image);
                    cx.notify();
                });
                if kept.is_err() {
                    break;
                }
            }
        });
        Self { pictures: vec![None; count], _work: work }
    }
}

fn pictures(id: &ElementId, name: SharedString, shots: &[Shot], load: LoadShot, over: &gpui::Entity<Over>, window: &mut Window, cx: &mut App) -> Option<AnyElement> {
    let theme = Theme::of(cx);
    let (target, area) = (over.read(cx).target, area(window, cx));
    let rem = window.rem_size();
    let gap = theme.space(Size::S).to_pixels(rem);
    let frame = gap * 2.0 + px(2.0);
    let under = area.bottom() - target.bottom() - px(AWAY);
    let above = target.top() - area.top() - px(AWAY);
    let wide = f32::from(unit(WIDE).to_pixels(rem).min(area.size.width - px(AWAY) * 2.0 - frame));
    let longest = shots.iter().map(|shot| wide * window.scale_factor() / ratio(shot.width, shot.height).min(1.0)).fold(0.0, f32::max);
    let longest = (longest.max(1.0) as u32).div_ceil(STEP).saturating_mul(STEP).min(LONGEST);
    let which = shots.iter().fold(format!("{id} {longest}"), |all, shot| all + " " + &shot.key);
    let count = shots.len();
    let held = window.use_keyed_state(SharedString::from(which), cx, |_, cx| Held::new(count, longest, load, cx));
    let ready: Vec<_> = held.read(cx).pictures.iter().zip(shots).filter_map(|(picture, shot)| Some((picture.clone()?, shot))).collect();
    let ratios: Vec<_> = ready.iter().map(|(_, shot)| ratio(shot.width, shot.height)).collect();
    let whole = sizes(&ratios, wide, f32::MAX, f32::from(gap));
    let needed = px(whole.first()?.1 + whole.get(1).map_or(0.0, |size| size.1)) + frame + gap;
    let below = under >= above || under >= needed;
    let room = if below { under } else { above };
    let sizes = sizes(&ratios, wide, f32::from(room - frame), f32::from(gap));
    if sizes.is_empty() {
        return None;
    }
    let units = |side: f32| side * 16.0 / f32::from(rem);
    let mut made = ready.into_iter().zip(sizes).enumerate().map(|(at, ((picture, shot), (width, height)))| {
        Image::new(("shot", at), Source::Ready(picture), shot.name.clone())
            .width(units(width))
            .height(units(height))
            .fit(Fit::Contain)
            .radius(Radius::Small)
            .into_any_element()
    });
    let first = made.next()?;
    let rest: Vec<_> = made.collect();
    let body = div()
        .id("peeked")
        .role(Role::Tooltip)
        .aria_label(name)
        .flex()
        .flex_col()
        .items_center()
        .gap(theme.space(Size::S))
        .p(theme.space(Size::S))
        .child(first)
        .children((!rest.is_empty()).then(|| div().flex().items_start().justify_center().gap(theme.space(Size::S)).children(rest)));
    Some(beside(&theme, target, below, body, window, cx).into_any_element())
}

impl RenderOnce for Peek {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self { id, name, shots, load, child } = self;
        let over = window.use_keyed_state((id.clone(), "peek"), cx, |_, cx| Over::new(cx));
        let (focus, pointer) = {
            let over = over.read(cx);
            (over.focus.clone(), over.pointer)
        };
        let keys = window.last_input_was_keyboard() && focus.contains_focused(window, cx);
        over.update(cx, |over, cx| over.want(pointer, keys, cx));
        let body = (over.read(cx).shown && lively(cx)).then(|| pictures(&id, name, &shots, load, &over, window, cx)).flatten();
        let watched = over.downgrade();
        let watch = watch_bounds(move |bounds, cx| {
            let _ = watched.update(cx, |over, cx| {
                if over.target != bounds {
                    over.target = bounds;
                    if over.shown {
                        notify_later(cx);
                    }
                }
            });
        });
        let (hovered, pressed, outside, scrolled, escaped) = (over.downgrade(), over.downgrade(), over.downgrade(), over.downgrade(), over.downgrade());
        div()
            .id(id)
            .relative()
            .w_full()
            .min_w_0()
            .track_focus(&focus)
            .on_hover(move |is_over, _, cx| {
                let _ = hovered.update(cx, |over, cx| over.want(*is_over, over.keys, cx));
            })
            .capture_any_mouse_down(move |_, _, cx| {
                let _ = pressed.update(cx, |over, cx| over.put_away(cx));
            })
            .on_mouse_down_out(move |_, _, cx| {
                let _ = outside.update(cx, |over, cx| over.put_away(cx));
            })
            .on_scroll(move |_, _, cx| {
                let _ = scrolled.update(cx, |over, cx| over.put_away(cx));
            })
            .capture_key_down(move |event, _, cx| {
                if plain_key(event) == Some("escape") {
                    let _ = escaped.update(cx, |over, cx| {
                        if over.shown {
                            cx.stop_propagation();
                        }
                        over.put_away(cx);
                    });
                }
            })
            .child(watch)
            .child(child)
            .children(body)
    }
}

#[cfg(test)]
mod tests;
