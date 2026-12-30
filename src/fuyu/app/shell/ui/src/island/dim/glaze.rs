use std::{cell::Cell, path::{Path as File, PathBuf}, rc::Rc, sync::Arc, time::{Duration, SystemTime}};

use app_kit::{Look, Theme};
use app_shell_core::{open::dim::SeeThrough, settings::{Fade, Material}};
use app_shell_native::{Glazing, Outline, wallpaper::{self, Fit}};
use gpui::{
    AnyElement, App, AppContext, Bounds, Context, Corners, Global, ImageFrame, IntoElement, ObjectFit, ParentElement, Pixels,
    Hsla, Point, RenderImage, Rgba, Styled, Task, Window, canvas, div, point, px, rgb, size,
};

use super::Island;
use crate::outline::{rim, shoulder};

#[derive(Clone)]
pub struct Backing {
    pub image: Arc<RenderImage>,
    pub whole: Bounds<Pixels>,
}

impl PartialEq for Backing {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.image, &other.image) && self.whole == other.whole
    }
}

type Shapes = (f32, f32);
type Stamp = (PathBuf, Option<SystemTime>, usize, Shapes);

const SPREAD: u32 = 640;
const GRAIN: u32 = 512;
const COARSE: u32 = 11;

struct Grain(Arc<RenderImage>);

impl Global for Grain {}

#[derive(Default)]
pub(in crate::island) struct Glaze {
    given: Option<Backing>,
    matte: Option<(Stamp, Arc<RenderImage>)>,
    reading: Option<Task<()>>,
    was_open: bool,
    was_hidden: bool,
    peeked: bool,
    sent: Option<(Option<Glazing>, Option<Outline>, f32)>,
    missing: Rc<Cell<bool>>,
}

pub fn material_picture(file: &File, material: Material, shapes: Shapes) -> Option<Arc<RenderImage>> {
    let read = |longest| wallpaper::read(file, Fit::Longest(longest));
    let picture = match material {
        Material::Solid | Material::Clear => return None,
        Material::Matte => read(320)?.misted(12, 1.2).cropped(shapes).enlarged(SPREAD),
        Material::Frosted => read(480)?.misted(6, 1.5).cropped(shapes),
        Material::Liquid => read(1_600)?.misted(1, 1.2).cropped(shapes),
    };
    let frame = ImageFrame::from_bgra(picture.width, picture.height, picture.bgra, Duration::ZERO).ok()?;
    Some(Arc::new(RenderImage::from_frames([frame])))
}

fn grain() -> Option<Arc<RenderImage>> {
    let mut seed = 0x9e37_79b9_u32;
    let bgra = (0..GRAIN * GRAIN).flat_map(|_| {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        let light = if seed & 1 == 0 { 0 } else { u8::MAX };
        [light, light, light, ((seed >> 8) % COARSE) as u8]
    }).collect();
    let frame = ImageFrame::from_bgra(GRAIN, GRAIN, bgra, Duration::ZERO).ok()?;
    Some(Arc::new(RenderImage::from_frames([frame])))
}

fn shared_grain(cx: &mut App) -> Option<Arc<RenderImage>> {
    if let Some(kept) = cx.try_global::<Grain>() {
        return Some(Arc::clone(&kept.0));
    }
    let image = grain()?;
    cx.set_global(Grain(Arc::clone(&image)));
    Some(image)
}

fn corners(shape: Outline) -> Corners<Pixels> {
    let [top_left, top_right, bottom_right, bottom_left] = shape.radii.map(|radius| px(shape.circled(radius)));
    Corners { top_left, top_right, bottom_right, bottom_left }
}

fn color_at(image: &RenderImage, whole: Bounds<Pixels>, at: Point<Pixels>) -> Option<Hsla> {
    let size = image.size(0);
    let (wide, tall) = (u32::from(size.width), u32::from(size.height));
    let place = |at: Pixels, length: Pixels, count: u32| ((at / length) * count as f32).clamp(0.0, count as f32 - 1.0) as usize;
    let (x, y) = (place(at.x - whole.left(), whole.size.width, wide), place(at.y - whole.top(), whole.size.height, tall));
    let [blue, green, red, _] = *image.as_bytes(0)?.as_chunks::<4>().0.get(y * wide as usize + x)?;
    Some(rgb(u32::from_be_bytes([0, red, green, blue])).into())
}

fn sheet(shape: Outline, backing: Backing, grain: Option<Arc<RenderImage>>) -> impl IntoElement {
    canvas(|_, _, _| (), move |bounds, (), window, _| {
        let Backing { image, whole } = backing;
        let at = Bounds::new(bounds.origin + point(px(shape.left), px(shape.top)), size(px(shape.width), px(shape.height)));
        let whole = ObjectFit::Cover.get_bounds(Bounds::new(bounds.origin + whole.origin, whole.size), image.size(0));
        let round = corners(shape);
        let half = px(shape.shoulder * 0.5);
        for (is_right, x) in [(false, at.left() - half), (true, at.right() + half)] {
            if let Some((path, color)) = shoulder(&shape, bounds.origin, is_right).zip(color_at(&image, whole, point(x, at.top() + half))) {
                window.paint_path(path, color);
            }
        }
        drop(window.paint_image(at, whole, round, image, 0, false));
        let Some(grain) = grain else { return };
        let step = px(GRAIN as f32 / window.scale_factor());
        let count = |length: Pixels| (length / step).ceil() as usize;
        for row in 0..count(at.size.height) {
            for column in 0..count(at.size.width) {
                let tile = Bounds::new(at.origin + point(step * column as f32, step * row as f32), size(step, step));
                let (left, right) = (column == 0, tile.right() >= at.right());
                let (top, bottom) = (row == 0, tile.bottom() >= at.bottom());
                let kept = |on: bool, radius: Pixels| if on { radius } else { px(0.0) };
                let round = Corners {
                    top_left: kept(top && left, round.top_left), top_right: kept(top && right, round.top_right),
                    bottom_right: kept(bottom && right, round.bottom_right), bottom_left: kept(bottom && left, round.bottom_left),
                };
                drop(window.paint_image(at, tile, round, Arc::clone(&grain), 0, false));
            }
        }
    }).absolute().size_full()
}

fn screen_behind(window: &Window, cx: &App) -> Option<Bounds<Pixels>> {
    let screen = window.display(cx)?.bounds();
    Some(Bounds::new(screen.origin - window.bounds().origin, screen.size))
}

fn screen_shapes(cx: &App) -> Shapes {
    let sizes = cx.displays().into_iter().map(|screen| screen.bounds().size);
    let shapes = sizes.filter(|size| size.width > px(0.0) && size.height > px(0.0)).map(|size| size.width / size.height);
    let span = shapes.fold(None, |span: Option<Shapes>, shape| {
        Some(span.map_or((shape, shape), |(narrowest, widest)| (narrowest.min(shape), widest.max(shape))))
    });
    span.unwrap_or((0.0, f32::INFINITY))
}

impl Glaze {
    pub(super) fn peeked(&self) -> bool {
        self.peeked
    }
}

pub(in crate::island) struct Seen {
    ground: f32,
    least: f32,
    fade: Option<(Fade, f32)>,
}

impl Seen {
    const SOLID: Self = Self { ground: 1.0, least: 0.0, fade: None };

    pub fn stops(&self, base: Hsla, at_the_bottom: bool) -> Vec<(f32, Hsla)> {
        let Some((fade, share)) = &self.fade else { return vec![(0.0, base.opacity(self.ground))] };
        let from = Rgba::from(base);
        let to = fade.color.map_or(from, rgb);
        let mix = |one: f32, two: f32, part: f32| (two - one).mul_add(part, one);
        let mut stops: Vec<_> = fade.stops().into_iter().map(|(at, faded)| {
            let part = faded as f32 * share;
            let opacity = mix(self.ground, (fade.opacity(faded) as f32).max(self.least), *share);
            let color = Rgba { r: mix(from.r, to.r, part), g: mix(from.g, to.g, part), b: mix(from.b, to.b, part), a: from.a * opacity };
            (at as f32, Hsla::from(color))
        }).collect();
        if fade.goes_up(at_the_bottom) {
            stops.reverse();
            stops.iter_mut().for_each(|stop| stop.0 = 1.0 - stop.0);
        }
        stops
    }
}

impl Island {
    pub fn picture_material(&self) -> Material {
        let shown = self.shows_peek() || self.is_open();
        self.dim.look.worn(if shown { 1.0 } else { 0.0 }, self.shows_peek()).0.material
    }

    pub(in crate::island) fn panel_material(&self) -> Material {
        self.dim.look.worn(1.0, false).0.material
    }

    pub fn wear_picture(&mut self, look: SeeThrough, backing: Option<Backing>, cx: &mut Context<Self>) {
        if self.picture.is_none() || (self.dim.look == look && self.dim.glaze.given == backing) {
            return;
        }
        self.dim.look = look;
        self.dim.glaze.given = backing;
        cx.notify();
    }

    pub(super) fn read_wallpaper(&mut self, cx: &mut Context<Self>) {
        if self.picture.is_some() || !self.dim.look.wears(Material::Matte) {
            if let Some((_, image)) = self.dim.glaze.matte.take() {
                cx.drop_image(image, None);
            }
            self.dim.glaze.reading = None;
            return;
        }
        let Some(file) = wallpaper::file() else { return };
        let shapes = screen_shapes(cx);
        let had = self.dim.glaze.matte.as_ref().map(|(stamp, _)| stamp.clone());
        self.dim.glaze.reading = Some(cx.spawn(async move |island, cx| {
            let read = cx.background_spawn(async move {
                let changed = std::fs::metadata(&file).and_then(|facts| facts.modified()).ok();
                let frame = wallpaper::frame(&file);
                let stamp = (file, changed, frame, shapes);
                if had.as_ref() == Some(&stamp) {
                    return None;
                }
                let image = material_picture(&stamp.0, Material::Matte, shapes)?;
                Some((stamp, image))
            }).await;
            drop(island.update(cx, |island, cx| {
                if let Some(read) = read {
                    if let Some((_, old)) = island.dim.glaze.matte.replace(read) {
                        cx.drop_image(old, None);
                    }
                    cx.notify();
                }
            }));
        }));
    }

    pub(in crate::island) fn glaze(
        &mut self, shape: Outline, expanded: f64, opacity: f32, window: &Window, cx: &mut Context<Self>,
    ) -> (Seen, Option<AnyElement>) {
        let is_open = self.is_open();
        if std::mem::replace(&mut self.dim.glaze.was_open, is_open) != is_open && is_open {
            self.read_wallpaper(cx);
        }
        let is_hidden = self.is_hidden();
        if !std::mem::replace(&mut self.dim.glaze.was_hidden, is_hidden)
            && is_hidden
            && let Some((_, image)) = &self.dim.glaze.matte
        {
            cx.drop_image(Arc::clone(image), None);
        }
        let is_real = self.picture.is_none();
        let opened = expanded.clamp(0.0, 1.0) as f32;
        if self.shows_peek() {
            self.dim.glaze.peeked = true;
        } else if is_open || opened <= 0.0 {
            self.dim.glaze.peeked = false;
        }
        let (worn, cover, fade) = self.dim.look.worn(f64::from(opened), self.dim.glaze.peeked);
        let theme: Rc<Theme> = Self::theme(cx);
        let ground = worn.material.readable_ground(worn.ground, theme.look != Look::Dark);
        let least = worn.material.readable_ground(0.0, theme.look != Look::Dark) as f32;
        let (material, ground, cover) = (worn.material, ground as f32, cover as f32);
        let fade = fade.map(|(fade, share)| (fade, if fade.bar { share as f32 } else { opened })).filter(|(_, share)| *share > 0.0);
        let behind_notch = is_real && self.lines.notch().is_some();
        let share = if behind_notch || (ground >= 1.0 && worn.fade.is_some_and(|fade| !fade.bar)) { opened } else { 1.0 };
        let share = share.min(cover);
        let is_on = material != Material::Solid && share > 0.0 && !is_hidden;
        if is_real {
            let glazing = Glazing { liquid: material == Material::Liquid, dark: theme.look == Look::Dark };
            self.send_glass(material.shows_windows().then_some(glazing), is_on.then_some(shape), opacity * share);
        }
        if !is_on {
            return (Seen::SOLID, None);
        }
        let backing = if is_real {
            let image = self.dim.glaze.matte.as_ref().map(|(_, image)| Arc::clone(image)).filter(|_| material == Material::Matte);
            image.zip(screen_behind(window, cx)).map(|(image, whole)| Backing { image, whole })
        } else {
            self.dim.glaze.given.clone()
        };
        let is_bare = is_real && match material {
            Material::Matte => backing.is_none(),
            Material::Frosted | Material::Liquid => self.dim.glaze.missing.get(),
            Material::Solid | Material::Clear => false,
        };
        if is_bare {
            return (Seen::SOLID, None);
        }
        let speckled = material == Material::Matte;
        let grain = if speckled { shared_grain(cx) } else { None };
        let shines = material == Material::Liquid && !(is_real && cfg!(target_os = "macos"));
        let under = div().absolute().size_full().opacity(share)
            .children(backing.map(|backing| sheet(shape, backing, grain)))
            .children(shines.then(|| rim(shape)));
        let fade = fade.map(|(fade, own)| (fade, own.min(share)));
        (Seen { ground: 1.0 - (1.0 - ground) * share, least, fade }, Some(under.into_any_element()))
    }

    fn send_glass(&mut self, glazing: Option<Glazing>, shape: Option<Outline>, opacity: f32) {
        let Some(seat) = &self.seat else {
            self.dim.glaze.sent = None;
            return;
        };
        let wanted = (glazing, shape.filter(|_| glazing.is_some()), opacity);
        let before = self.dim.glaze.sent.replace(wanted);
        if before == Some(wanted) || (before.is_none() && glazing.is_none()) {
            return;
        }
        let missing = Rc::clone(&self.dim.glaze.missing);
        let is_new = before.is_none_or(|before| before.0 != glazing);
        seat.panel.soon(move |panel| {
            if is_new {
                missing.set(!panel.glass(glazing));
            }
            panel.glaze(wanted.1, opacity);
        });
    }
}
