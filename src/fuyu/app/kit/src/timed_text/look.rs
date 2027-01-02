use std::rc::Rc;

use gpui::{App, Context, EntityId, Hsla, SharedString};

use crate::{
    image::{Got, Wanted, left, picture},
    theme::{Paint, Theme, hex, legible},
};

const COVER_SIDE: f32 = 64.0;
const COVER_CONTRAST: f32 = 3.0;
const HUES: usize = 12;
const LEAST_SHARE: f32 = 0.01;
const DIMMEST: u8 = 15;
const BRIGHTEST: u8 = 80;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SungLook {
    pub color: Option<u32>,
    pub cover: SharedString,
    pub dim: u8,
    pub glow: bool,
    pub no_follow: bool,
}

#[derive(Default)]
pub(super) struct Cover {
    token: Rc<()>,
    asked: SharedString,
    key: SharedString,
    color: Option<u32>,
}

impl Cover {
    pub(super) fn new(cx: &mut Context<Self>) -> Self {
        cx.on_release(|_, cx| left(cx)).detach();
        Self::default()
    }

    fn sync(&mut self, next: &SharedString, cx: &mut App) {
        if self.asked != *next {
            if !self.asked.is_empty() {
                self.token = Rc::default();
                left(cx);
            }
            self.asked = next.clone();
        }
    }

    fn forget(&mut self) {
        self.key = SharedString::default();
        self.color = None;
    }
}

pub fn cover_color(bgra: &[u8]) -> Option<u32> {
    let mut hues = [[0.0_f32; 4]; HUES];
    let mut total = 0_u32;
    for pixel in bgra.as_chunks::<4>().0.iter().filter(|pixel| pixel[3] >= 128) {
        total += 1;
        let [red, green, blue] = [pixel[2], pixel[1], pixel[0]].map(f32::from);
        let most = red.max(green).max(blue);
        let least = red.min(green).min(blue);
        let spread = most - least;
        if most < 40.0 || least > 225.0 || spread < 36.0 {
            continue;
        }
        let lightness = (most + least) / 510.0;
        let saturation = spread / 255.0 / (1.0 - (2.0 * lightness - 1.0).abs());
        if saturation < 0.25 {
            continue;
        }
        let turn = if most == red {
            ((green - blue) / spread).rem_euclid(6.0)
        } else if most == green {
            (blue - red) / spread + 2.0
        } else {
            (red - green) / spread + 4.0
        };
        let weight = saturation * spread / 255.0;
        let hue = &mut hues[(turn * 2.0) as usize % HUES];
        for (sum, part) in hue.iter_mut().zip([red * weight, green * weight, blue * weight, weight]) {
            *sum += part;
        }
    }
    let [red, green, blue, weight] = hues.into_iter().reduce(|best, next| if next[3] > best[3] { next } else { best })?;
    if total == 0 || weight < total as f32 * LEAST_SHARE {
        return None;
    }
    let part = |sum: f32| (sum / weight).round().clamp(0.0, 255.0) as u32;
    Some(part(red) << 16 | part(green) << 8 | part(blue))
}

pub(super) fn readable(color: u32, theme: &Theme) -> Hsla {
    if theme.contrast {
        theme.paint(Paint::Custom(color))
    } else {
        legible(hex(color), theme.colors.surface, COVER_CONTRAST)
    }
}

impl SungLook {
    pub(super) fn bright(&self, paint: Paint, theme: &Theme, cover: &mut Cover, reader: EntityId, cx: &mut App) -> Hsla {
        if let Some(color) = self.color {
            cover.sync(&SharedString::default(), cx);
            return readable(color, theme);
        }
        cover.sync(&self.cover, cx);
        if !self.cover.is_empty() {
            match picture(&Wanted::within(self.cover.clone(), COVER_SIDE), &cover.token, reader, cx) {
                Got::Here(shown) => {
                    if cover.key != self.cover {
                        cover.key = self.cover.clone();
                        cover.color = shown.image.as_bytes(0).and_then(cover_color);
                    }
                }
                Got::Coming => {}
                Got::Failed(_) => cover.forget(),
            }
        } else {
            cover.forget();
        }
        cover.color.map_or_else(|| theme.paint(paint), |color| readable(color, theme))
    }

    pub(super) fn faint(&self, theme: &Theme) -> Hsla {
        if self.dim == 0 || theme.contrast {
            return theme.colors.faint;
        }
        theme.colors.text.opacity(f32::from(self.dim.clamp(DIMMEST, BRIGHTEST)) / 100.0)
    }
}
