use std::{sync::Arc, time::Duration};

use app_kit::desk_card::Wall;
use app_shell_core::settings::{LookSettings, Material, Side};
use app_shell_native::wallpaper::{self, Picture};
use gpui::{AppContext, Context, ImageFrame, RenderImage, Task};

use super::{LONGEST, Stage};
use crate::fresh::{FreshSettings, pages, try_update::TryUpdate};

pub(super) fn effective_material(look: &LookSettings, side: Side) -> Material {
    let seen = look.see_through();
    match side {
        Side::Closed => seen.closed.map_or(seen.material, |worn| worn.material),
        Side::Peek => seen.peek.map_or(seen.material, |worn| worn.material),
        Side::Open => seen.material,
    }
}

fn drawn_pattern() -> Option<Picture> {
    let (width, height) = (440u32, 120u32);
    let deep = [22.0_f32, 40.0, 84.0];
    let pale = [206.0_f32, 224.0, 246.0];
    let dark = [8.0_f32, 14.0, 30.0];
    let chance = |at: i32, layer: u32| -> f32 {
        let mut mixed = (at as u32).wrapping_mul(0x9e37_79b9) ^ layer.wrapping_mul(0x85eb_ca6b);
        mixed = (mixed ^ (mixed >> 15)).wrapping_mul(0x2c1b_3c6d);
        mixed = (mixed ^ (mixed >> 12)).wrapping_mul(0x297a_2d39);
        (mixed ^ (mixed >> 15)) as f32 / u32::MAX as f32
    };
    let wave = |at: f32, layer: u32| -> f32 {
        let (whole, part) = (at.floor(), at.fract());
        let part = part * part * (3.0 - 2.0 * part);
        let (left, right) = (chance(whole as i32, layer), chance(whole as i32 + 1, layer));
        left + (right - left) * part
    };
    let mix = |from: f32, to: f32, part: f32| from + (to - from) * part;
    let mut row = Vec::with_capacity(width as usize * 3);
    for x in 0..width {
        let at = x as f32 * 2.0;
        let light: f32 = [(0.045, 0.45), (0.11, 0.3), (0.31, 0.17), (0.72, 0.08)]
            .iter()
            .zip(1..)
            .map(|((often, share), layer)| share * wave(at * often, layer))
            .sum();
        let light = ((light - 0.28) * 2.1).clamp(0.0, 1.0);
        let gap = (at % 159.0 - 79.5).abs();
        let shade = (1.0 - gap / 5.0).clamp(0.0, 1.0) * 0.85;
        for channel in [2, 1, 0] {
            let lit = mix(deep[channel], pale[channel], light);
            row.push(mix(lit, dark[channel], shade));
        }
    }
    let mut bgra = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        let t = y as f32 / (height - 1) as f32;
        let night = ((t - 0.35) / 0.65).clamp(0.0, 1.0) * 0.55;
        for chunk in row.as_chunks::<3>().0 {
            for &c in chunk {
                bgra.push((c * (1.0 - night)).round().clamp(0.0, 255.0) as u8);
            }
            bgra.push(u8::MAX);
        }
    }
    Some(Picture { width, height, bgra })
}

fn image(picture: Picture) -> Option<Arc<RenderImage>> {
    let Picture { width, height, bgra } = picture;
    let frame = ImageFrame::from_bgra(width, height, bgra, Duration::ZERO).ok()?;
    Some(Arc::new(RenderImage::from_frames([frame])))
}

impl Stage {
    pub(super) fn wallpaper(cx: &mut Context<FreshSettings>) -> Task<()> {
        let file = wallpaper::file();
        cx.spawn(async move |this, cx| {
            let wall = cx.background_spawn(async move { image(wallpaper::read(&file?, LONGEST)?) }).await;
            this.try_update(cx, |this: &mut FreshSettings, cx| {
                this.stage.wall = wall.map_or(Wall::Drawn, Wall::Picture);
                cx.notify();
            });
        })
    }

    pub(in crate::fresh) fn backdrop_picture(&self) -> Option<Arc<RenderImage>> {
        match self.backdrop {
            3 => self.pattern.clone(),
            0 => self.wall_picture().or_else(|| self.pattern.clone()),
            _ => None,
        }
    }

    pub(in crate::fresh) fn backdrop_mist(&self, material: Material) -> Option<Arc<RenderImage>> {
        let list = match self.backdrop {
            3 => &self.pattern_mists,
            0 if self.wall_picture().is_none() => &self.pattern_mists,
            0 => &self.mists,
            _ => return None,
        };
        list.iter().find(|(one, _)| *one == material).map(|(_, image)| Arc::clone(image))
    }

    pub(in crate::fresh) fn wall_picture(&self) -> Option<Arc<RenderImage>> {
        if let Wall::Picture(image) = &self.wall { Some(Arc::clone(image)) } else { None }
    }

    pub(in crate::fresh) fn mist(&self, material: Material) -> Option<Arc<RenderImage>> {
        self.mists.iter().find(|(one, _)| *one == material).map(|(_, image)| Arc::clone(image))
    }
}

impl FreshSettings {
    pub(super) fn prepare_mist(&mut self, cx: &mut Context<Self>) {
        if matches!(self.stage.backdrop, 1 | 2) {
            return;
        }
        let is_pattern = self.stage.backdrop == 3 || self.stage.wall_picture().is_none();
        let wall = (!is_pattern).then(|| self.stage.wall_picture()).flatten();
        if !is_pattern && wall.is_none() {
            return;
        }
        let selected = effective_material(&self.picture_look(), self.side_shown());
        let show_all = matches!(self.at.as_ref(), pages::MATERIAL | pages::FADE | crate::pages::LOOK);
        let already = |one| {
            if is_pattern {
                self.stage.pattern_mists.iter().any(|(m, _)| *m == one)
            } else {
                self.stage.mist(one).is_some()
            }
        };
        let Some(material) = std::iter::once(selected).chain(Material::ALL).find(|one| {
            (*one == selected || show_all) && !matches!(one, Material::Clear | Material::Solid) && !already(*one)
        }) else { return };
        if self.stage.processing.as_ref().is_some_and(|(key, _)| *key == (is_pattern, material)) {
            return;
        }
        let need_pattern = is_pattern && self.stage.pattern.is_none();
        let task = cx.spawn(async move |this, cx| {
            let made = cx.background_spawn(async move {
                let (pattern, raw) = if is_pattern {
                    let pattern = need_pattern.then(drawn_pattern).flatten().and_then(image);
                    (pattern, drawn_pattern()?)
                } else {
                    let wall = wall?;
                    let size = wall.size(0);
                    (None, Picture { width: size.width.into(), height: size.height.into(), bgra: wall.as_bytes(0)?.to_vec() })
                };
                let small = |edge: u32| raw.enlarged(edge.min(raw.width.max(raw.height)));
                let mist = image(match material {
                    Material::Matte => small(320_u32).misted(12, 1.2).enlarged(1280),
                    Material::Frosted => small(480).misted(6, 1.5),
                    Material::Liquid => small(1600).misted(1, 1.2),
                    _ => return None,
                })?;
                Some((pattern, mist))
            }).await;
            if let Some((pattern, mist)) = made {
                this.try_update(cx, |this, cx| {
                    if is_pattern {
                        if let Some(pattern) = pattern {
                            if this.stage.pattern.is_none() {
                                this.stage.pattern = Some(pattern);
                            } else {
                                cx.drop_image(pattern, None);
                            }
                        }
                        if !this.stage.pattern_mists.iter().any(|(one, _)| *one == material) {
                            this.stage.pattern_mists.push((material, mist));
                        } else {
                            cx.drop_image(mist, None);
                        }
                    } else if !this.stage.mists.iter().any(|(one, _)| *one == material) {
                        this.stage.mists.push((material, mist));
                    } else {
                        cx.drop_image(mist, None);
                    }
                    this.stage.processing = None;
                    cx.notify();
                });
            } else {
                this.try_update(cx, |this, _| {
                    if this.stage.processing.as_ref().is_some_and(|(key, _)| *key == (is_pattern, material)) {
                        this.stage.processing = None;
                    }
                });
            }
        });
        self.stage.processing = Some(((is_pattern, material), task));
    }
}
