use std::{sync::Arc, time::Duration};

use gpui::{App, Bounds, Corners, Global, ImageFrame, IntoElement, ObjectFit, ParentElement, Pixels, RenderImage, RenderOnce, Styled, Window, canvas, div, linear_color_stop, linear_gradient, prelude::FluentBuilder, px};

use crate::{theme::{Theme, unit}, tween::Tween};

const FOLDS: usize = 880;
const DEEP: [f32; 3] = [22.0, 40.0, 84.0];
const PALE: [f32; 3] = [206.0, 224.0, 246.0];
const DARK: [f32; 3] = [8.0, 14.0, 30.0];
const APART: f32 = 159.0;

#[derive(Clone, Default)]
pub enum Wall {
    #[default]
    Coming,
    Drawn,
    Light,
    Dark,
    Picture(Arc<RenderImage>),
}

#[derive(IntoElement)]
pub(super) struct Hung {
    pub(super) wall: Wall,
    pub(super) round: f32,
}

fn chance(at: i32, layer: u32) -> f32 {
    let mut mixed = (at as u32).wrapping_mul(0x9e37_79b9) ^ layer.wrapping_mul(0x85eb_ca6b);
    mixed = (mixed ^ (mixed >> 15)).wrapping_mul(0x2c1b_3c6d);
    mixed = (mixed ^ (mixed >> 12)).wrapping_mul(0x297a_2d39);
    (mixed ^ (mixed >> 15)) as f32 / u32::MAX as f32
}

fn wave(at: f32, layer: u32) -> f32 {
    let (whole, part) = (at.floor(), at.fract());
    let part = part * part * (3.0 - 2.0 * part);
    let (left, right) = (chance(whole as i32, layer), chance(whole as i32 + 1, layer));
    left + (right - left) * part
}

fn curtain() -> Option<Arc<RenderImage>> {
    let mix = |from: f32, to: f32, part: f32| from + (to - from) * part;
    let mut pixels = Vec::with_capacity(FOLDS * 4);
    for x in 0..FOLDS {
        let at = x as f32;
        let light: f32 = [(0.045, 0.45), (0.11, 0.3), (0.31, 0.17), (0.72, 0.08)].iter().zip(1..).map(|((often, share), layer)| share * wave(at * often, layer)).sum();
        let light = ((light - 0.28) * 2.1).clamp(0.0, 1.0);
        let gap = (at % APART - APART / 2.0).abs();
        let shade = (1.0 - gap / 5.0).clamp(0.0, 1.0) * 0.85;
        for channel in [2, 1, 0] {
            let lit = mix(DEEP[channel], PALE[channel], light);
            pixels.push(mix(lit, DARK[channel], shade) as u8);
        }
        pixels.push(u8::MAX);
    }
    let frame = ImageFrame::from_bgra(u32::try_from(FOLDS).ok()?, 1, pixels, Duration::ZERO).ok()?;
    Some(Arc::new(RenderImage::from_frames([frame])))
}

struct Curtain(Arc<RenderImage>);

impl Global for Curtain {}

fn shared_curtain(cx: &mut App) -> Option<Arc<RenderImage>> {
    if let Some(kept) = cx.try_global::<Curtain>() {
        return Some(Arc::clone(&kept.0));
    }
    let image = curtain()?;
    cx.set_global(Curtain(Arc::clone(&image)));
    Some(image)
}

fn spread(image: Arc<RenderImage>, round: f32, stretch: bool) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds: Bounds<Pixels>, (), window, _| {
            let corners = Corners::all(px(round * f32::from(window.rem_size()) / 16.0));
            let fit = if stretch { ObjectFit::Fill } else { ObjectFit::Cover };
            let whole = fit.get_bounds(bounds, image.size(0));
            let _ = window.paint_image(bounds, whole, corners, Arc::clone(&image), 0, false);
        },
    )
    .size_full()
}

impl RenderOnce for Hung {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self { wall, round } = self;
        let theme = Theme::of(cx);
        let came = window.use_keyed_state("wall", cx, |_, _| Tween::new(0.0));
        let is_here = !matches!(wall, Wall::Coming);
        came.update(cx, |came, cx| came.aim(if is_here { 1.0 } else { 0.0 }, cx));
        let shown = came.read(cx).now(window, cx);
        let inside = match wall {
            Wall::Coming => None,
            Wall::Light | Wall::Dark => {
                let color = if matches!(wall, Wall::Light) { gpui::rgb(0xf1f2f5) } else { gpui::rgb(0x1a191e) };
                Some(div().size_full().rounded(unit(round)).bg(color).into_any_element())
            }
            Wall::Picture(image) => Some(spread(image, round, false).into_any_element()),
            Wall::Drawn => {
                let image = shared_curtain(cx);
                let night = |share: f32| theme.colors.shadow.alpha(share);
                let shade = div().absolute().inset_0().rounded(unit(round)).bg(linear_gradient(180.0, linear_color_stop(night(0.0), 0.35), linear_color_stop(night(0.55), 1.0)));
                image.map(|image| div().size_full().child(spread(image, round, true)).child(shade).into_any_element())
            }
        };
        div()
            .absolute()
            .inset_0()
            .rounded(unit(round))
            .bg(theme.colors.sunken)
            .when_some(inside, |made, inside| made.child(div().size_full().opacity(shown).child(inside)))
    }
}
