use std::{sync::Arc, time::Duration};

use app_kit::desk_card::Wall;
use app_shell_core::settings::{LookSettings, Material, Side};
use app_shell_native::wallpaper::{self, Fit, Picture};
use gpui::{AppContext, Context, ImageFrame, RenderImage, Task, Window};

use super::{BARE, LEAST_ACROSS, MOST_ACROSS, NARROWEST, Stage, TALLEST, WIDEST};
use crate::fresh::{FreshSettings, pages, try_update::TryUpdate};

pub(super) fn effective_material(look: &LookSettings, side: Side) -> Material {
    let seen = look.see_through();
    match side {
        Side::Closed => seen.closed.map_or(seen.material, |worn| worn.material),
        Side::Peek => seen.peek.map_or(seen.material, |worn| worn.material),
        Side::Open => seen.material,
    }
}

pub(super) fn across(window: &Window) -> u32 {
    let shown = WIDEST * f32::from(window.rem_size()) / 16.0 * window.scale_factor();
    shown.clamp(LEAST_ACROSS, MOST_ACROSS).round() as u32
}

fn covering(across: u32) -> Fit {
    Fit::Cover { width: across, height: (across as f32 * TALLEST / WIDEST) as u32, shapes: (NARROWEST, WIDEST / BARE) }
}

fn edge_within(edge: u32, longest: u32, whole: u32) -> u32 {
    let share = f64::from(longest) / f64::from(whole.max(longest).max(1));
    ((f64::from(edge) * share).round() as u32).clamp(1, longest.max(1))
}

fn is_heavy(material: Material) -> bool {
    material == Material::Liquid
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
    Some(Picture { width, height, whole: width, bgra })
}

fn image(picture: Picture) -> Option<Arc<RenderImage>> {
    let Picture { width, height, bgra, .. } = picture;
    let frame = ImageFrame::from_bgra(width, height, bgra, Duration::ZERO).ok()?;
    Some(Arc::new(RenderImage::from_frames([frame])))
}

impl Stage {
    pub(super) fn wallpaper(across: u32, cx: &mut Context<FreshSettings>) -> Task<()> {
        let file = wallpaper::file();
        cx.spawn(async move |this, cx| {
            let read = cx.background_spawn(async move {
                let picture = wallpaper::read(&file?, covering(across))?;
                Some((picture.whole, image(picture)?))
            }).await;
            this.try_update(cx, |this: &mut FreshSettings, cx| {
                if let Some((whole, wall)) = read {
                    this.stage.wall_whole = whole;
                    if let Wall::Picture(old) = std::mem::replace(&mut this.stage.wall, Wall::Picture(wall)) {
                        cx.drop_image(old, None);
                    }
                } else if matches!(this.stage.wall, Wall::Coming) {
                    this.stage.wall = Wall::Drawn;
                }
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
    pub(super) fn sharpen_wall(&mut self, window: &Window, cx: &mut Context<Self>) {
        let across = across(window);
        if across > self.stage.wall_across && matches!(self.stage.wall, Wall::Picture(_)) {
            self.stage.wall_across = across;
            self.stage._reading = Stage::wallpaper(across, cx);
        }
    }

    fn shows_every_mist(&self) -> bool {
        matches!(self.at.as_ref(), pages::MATERIAL | pages::FADE | crate::pages::LOOK)
    }

    pub(super) fn rest_backdrop(&mut self, cx: &mut Context<Self>) {
        let mut gone = Vec::new();
        if self.stage.backdrop != 3 && self.stage.wall_picture().is_some() {
            gone.extend(self.stage.pattern.take());
            gone.extend(self.stage.pattern_mists.drain(..).map(|(_, image)| image));
        }
        if !self.shows_every_mist() && self.stage.mists.iter().any(|(material, _)| is_heavy(*material)) {
            let look = self.picture_look();
            let worn = [Side::Closed, Side::Peek, Side::Open].map(|side| effective_material(&look, side));
            let unworn = self.stage.mists.extract_if(.., |(material, _)| is_heavy(*material) && !worn.contains(material));
            gone.extend(unworn.map(|(_, image)| image));
        }
        let is_seen = pages::is_tab(&self.at);
        if std::mem::replace(&mut self.stage.was_seen, is_seen) && !is_seen {
            let mists = self.stage.mists.iter().map(|(_, image)| Arc::clone(image));
            gone.extend(self.stage.wall_picture().into_iter().chain(mists));
        }
        for image in gone {
            cx.drop_image(image, None);
        }
    }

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
        let show_all = self.shows_every_mist();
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
        let whole = if is_pattern { 0 } else { self.stage.wall_whole };
        let task = cx.spawn(async move |this, cx| {
            let made = cx.background_spawn(async move {
                let drawn = if is_pattern { Some(drawn_pattern()?) } else { None };
                let (size, bgra): ((u32, u32), &[u8]) = match (&drawn, &wall) {
                    (Some(drawn), _) => ((drawn.width, drawn.height), drawn.bgra.as_slice()),
                    (None, Some(wall)) => {
                        let size = wall.size(0);
                        ((size.width.into(), size.height.into()), wall.as_bytes(0)?)
                    }
                    (None, None) => return None,
                };
                let small = |edge: u32| Picture::resized(bgra, size, edge_within(edge, size.0.max(size.1), whole));
                let mist = image(match material {
                    Material::Matte => small(320).misted(12, 1.2).enlarged(640),
                    Material::Frosted => small(480).misted(6, 1.5),
                    Material::Liquid => small(1600).misted(1, 1.2),
                    _ => return None,
                })?;
                Some((drawn.filter(|_| need_pattern).and_then(image), mist))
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fresh::home::SHORTEST;

    #[test]
    fn a_mist_is_as_soft_on_a_cut_wallpaper_as_on_the_whole_one() {
        assert_eq!(edge_within(320, 1840, 1840), 320);
        assert_eq!(edge_within(1600, 1840, 3680), 800);
        assert_eq!(edge_within(480, 440, 0), 440);
        assert_eq!(edge_within(320, 0, 0), 1);
    }

    #[test]
    fn the_wallpaper_keeps_every_shape_the_page_may_show() {
        let Fit::Cover { width, height, shapes: (narrowest, widest) } = covering(1840) else { panic!("the page is covered") };
        assert_eq!((width, height), (1840, 600));
        assert!(narrowest <= 1.35 && widest >= WIDEST / SHORTEST);
    }
}
