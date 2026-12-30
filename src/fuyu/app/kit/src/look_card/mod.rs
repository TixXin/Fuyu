mod reel;

use std::{rc::Rc, sync::Arc};

use gpui::{App, Background, Bounds, Corners, Div, ElementId, FocusHandle, FontWeight, Hsla, InteractiveElement, IntoElement, KeyDownEvent, ObjectFit, ParentElement, Rems, RenderImage, RenderOnce, Role, SharedString, Stateful, StatefulInteractiveElement, Styled, Toggled, Window, canvas, div, fill, linear_color_stop, linear_gradient, point, prelude::FluentBuilder, px, rems, rgb, size};

pub use self::reel::{Beat, Playing, Reel};
use crate::{corner::{CIRCLED, SQUIRCLE}, fade::paint_fade, control::{Cut, Lettered, Press, Ring, STRONG_RING, Tip, clipped, plain_key}, icon::Icon, pointer::paint_pointer, rim::{Bends, paint_rim}, theme::{Look, Radius, Size, Theme, Tone, lively, unit}, tween::Tween};

const LIGHT_INK: u32 = 0xf8_f6f0;
const DARK_INK: u32 = 0x18_181e;
const TALL: f32 = 76.0;
const NAMED: f32 = 20.0;
const AROUND: f32 = 4.0;
const EDGE: f32 = 1.5;
const SHARE: f32 = 0.76;
const HIGH: f32 = 34.0;
const DEEP_HIGH: f32 = 50.0;
const DEEP: u32 = 0x24_4a80;
const PALE: u32 = 0xc8_d5e8;
const PLAY: f32 = 17.0;
const PLAY_GROWS: f32 = 2.0;
const PLAY_REACH: f32 = 24.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Colors {
    pub base: u32,
    pub accent: u32,
}

impl Colors {
    fn ink(self) -> u32 {
        let [_, red, green, blue] = self.base.to_be_bytes().map(f32::from);
        if red.mul_add(0.299, green.mul_add(0.587, blue * 0.114)) > 140.0 { DARK_INK } else { LIGHT_INK }
    }
}

#[derive(Clone)]
pub struct Pane {
    pub wall: Option<Arc<RenderImage>>,
    pub behind: Option<Arc<RenderImage>>,
    pub opacity: f32,
    pub rim: Option<Look>,
    pub fade: Vec<(f32, Hsla)>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scene {
    pub wide: f32,
    pub high: f32,
    pub pointer: Option<(f32, f32)>,
}

type Hover = Rc<dyn Fn(bool, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct LookCard {
    id: ElementId,
    name: SharedString,
    colors: Colors,
    family: Option<SharedString>,
    radius: f32,
    pane: Option<Pane>,
    scene: Option<(Scene, Option<Arc<RenderImage>>)>,
    reel: Option<(Reel, Option<Arc<RenderImage>>)>,
    tag: SharedString,
    playing: Option<Playing>,
    is_switch: bool,
    note: SharedString,
    picked: bool,
    focus: Option<FocusHandle>,
    place: Option<(usize, usize)>,
    on_press: Option<Press>,
    on_hover: Option<Hover>,
}

impl LookCard {
    pub const INSET: f32 = AROUND + EDGE;

    pub fn new(id: impl Into<ElementId>, name: impl Into<SharedString>, colors: Colors) -> Self {
        Self { id: id.into(), name: name.into(), colors, family: None, radius: 24.0, pane: None, scene: None, reel: None, tag: SharedString::default(), playing: None, is_switch: false, note: SharedString::default(), picked: false, focus: None, place: None, on_press: None, on_hover: None }
    }

    pub fn family(mut self, family: Option<impl Into<SharedString>>) -> Self {
        self.family = family.map(Into::into);
        self
    }

    pub fn radius(mut self, radius: f32) -> Self {
        self.radius = radius;
        self
    }

    pub fn pane(mut self, pane: Pane) -> Self {
        self.pane = Some(pane);
        self
    }

    pub fn scene(mut self, scene: Scene, wall: Option<Arc<RenderImage>>) -> Self {
        self.scene = Some((scene, wall));
        self
    }

    pub fn reel(mut self, reel: Reel, wall: Option<Arc<RenderImage>>) -> Self {
        self.reel = Some((reel, wall));
        self
    }

    pub fn playing(mut self, playing: Option<Playing>) -> Self {
        self.playing = playing;
        self
    }

    pub fn tag(mut self, tag: impl Into<SharedString>) -> Self {
        self.tag = tag.into();
        self
    }

    pub fn switch(mut self) -> Self {
        self.is_switch = true;
        self
    }

    pub fn note(mut self, note: impl Into<SharedString>) -> Self {
        self.note = note.into();
        self
    }

    pub fn picked(mut self, picked: bool) -> Self {
        self.picked = picked;
        self
    }

    pub fn on_hover(mut self, hover: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_hover = Some(Rc::new(hover));
        self
    }

    pub fn on_press(mut self, press: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_press = Some(Rc::new(press));
        self
    }
}

fn play_key(card: &ElementId, name: &SharedString, is_playing: bool, hover: Hover, window: &mut Window, cx: &mut App) -> Stateful<Div> {
    let over = window.use_keyed_state((card.clone(), "over"), cx, |_, _| Tween::new(0.0));
    let near = over.read(cx).now(window, cx);
    let is_lit = is_playing || over.read(cx).target() > 0.5;
    let theme = Theme::of(cx);
    let (ground, ink) = if is_lit { (theme.colors.accent, theme.colors.on_accent) } else { (rgb(DARK_INK).opacity(0.45).into(), rgb(LIGHT_INK).into()) };
    let (click, enter) = (Rc::clone(&hover), Rc::clone(&hover));
    let key = div()
        .size(unit(PLAY + PLAY_GROWS * near))
        .rounded_full()
        .bg(ground)
        .border(px(1.0))
        .border_color(rgb(LIGHT_INK).opacity(0.28))
        .text_color(ink)
        .pl(unit(1.0))
        .flex()
        .items_center()
        .justify_center()
        .child(Icon::new("play").size(Size::Xs).scale(0.8));
    div()
        .id((card.clone(), "play"))
        .role(Role::Button)
        .aria_label(name.clone())
        .focusable()
        .tab_stop(lively(cx))
        .rounded_full()
        .ring(&theme)
        .absolute()
        .bottom(unit(AROUND + NAMED * theme.font_scale.max(1.0) * 0.5 - PLAY_REACH * 0.5))
        .left_0()
        .size(unit(PLAY_REACH))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .on_hover(move |inside, window, cx| {
            over.update(cx, |over, cx| {
                over.aim(f32::from(u8::from(*inside)), cx);
                cx.notify();
            });
            hover(*inside, window, cx);
        })
        .on_click(move |_, window, cx| {
            cx.stop_propagation();
            click(!is_playing, window, cx);
        })
        .on_key_down(move |event: &KeyDownEvent, window, cx| {
            if matches!(plain_key(event), Some("enter" | "space")) && !event.is_held {
                cx.stop_propagation();
                enter(!is_playing, window, cx);
            }
        })
        .child(key)
}

fn glinted(island: Bounds<gpui::Pixels>, along: f32, high: gpui::Pixels, window: &mut Window) {
    let (long, clear, lit) = (island.size.width * 0.26, rgb(LIGHT_INK).opacity(0.0), rgb(LIGHT_INK));
    let left = island.left() + (island.size.width - long * 2.0) * along;
    for (at, from, to) in [(left, clear, lit), (left + long, lit, clear)] {
        let bar = Bounds::new(point(at, island.bottom() - high), size(long, high));
        window.paint_quad(fill(bar, linear_gradient(90.0, linear_color_stop(from, 0.0), linear_color_stop(to, 1.0))));
    }
}

fn staged(beat: Beat, wall: Option<Arc<RenderImage>>, base: Hsla, round: Rems) -> impl IntoElement {
    let Beat { scene, glint, .. } = beat;
    div().absolute().inset_0().rounded(round).when(wall.is_none(), |made| made.bg(night())).child(canvas(|_, _, _| {}, move |at, (), window, _| {
        let one = window.rem_size();
        if let Some(wall) = wall {
            let whole = ObjectFit::Cover.get_bounds(at, wall.size(0));
            drop(window.paint_image(at, whole, Corners::all(round.to_pixels(one)), wall, 0, false));
        }
        let (wide, high) = (at.size.width * scene.wide, at.size.height * scene.high);
        if scene.high > 0.0 {
            let island = Bounds::new(at.origin + point((at.size.width - wide) * 0.5, px(0.0)), size(wide, high));
            let low = (high * 0.5).min(unit(9.0).to_pixels(one)) * CIRCLED;
            window.paint_quad(fill(island, base).corner_radii(Corners { bottom_left: low, bottom_right: low, ..Corners::default() }));
            if let Some(along) = glint {
                glinted(island, along, unit(2.5).to_pixels(one), window);
            }
        }
        if let Some((x, y)) = scene.pointer {
            paint_pointer(at.origin + point(at.size.width * x, at.size.height * y), unit(13.0).to_pixels(one), window);
        }
    }).size_full())
}

fn night() -> Background {
    linear_gradient(135.0, linear_color_stop(rgb(DEEP), 0.3), linear_color_stop(rgb(PALE), 0.7))
}

fn hung(pane: Pane, round: Rems, low: Rems) -> impl IntoElement {
    div().absolute().inset_0().rounded(round).when(pane.wall.is_none(), |made| made.bg(night())).child(canvas(|_, _, _| {}, move |at, (), window, _| {
        let one = window.rem_size();
        let wide = at.size.width * SHARE;
        let island = Bounds::new(at.origin + point((at.size.width - wide) * 0.5, px(0.0)), size(wide, unit(if pane.fade.is_empty() { HIGH } else { DEEP_HIGH }).to_pixels(one)));
        let low = low.to_pixels(one);
        let corners = Corners { bottom_left: low * CIRCLED, bottom_right: low * CIRCLED, ..Corners::default() };
        if let Some(wall) = pane.wall {
            let whole = ObjectFit::Cover.get_bounds(at, wall.size(0));
            drop(window.paint_image(at, whole, Corners::all(round.to_pixels(one)), wall, 0, false));
            if let Some(behind) = pane.behind {
                drop(window.paint_image(island, whole, corners, behind, 0, false));
            }
        }
        if let Some(look) = pane.rim {
            paint_rim(island, Bends { above: px(0.0), shoulder: px(0.0), below: low, exponent: SQUIRCLE }, look, window);
        }
        paint_fade(island, &pane.fade, window, |color, window| window.paint_quad(fill(island, color).corner_radii(corners)));
    }).size_full())
}

impl RenderOnce for LookCard {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self { id, name, colors, family, radius, pane, scene, reel, tag, playing, is_switch, note, picked, focus: held, place, on_press, on_hover } = self;
        let played = match reel {
            Some((reel, wall)) => Some((self::reel::beat(&reel, window, cx), wall)),
            None => scene.map(|(scene, wall)| (Beat::from(scene), wall)),
        };
        let along = self::reel::gone(playing, window, cx);
        let play = on_hover.map(|hover| play_key(&id, &name, playing.is_some(), hover, window, cx));
        let told = played.as_ref().filter(|(beat, _)| beat.tag > 0.0 && !tag.is_empty()).map(|(beat, _)| (beat.scene.high, beat.tag));
        let theme = Theme::of(cx);
        let lit = window.use_keyed_state((id.clone(), "lit"), cx, |_, _| Tween::new(f32::from(u8::from(picked))));
        lit.update(cx, |lit, cx| lit.aim(f32::from(u8::from(picked)), cx));
        let lit = lit.read(cx).now(window, cx);
        let (accent, ink) = (rgb(colors.accent), rgb(colors.ink()));
        let low = unit((radius * 0.5).clamp(6.0, 17.0));
        let island = div()
            .w(gpui::relative(SHARE))
            .h(unit(HIGH))
            .rounded_bl(rems(low.0 * CIRCLED))
            .rounded_br(rems(low.0 * CIRCLED))
            .bg(rgb(colors.base).opacity(pane.as_ref().map_or(1.0, |pane| if pane.fade.is_empty() { pane.opacity } else { 0.0 })))
            .px(unit(9.0))
            .flex()
            .items_center()
            .justify_between()
            .when_some(family, |made, family| made.font_family(family))
            .child(div().flex_none().size(unit(12.0)).rounded_full().border(unit(2.5)).border_color(accent))
            .child(div().min_w_0().cut().sized(&theme, Size::S).font_weight(FontWeight::SEMIBOLD).text_color(ink).child("09:41"))
            .child(div().flex_none().w(unit(10.0)).h(unit(4.0)).rounded_full().bg(accent));
        let (words, tip) = clipped((id.clone(), "name"), name.clone(), window, cx);
        let inset = unit(if theme.contrast { AROUND + EDGE - STRONG_RING } else { AROUND });
        let around = theme.wash(Tone::Accent).opacity(lit);
        let art = div()
            .relative()
            .w_full()
            .h(theme.grown(TALL))
            .rounded(theme.radius(Radius::Medium))
            .overflow_hidden()
            .bg(theme.colors.press)
            .children(pane.map(|pane| hung(pane, theme.radius(Radius::Medium), low)))
            .flex()
            .justify_center()
            .items_start()
            .map(|made| match played {
                Some((beat, wall)) => made.child(staged(beat, wall, rgb(colors.base).into(), theme.radius(Radius::Medium))),
                None => made.child(island),
            })
            .children(told.map(|(high, shown)| {
                div().absolute().top_0().left_0().right_0().h(gpui::relative(high)).pb(unit(5.0)).flex().justify_center().items_end()
                    .opacity(shown).sized(&theme, Size::S).text_color(ink).child(tag.clone())
            }));
        let label = div()
            .max_w_full()
            .min_w_0()
            .h(theme.grown(NAMED))
            .px(unit(9.0))
            .rounded_full()
            .bg(theme.thin(theme.colors.base, 0.92))
            .shadow(vec![theme.sheet_rim()])
            .flex()
            .items_center()
            .gap(unit(4.0))
            .sized(&theme, Size::S)
            .text_color(if picked { theme.colors.accent } else { theme.colors.text })
            .when(picked, |made| made.child(Icon::new("check").size(Size::Xs)))
            .child(words);
        let art = art.children(along.map(|along| {
            div().absolute().left(unit(AROUND * 2.0)).right(unit(AROUND * 2.0)).bottom(unit(1.0)).h(unit(2.0)).rounded_full()
                .bg(rgb(LIGHT_INK).opacity(0.35))
                .child(div().h_full().w(gpui::relative(along)).rounded_full().bg(theme.colors.accent))
        }));
        let beside = if play.is_some() { PLAY_REACH - 2.0 } else { AROUND };
        let art = art
            .child(div().absolute().left(unit(beside)).right(unit(beside)).bottom(unit(AROUND)).flex().justify_center().child(label))
            .children(play);
        let spoken = if note.is_empty() { name } else { format!("{name}, {note}").into() };
        div()
            .id(id)
            .role(if is_switch { Role::Switch } else { Role::RadioButton })
            .aria_label(spoken)
            .aria_toggled(if picked { Toggled::True } else { Toggled::False })
            .when_some(place, |made, (at, all)| made.aria_position_in_set(at).aria_size_of_set(all))
            .w_full()
            .min_w_0()
            .p(inset)
            .rounded(theme.around(Radius::Medium, unit(AROUND + EDGE)))
            .ring(&theme)
            .bg(around)
            .flex()
            .flex_col()
            .cursor_pointer()
            .map(|made| match held {
                Some(handle) => made.track_focus(&handle),
                None => made.tab_index(0).tab_stop(lively(cx)),
            })
            .hover({
                let hover = theme.colors.hover;
                move |style| style.bg(hover)
            })
            .active(|style| style.opacity(0.7))
            .when_some(on_press, |made, press| made.on_click(move |_, window, cx| press(window, cx)))
            .tip(tip, &theme)
            .child(art)
    }
}

#[derive(IntoElement)]
pub struct LookWall {
    id: ElementId,
    name: SharedString,
    columns: u16,
    cards: Vec<LookCard>,
    is_switches: bool,
}

impl LookWall {
    pub fn new(id: impl Into<ElementId>, name: impl Into<SharedString>, columns: u16) -> Self {
        Self { id: id.into(), name: name.into(), columns: columns.max(1), cards: Vec::new(), is_switches: false }
    }

    pub fn switches(mut self) -> Self {
        self.is_switches = true;
        self
    }

    pub fn cards(mut self, cards: impl IntoIterator<Item = LookCard>) -> Self {
        self.cards.extend(cards);
        self
    }
}

fn stepped(key: &str, at: usize, columns: usize, count: usize) -> Option<usize> {
    let to = match key {
        "left" => at.checked_sub(1)?,
        "right" => at + 1,
        "up" => at.checked_sub(columns)?,
        "down" => at + columns,
        "home" => 0,
        "end" => count.checked_sub(1)?,
        _ => return None,
    };
    (to < count).then_some(to)
}

impl RenderOnce for LookWall {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self { id, name, columns, cards, is_switches } = self;
        let gap = Theme::of(cx).space(Size::Xs);
        let count = cards.len();
        let handles = window.use_keyed_state((id.clone(), "cards"), cx, |_, _| Vec::<FocusHandle>::new());
        handles.update(cx, |handles, cx| handles.resize_with(count, || cx.focus_handle()));
        let handles = handles.read(cx).clone();
        let entry = handles.iter().position(|handle| handle.is_focused(window))
            .or_else(|| cards.iter().position(|card| card.picked)).unwrap_or(0);
        let live = lively(cx);
        let hovers: Vec<_> = cards.iter().map(|card| card.on_hover.clone()).collect();
        let tried = window.use_keyed_state((id.clone(), "tried"), cx, |_, _| None::<usize>);
        if let Some(at) = *tried.read(cx) && !handles.iter().any(|handle| handle.is_focused(window)) {
            tried.update(cx, |tried, _| *tried = None);
            if let Some(hover) = hovers.get(at).cloned().flatten() {
                window.defer(cx, move |window, cx| hover(false, window, cx));
            }
        }
        let cards = cards.into_iter().zip(handles.clone()).enumerate().map(|(at, (mut card, handle))| {
            card.place = Some((at + 1, count));
            card.focus = Some(handle.tab_index(0).tab_stop(live && at == entry));
            div().min_w_0().child(card)
        }).collect::<Vec<_>>();
        let grid = div()
            .id(id)
            .role(if is_switches { Role::Group } else { Role::RadioGroup })
            .aria_label(name)
            .mx(unit(-AROUND - EDGE))
            .grid()
            .grid_cols(columns)
            .gap(gap)
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                let Some(key) = plain_key(event) else { return };
                let Some(at) = handles.iter().position(|handle| handle.is_focused(window)) else { return };
                if let Some(to) = stepped(key, at, columns.into(), count) {
                    cx.stop_propagation();
                    window.focus(&handles[to], cx);
                    tried.update(cx, |tried, _| *tried = Some(to));
                    for (at, over) in [(at, false), (to, true)] {
                        if let Some(hover) = &hovers[at] {
                            hover(over, window, cx);
                        }
                    }
                    window.refresh();
                }
            })
            .children(cards);
        div().w_full().child(grid)
    }
}

#[cfg(test)]
mod tests;
