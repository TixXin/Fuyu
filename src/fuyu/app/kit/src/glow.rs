use std::{f32::consts::SQRT_2, sync::Arc, time::Duration};

use gpui::{App, AppContext, Bounds, Context, Corners, ImageFrame, Pixels, RenderImage, Task, Window, point, px, size};

use crate::theme::{Ground, Look};

const REACH: f32 = 64.0;
const LONG: usize = 256;
const KEPT: usize = 2;
const LOBES: [(f32, f32); 2] = [(9.0, 0.55), (22.0, 0.45)];

type Worn = (Ground, f32, f32);

#[derive(Default)]
pub struct Glows {
    made: Vec<Glow>,
    coming: Option<(Worn, Task<()>)>,
    watching: bool,
}

impl Glows {
    fn watch_release(&mut self, cx: &mut Context<Self>) {
        if !self.watching {
            self.watching = true;
            cx.on_release(Self::release).detach();
        }
    }

    fn drain_extra(&mut self, cx: &mut App) {
        let extra = self.made.len().saturating_sub(KEPT);
        for old in self.made.drain(..extra) {
            for image in old.corners.into_iter().chain(old.sides) {
                cx.drop_image(image, None);
            }
        }
    }

    pub fn release(&mut self, cx: &mut App) {
        self.coming = None;
        for old in self.made.drain(..) {
            for image in old.corners.into_iter().chain(old.sides) {
                cx.drop_image(image, None);
            }
        }
    }

    pub fn want(&mut self, ground: Ground, radius: f32, window: &Window, cx: &mut Context<Self>) {
        let wanted = (ground, radius, window.scale_factor());
        let is_coming = self.coming.as_ref().is_some_and(|(worn, _)| *worn == wanted);
        if is_coming || self.made.iter().any(|glow| glow.worn == wanted) {
            return;
        }
        if self.made.is_empty() {
            if let Some(glow) = Glow::new(wanted) {
                self.watch_release(cx);
                self.made.push(glow);
            }
            return;
        }
        let making = cx.background_spawn(async move { Glow::new(wanted) });
        let coming = cx.spawn(async move |this, cx| {
            let glow = making.await;
            let _ = this.update(cx, |this, cx| {
                this.coming = None;
                if let Some(glow) = glow {
                    this.watch_release(cx);
                    this.made.push(glow);
                }
                this.drain_extra(cx);
                cx.notify();
            });
        });
        self.coming = Some((wanted, coming));
    }

    pub fn paint(&self, ground: Ground) -> Option<impl Fn(Bounds<Pixels>, &mut Window) + use<>> {
        self.made.iter().rev().find(|glow| glow.worn.0 == ground).map(Glow::paint)
    }
}

struct Glow {
    worn: Worn,
    reach: usize,
    inner: usize,
    corners: [Arc<RenderImage>; 4],
    sides: [Arc<RenderImage>; 4],
}

struct Shade {
    base: [f32; 3],
    dark: [f32; 3],
    strength: f32,
}

fn parts(color: u32) -> [f32; 3] {
    let [_, red, green, blue] = color.to_be_bytes();
    [blue, green, red].map(f32::from)
}

fn erf(x: f32) -> f32 {
    let x = x * std::f32::consts::FRAC_2_SQRT_PI;
    let square = x * x;
    let x = x + (0.242_95 + (0.033_95 + 0.010_4 * square) * square) * (x * square);
    x / (1.0 + x * x).sqrt()
}

fn covered(distance: f32, blur: f32) -> f32 {
    0.5 - 0.5 * erf(distance / (blur * SQRT_2))
}

fn beside(depth: f32, scale: f32) -> f32 {
    LOBES.iter().map(|(blur, share)| share * covered(-depth, blur * scale)).sum()
}

fn rounded(radius: f32, blur: f32) -> (f32, f32) {
    let spread = blur * SQRT_2;
    let near = (radius * radius + 1.15 * 1.15 * spread * spread).sqrt();
    let far = (radius * radius + 4.0 * spread * spread).sqrt();
    (far, 2.0 * far / near)
}

fn in_corner(across: f32, down: f32, radius: f32, scale: f32) -> f32 {
    let one = |(blur, share): &(f32, f32)| {
        let blur = blur * scale;
        let (far, power) = rounded(radius, blur);
        let (x, y) = (far - across, far - down);
        let out = if x > 0.0 && y > 0.0 { (x.powf(power) + y.powf(power)).powf(1.0 / power) } else { x.max(0.0) + y.max(0.0) };
        share * covered(out + x.max(y).min(0.0) - far, blur)
    };
    LOBES.iter().map(one).sum()
}

fn grain(x: usize, y: usize) -> f32 {
    (52.982_918 * (0.067_110_56 * x as f32 + 0.005_837_15 * y as f32).fract()).fract()
}

fn drawn(width: usize, height: usize, shade: &Shade, alpha: impl Fn(usize, usize) -> f32) -> Option<Arc<RenderImage>> {
    let mut pixels = Vec::with_capacity(width * height * 4);
    for y in 0..height {
        for x in 0..width {
            let share = alpha(x, y) * shade.strength;
            let grain = grain(x, y);
            for (at, offset) in [0.0, 1.0 / 3.0, 2.0 / 3.0].into_iter().enumerate() {
                let exact = shade.base[at] + (shade.dark[at] - shade.base[at]) * share;
                pixels.push((exact + (grain + offset).fract()).clamp(0.0, 255.0) as u8);
            }
            pixels.push(u8::MAX);
        }
    }
    let frame = ImageFrame::from_bgra(u32::try_from(width).ok()?, u32::try_from(height).ok()?, pixels, Duration::ZERO).ok()?;
    Some(Arc::new(RenderImage::from_frames([frame])))
}

impl Glow {
    fn new((ground, radius, scale): Worn) -> Option<Self> {
        let shade = match ground.look() {
            Look::Dark => Shade { base: parts(ground.base()), dark: parts(ground.sheet()), strength: 0.75 },
            Look::Light => Shade { base: parts(ground.base()), dark: [0.0; 3], strength: 0.055 },
        };
        let widest = LOBES.iter().map(|(blur, _)| rounded(radius * scale, blur * scale).0).fold(0.0, f32::max);
        let (reach, inner) = ((REACH * scale).ceil() as usize, widest.ceil() as usize + 1);
        let side = reach + inner;
        let depth = |at: usize| at as f32 + 0.5 - reach as f32;
        let table: Vec<f32> = (0..side * side).map(|at| in_corner(depth(at % side), depth(at / side), radius * scale, scale)).collect();
        let line: Vec<f32> = (0..side).map(|at| beside(depth(at), scale)).collect();
        let flip = |at: usize, turned: bool| if turned { side - 1 - at } else { at };
        let corner = |right: bool, low: bool| drawn(side, side, &shade, |x, y| table[flip(y, low) * side + flip(x, right)]);
        Some(Self {
            worn: (ground, radius, scale),
            reach,
            inner,
            corners: [corner(false, false)?, corner(true, false)?, corner(false, true)?, corner(true, true)?],
            sides: [
                drawn(side, LONG, &shade, |x, _| line[x])?,
                drawn(side, LONG, &shade, |x, _| line[side - 1 - x])?,
                drawn(LONG, side, &shade, |_, y| line[y])?,
                drawn(LONG, side, &shade, |_, y| line[side - 1 - y])?,
            ],
        })
    }

    fn paint(&self) -> impl Fn(Bounds<Pixels>, &mut Window) + use<> {
        let (corners, sides, scale) = (self.corners.clone(), self.sides.clone(), self.worn.2);
        let (reach, inner) = (self.reach as f32, self.inner as f32);
        move |sheet, window| {
            let whole = |side: Pixels| (f32::from(side) * scale).round();
            let (left, top, right, low) = (whole(sheet.left()), whole(sheet.top()), whole(sheet.right()), whole(sheet.bottom()));
            let long = LONG as f32;
            let place = |x: f32, y: f32, width: f32, height: f32| Bounds::new(point(px(x / scale), px(y / scale)), size(px(width / scale), px(height / scale)));
            let mut put = |seen: Bounds<Pixels>, at: Bounds<Pixels>, image: &Arc<RenderImage>| {
                let _ = window.paint_image(seen, at, Corners::default(), Arc::clone(image), 0, false);
            };
            let side = reach + inner;
            let (across, down) = (f32::midpoint(left, right), f32::midpoint(top, low));
            let (wide, high) = (side.min(across - left + reach), side.min(down - top + reach));
            let (from, to) = (left + inner, right - inner);
            let mut x = from;
            while x < to {
                let width = long.min(to - x);
                put(place(x, top - reach, width, high), place(x, top - reach, long, side), &sides[2]);
                put(place(x, low + reach - high, width, high), place(x, low - inner, long, side), &sides[3]);
                x += long;
            }
            let (from, to) = (top + inner, low - inner);
            let mut y = from;
            while y < to {
                let height = long.min(to - y);
                put(place(left - reach, y, wide, height), place(left - reach, y, side, long), &sides[0]);
                put(place(right + reach - wide, y, wide, height), place(right - inner, y, side, long), &sides[1]);
                y += long;
            }
            for (at, image) in corners.iter().enumerate() {
                let (on_right, is_low) = (at % 2 == 1, at / 2 == 1);
                let x = if on_right { right - inner } else { left - reach };
                let y = if is_low { low - inner } else { top - reach };
                let seen_x = if on_right { right + reach - wide } else { x };
                let seen_y = if is_low { low + reach - high } else { y };
                put(place(seen_x, seen_y, wide, high), place(x, y, side, side), image);
            }
        }
    }
}
