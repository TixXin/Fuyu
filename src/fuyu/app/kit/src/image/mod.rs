mod qr;
mod store;

use std::{rc::Rc, sync::Arc, time::Duration};

use gpui::{App, Bounds, Context, Corners, DevicePixels, ElementId, Entity, InteractiveElement, IntoElement, ObjectFit, ParentElement, Pixels, RenderImage, RenderOnce, Role, SharedString, StatefulInteractiveElement, Styled, Task, Window, canvas, div, prelude::FluentBuilder, size};

use crate::{reach::Reached, control::{Press, Ring, Tip, clock}, icon::Icon, popup::notify_later, theme::{lively, Radius, Size, Theme, Tone, unit}, words::Word};

pub use store::{Decoded, Frame, LoadPicture, Shown, Trouble, Wanted, forget_pictures, serve_pictures};
pub(crate) use store::{Got, any_size, drawn, left, picture};
#[cfg(test)]
pub(crate) use store::held_bytes;

const SHORTEST: Duration = Duration::from_millis(20);
const USUAL: Duration = Duration::from_millis(100);
const UNKNOWN_RATIO: f32 = 1.5;

#[derive(Clone)]
pub enum Source {
    Key(SharedString),
    Ready(Arc<RenderImage>),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Fit {
    #[default]
    Cover,
    Contain,
}

#[derive(IntoElement)]
pub struct Image {
    id: ElementId,
    source: Source,
    load: Option<LoadPicture>,
    name: SharedString,
    ratio: Option<f32>,
    fit: Fit,
    radius: Radius,
    width: Option<f32>,
    height: Option<f32>,
    tallest: Option<f32>,
    on_press: Option<Press>,
}

pub(crate) struct Seen {
    pub token: Rc<()>,
    keys: Vec<Wanted>,
    began: Duration,
    waited: bool,
    step: Option<Task<()>>,
    pub longest: f32,
}

impl Seen {
    pub fn new(cx: &mut Context<Self>) -> Self {
        cx.on_release(|_, cx| left(cx)).detach();
        Self { token: Rc::default(), keys: Vec::new(), began: clock(cx), waited: false, step: None, longest: 0.0 }
    }

    pub(crate) fn holding(seen: &Entity<Self>, keys: &[Wanted], cx: &mut App) -> Rc<()> {
        if seen.read(cx).keys != keys {
            seen.update(cx, |seen, cx| {
                if !seen.keys.is_empty() {
                    seen.token = Rc::default();
                    left(cx);
                }
                seen.keys = keys.to_vec();
            });
        }
        seen.read(cx).token.clone()
    }

    pub(crate) fn holds(&self, keys: &[Wanted]) -> bool {
        self.keys == keys
    }

    pub(crate) fn reset(&mut self, cx: &mut App) {
        self.token = Rc::default();
        self.keys.clear();
        left(cx);
    }

    fn later(&mut self, wait: Duration, cx: &mut Context<Self>) {
        self.step = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            let _ = this.update(cx, |this, cx| {
                this.waited = true;
                this.step = None;
                cx.notify();
            });
        }));
    }
}

fn delay(image: &RenderImage, frame: usize) -> Duration {
    let given = image.frame_duration(frame);
    if given < SHORTEST { USUAL } else { given }
}

pub(crate) fn frame_at(image: &RenderImage, passed: Duration) -> (usize, Duration) {
    let count = image.frame_count();
    let whole: Duration = (0..count).map(|frame| delay(image, frame)).sum();
    if count < 2 || whole.is_zero() {
        return (0, Duration::MAX);
    }
    let mut rest = Duration::from_nanos(u64::try_from(passed.as_nanos() % whole.as_nanos()).unwrap_or_default());
    for frame in 0..count {
        let long = delay(image, frame);
        if rest < long {
            return (frame, long - rest);
        }
        rest -= long;
    }
    (0, USUAL)
}

pub(crate) fn playing(seen: &Entity<Seen>, image: &RenderImage, cx: &mut App) -> usize {
    if image.frame_count() < 2 || cx.reduce_motion() {
        return 0;
    }
    let (frame, left) = frame_at(image, clock(cx).saturating_sub(seen.read(cx).began));
    seen.update(cx, |seen, cx| {
        if seen.step.is_none() {
            seen.later(left, cx);
        }
    });
    frame
}

pub(crate) fn waited(seen: &Entity<Seen>, cx: &mut App) -> bool {
    let rest = Theme::of(cx).motion.rest;
    seen.update(cx, |seen, cx| {
        if !seen.waited && seen.step.is_none() {
            seen.later(rest, cx);
        }
        seen.waited
    })
}

pub(crate) fn natural(image: &RenderImage) -> gpui::Size<DevicePixels> {
    image.size(0)
}

impl Image {
    pub fn new(id: impl Into<ElementId>, source: Source, name: impl Into<SharedString>) -> Self {
        Self { id: id.into(), source, load: None, name: name.into(), ratio: None, fit: Fit::Cover, radius: Radius::Medium, width: None, height: None, tallest: None, on_press: None }
    }

    pub fn loaded(id: impl Into<ElementId>, key: impl Into<SharedString>, name: impl Into<SharedString>, load: LoadPicture) -> Self {
        Self { load: Some(load), ..Self::new(id, Source::Key(key.into()), name) }
    }

    pub fn qr(id: impl Into<ElementId>, text: &str, name: impl Into<SharedString>) -> Self {
        let load: LoadPicture = Rc::new(|wanted, cx| cx.background_executor().spawn(async move {
            qr::render(wanted.key.strip_prefix("qr:").ok_or(Trouble::Broken)?)
        }));
        Self::loaded(id, format!("qr:{text}"), name, load).fit(Fit::Contain).ratio(1.0).radius(Radius::Small)
    }

    pub fn ratio(mut self, ratio: f32) -> Self {
        self.ratio = (ratio.is_finite() && ratio > 0.0).then_some(ratio);
        self
    }

    pub fn fit(mut self, fit: Fit) -> Self {
        self.fit = fit;
        self
    }

    pub fn radius(mut self, radius: Radius) -> Self {
        self.radius = radius;
        self
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    pub fn height(mut self, height: f32) -> Self {
        self.height = Some(height);
        self
    }

    pub fn tallest(mut self, tallest: f32) -> Self {
        self.tallest = Some(tallest);
        self
    }

    pub fn on_press(mut self, press: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_press = Some(Rc::new(press));
        self
    }
}

impl RenderOnce for Image {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = Theme::of(cx);
        let colors = theme.colors;
        let seen = window.use_keyed_state((self.id.clone(), "seen"), cx, |_, cx| Seen::new(cx));
        let scale = window.scale_factor();
        let guess = [self.width, self.height].into_iter().flatten().reduce(f32::max).map_or(0.0, |side| f32::from(unit(side).to_pixels(window.rem_size())) * scale);
        let longest = seen.read(cx).longest.max(guess);
        let custom = self.load.is_some();
        let got = match &self.source {
            Source::Ready(image) => {
                let size = natural(image);
                Got::Here(Shown { width: u32::try_from(size.width.0).unwrap_or(1), height: u32::try_from(size.height.0).unwrap_or(1), image: Arc::clone(image) })
            }
            Source::Key(_) if longest == 0.0 => Got::Coming,
            Source::Key(key) => {
                let wanted = if self.load.is_some() { Wanted { key: key.clone(), longest: None } } else { Wanted::within(key.clone(), longest) };
                let token = Seen::holding(&seen, std::slice::from_ref(&wanted), cx);
                store::fetch(&wanted, self.load, &token, seen.entity_id(), cx)
            }
        };
        let (shown, trouble) = match got {
            Got::Coming => (None, None),
            Got::Here(shown) => (Some(shown), None),
            Got::Failed(trouble) => (None, Some(trouble)),
        };
        let frame = shown.as_ref().map_or(0, |shown| playing(&seen, &shown.image, cx));
        let slow = shown.is_none() && trouble.is_none() && waited(&seen, cx);
        let ratio = self.ratio.or_else(|| shown.as_ref().map(|shown| shown.width as f32 / shown.height as f32)).unwrap_or(UNKNOWN_RATIO);
        let corner = theme.radius(self.radius).to_pixels(window.rem_size());
        let fit = self.fit;
        let watcher = seen.downgrade();
        let painted = shown.clone();
        let drawing = canvas(
            move |bounds, window, cx| {
                let long = f32::from(bounds.size.width.max(bounds.size.height)) * window.scale_factor();
                let _ = watcher.update(cx, |seen, cx| {
                    if long > seen.longest {
                        seen.longest = long;
                        notify_later(cx);
                    }
                });
            },
            move |bounds, (), window, _| {
                if let Some(shown) = painted {
                    paint(bounds, &shown, frame, fit, corner, window);
                }
            },
        )
        .size_full();
        let trouble_words = trouble.map(|trouble| trouble.word().shared(theme.lang));
        div()
            .id(self.id)
            .role(if self.on_press.is_some() { Role::Button } else { Role::Image })
            .aria_label(self.name)
            .when_some(trouble_words.clone(), |made, words| made.aria_description(words))
            .when(slow, |made| made.aria_description(Word::Loading.shared(theme.lang)))
            .relative()
            .flex_none()
            .overflow_hidden()
            .rounded(theme.radius(self.radius))
            .map(|made| match (self.width, self.height) {
                (Some(width), Some(height)) => made.w(unit(width)).h(unit(height)),
                (Some(width), None) if custom => made.w(unit(width)).max_w_full().map(|mut made| {
                    made.style().aspect_ratio = Some(ratio);
                    made
                }),
                (Some(width), None) => made.w(unit(width)).h(unit(width / ratio)),
                (None, Some(height)) => made.h(unit(height)).w(unit(height * ratio)),
                (None, None) => made.w_full().map(|mut made| {
                    made.style().aspect_ratio = Some(ratio);
                    made
                }),
            })
            .when_some(self.tallest, |made, tallest| {
                let made = made.max_h(unit(tallest));
                if self.width.is_none() && self.height.is_none() { made.max_w(unit(tallest * ratio)) } else { made }
            })
            .when(shown.is_none() && (slow || trouble.is_some()), |made| made.bg(colors.hover))
            .child(drawing)
            .when(trouble.is_some(), |made| made.child(div().absolute().inset_0().flex().items_center().justify_center().child(Icon::new("image-off").size(Size::M).paint(Tone::Dim))))
            .when_some(trouble_words, |made, words| made.tip(words, &theme))
            .when_some(self.on_press, |made, press| made.tab_index(0).tab_stop(lively(cx)).ring(&theme).cursor_pointer().on_activate(move |_, window, cx| press(window, cx)))
    }
}

pub(crate) fn paint(bounds: Bounds<Pixels>, shown: &Shown, frame: usize, fit: Fit, corner: Pixels, window: &mut Window) {
    let natural = size(DevicePixels(i32::try_from(shown.width).unwrap_or(i32::MAX)), DevicePixels(i32::try_from(shown.height).unwrap_or(i32::MAX)));
    let inside = match fit {
        Fit::Cover => ObjectFit::Cover,
        Fit::Contain => ObjectFit::Contain,
    }
    .get_bounds(bounds, natural);
    let _ = window.paint_image(bounds, inside, Corners::all(corner), Arc::clone(&shown.image), frame, false);
}

#[cfg(test)]
mod tests;
