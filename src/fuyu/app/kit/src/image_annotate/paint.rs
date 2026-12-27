use std::ops::DerefMut;

use tiny_skia::{Color, FillRule, FilterQuality, LineCap, LineJoin, Paint, Path, PathBuilder, Pattern, PixmapMut, PixmapRef, Rect, Shader, SpreadMode, Stroke, Transform};

use super::{
    cells,
    held::{Fresh, Held},
    letters::{Letters, Mask},
    mark::{Dot, Fill, Kind, LINE_HEIGHT, Mark, Span},
    patch::{PATCH_LINE, patch_pad},
};

const SOFT: u8 = 71;
const HIGHLIGHT: u8 = 97;
const DIM: u32 = 140;
const MAGNIFY: f32 = 2.0;
const MAX_SIDE: u32 = 32_767;
pub(super) const STRIP_PIXELS: u32 = 4 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    width: u32,
    height: u32,
    pub(super) pixels: Held,
    opaque: bool,
}

fn blank(width: u32, height: u32) -> Vec<u8> {
    vec![0; width as usize * height as usize * 4]
}

impl Picture {
    pub fn new(width: u32, height: u32, rgba: Vec<u8>) -> Option<Self> {
        Self::kept_in(width, height, rgba, blank)
    }

    pub fn kept_in<T: DerefMut<Target = [u8]> + Send + Sync + 'static>(width: u32, height: u32, mut rgba: T, blank: fn(u32, u32) -> T) -> Option<Self> {
        let fits = (1..=MAX_SIDE).contains(&width) && (1..=MAX_SIDE).contains(&height);
        if !fits || rgba.len() != width as usize * height as usize * 4 {
            return None;
        }
        let opaque = rgba.as_chunks::<4>().0.iter().all(|pixel| pixel[3] == 255);
        if !opaque {
            for pixel in rgba.as_chunks_mut::<4>().0 {
                let alpha = u32::from(pixel[3]);
                for channel in &mut pixel[..3] {
                    *channel = ((u32::from(*channel) * alpha + 127) / 255) as u8;
                }
            }
        }
        Some(Self { width, height, pixels: Fresh::new(rgba, blank).held(), opaque })
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    pub fn whole(&self) -> Cut {
        Cut { x: 0, y: 0, width: self.width, height: self.height }
    }

    pub fn rgba(&self) -> Vec<u8> {
        let mut rgba = self.pixels.to_vec();
        self.straighten(&mut rgba);
        rgba
    }

    pub fn rgba_in<T: DerefMut<Target = [u8]>>(&self, blank: impl FnOnce(u32, u32) -> T) -> T {
        let mut rgba = blank(self.width, self.height);
        rgba.copy_from_slice(&self.pixels);
        self.straighten(&mut rgba);
        rgba
    }

    fn straighten(&self, rgba: &mut [u8]) {
        if !self.opaque {
            for pixel in rgba.as_chunks_mut::<4>().0 {
                let alpha = u32::from(pixel[3]);
                if alpha == 0 {
                    continue;
                }
                for channel in &mut pixel[..3] {
                    *channel = ((u32::from(*channel) * 255 + alpha / 2) / alpha).min(255) as u8;
                }
            }
        }
    }

    pub fn color_at(&self, x: i32, y: i32) -> Option<u32> {
        let (x, y) = (u32::try_from(x).ok()?, u32::try_from(y).ok()?);
        if x >= self.width || y >= self.height {
            return None;
        }
        let at = (y * self.width + x) as usize * 4;
        Some(u32::from_be_bytes([0, self.pixels[at], self.pixels[at + 1], self.pixels[at + 2]]))
    }

    fn crop(&self, cut: Cut) -> Fresh {
        let row = cut.width as usize * 4;
        let mut pixels = self.pixels.blank(cut.width, cut.height);
        for (y, line) in pixels.chunks_exact_mut(row.max(1)).enumerate() {
            let from = ((cut.y as usize + y) * self.width as usize + cut.x as usize) * 4;
            line.copy_from_slice(&self.pixels[from..from + row]);
        }
        pixels
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cut {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

impl Cut {
    pub fn overlap(self, other: Self) -> Option<Self> {
        let (x, y) = (self.x.max(other.x), self.y.max(other.y));
        let right = (i64::from(self.x) + i64::from(self.width)).min(i64::from(other.x) + i64::from(other.width));
        let bottom = (i64::from(self.y) + i64::from(self.height)).min(i64::from(other.y) + i64::from(other.height));
        let (width, height) = (right - i64::from(x), bottom - i64::from(y));
        (width > 0 && height > 0).then_some(Self { x, y, width: width as u32, height: height as u32 })
    }

    fn joined(self, other: Self) -> Self {
        let (x, y) = (self.x.min(other.x), self.y.min(other.y));
        let right = (self.x + self.width as i32).max(other.x + other.width as i32);
        let bottom = (self.y + self.height as i32).max(other.y + other.height as i32);
        Self { x, y, width: (right - x) as u32, height: (bottom - y) as u32 }
    }

    pub fn around(span: Span) -> Self {
        let (x, y) = (span.x.floor() as i32, span.y.floor() as i32);
        let width = (span.right().ceil() as i32).saturating_sub(x).max(0) as u32;
        let height = (span.bottom().ceil() as i32).saturating_sub(y).max(0) as u32;
        Self { x, y, width, height }
    }

    pub fn rounded(span: Span) -> Self {
        let (x, y) = (span.x.round() as i32, span.y.round() as i32);
        let width = (span.right().round() as i32).saturating_sub(x).max(0) as u32;
        let height = (span.bottom().round() as i32).saturating_sub(y).max(0) as u32;
        Self { x, y, width, height }
    }

    pub fn span(self) -> Span {
        Span { x: self.x as f32, y: self.y as f32, width: self.width as f32, height: self.height as f32 }
    }
}

pub fn ink_on(color: u32) -> u32 {
    let [_, red, green, blue] = color.to_be_bytes();
    let light = 0.2126 * f32::from(red) + 0.7152 * f32::from(green) + 0.0722 * f32::from(blue);
    if light > 0.65 * 255.0 { 0x000000 } else { 0xFFFFFF }
}

fn reached(marks: &[Mark], limit: Cut, shown: Cut) -> Cut {
    marks.iter().filter_map(|mark| {
        let around = Cut::around(mark.bounds().grown(mark.size * 4.0));
        around.overlap(shown).and(around.overlap(limit))
    })
    .fold(shown, Cut::joined)
}

pub(super) fn strips(region: Cut) -> impl Iterator<Item = Cut> {
    let rows = (STRIP_PIXELS / region.width.max(1)).max(1);
    (0..region.height).step_by(rows as usize).map(move |offset| Cut {
        y: region.y + offset as i32,
        height: rows.min(region.height - offset),
        ..region
    })
}

pub fn compose(picture: &Picture, marks: &[Mark], limit: Cut, area: Cut, letters: &dyn Letters) -> Option<Picture> {
    let area = area.overlap(picture.whole())?;
    let mut pixels = picture.crop(area);
    let limit = limit.overlap(picture.whole()).filter(|_| !marks.is_empty());
    let covered = covered(picture, marks);
    let source = covered.as_ref().unwrap_or(picture);
    if let Some((limit, shown)) = limit.and_then(|limit| Some((limit, limit.overlap(area)?))) {
        let spot = marks.iter().position(|mark| matches!(mark.kind, Kind::Spotlight { .. }));
        let mut steps = vec![None; marks.len()];
        for region in strips(reached(marks, limit, shown)) {
            let Some(part) = shown.overlap(region) else { continue };
            let mut drawn = picture.crop(region);
            let mut layer = PixmapMut::from_bytes(&mut drawn, region.width, region.height)?;
            for (index, mark) in marks.iter().enumerate() {
                if Some(index) == spot {
                    spotlights(&mut layer, region, marks);
                }
                if Cut::around(mark.bounds().grown(mark.size * 4.0)).overlap(region).is_some() {
                    Brush { layer: &mut layer, region, picture: source, letters }.draw(mark, &mut steps[index]);
                }
            }
            let row = part.width as usize * 4;
            for y in 0..part.height as usize {
                let from = (((part.y - region.y) as usize + y) * region.width as usize + (part.x - region.x) as usize) * 4;
                let to = (((part.y - area.y) as usize + y) * area.width as usize + (part.x - area.x) as usize) * 4;
                pixels[to..to + row].copy_from_slice(&drawn[from..from + row]);
            }
        }
    }
    Some(Picture { width: area.width, height: area.height, pixels: pixels.held(), opaque: picture.opaque })
}

fn covered(picture: &Picture, marks: &[Mark]) -> Option<Picture> {
    let samples = marks.iter().any(|mark| matches!(mark.kind, Kind::Mosaic { auto: false, .. } | Kind::Blur { .. } | Kind::Magnify { .. }));
    let hidden: Vec<(Cut, u32)> = marks
        .iter()
        .filter_map(|mark| match mark.kind {
            Kind::Mosaic { from, to, auto: true } => Cut::rounded(Span::between(from, to)).overlap(picture.whole()).map(|area| (area, mark.color)),
            _ => None,
        })
        .collect();
    if !samples || hidden.is_empty() {
        return None;
    }
    let mut covered = picture.pixels.blank(picture.width, picture.height);
    covered.copy_from_slice(&picture.pixels);
    let row = picture.width as usize * 4;
    for (area, color) in hidden {
        let [_, red, green, blue] = color.to_be_bytes();
        for y in area.y as usize..area.y as usize + area.height as usize {
            let from = y * row + area.x as usize * 4;
            covered[from..from + area.width as usize * 4].as_chunks_mut::<4>().0.fill([red, green, blue, 255]);
        }
    }
    Some(Picture { pixels: covered.held(), ..*picture })
}

fn spotlights(layer: &mut PixmapMut<'_>, region: Cut, marks: &[Mark]) {
    let lit: Vec<Cut> = marks.iter().filter_map(|mark| if let Kind::Spotlight { from, to } = mark.kind { Cut::rounded(Span::between(from, to)).overlap(region) } else { None }).collect();
    let width = region.width as usize;
    for (at, pixel) in layer.data_mut().as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let x = region.x + (at % width) as i32;
        let y = region.y + (at / width) as i32;
        if lit.iter().any(|cut| x >= cut.x && y >= cut.y && x < cut.x + cut.width as i32 && y < cut.y + cut.height as i32) {
            continue;
        }
        for channel in &mut pixel[..3] {
            *channel = ((u32::from(*channel) * (255 - DIM) + 127) / 255) as u8;
        }
        pixel[3] = (DIM + (u32::from(pixel[3]) * (255 - DIM) + 127) / 255) as u8;
    }
}

fn solid(color: u32, alpha: u8) -> Paint<'static> {
    let [_, red, green, blue] = color.to_be_bytes();
    let mut paint = Paint { anti_alias: true, ..Paint::default() };
    paint.set_color(Color::from_rgba8(red, green, blue, alpha));
    paint
}

fn rounded(span: Span, radius: f32) -> Option<Path> {
    let radius = radius.min(span.width / 2.0).min(span.height / 2.0).max(0.0);
    if radius < 0.5 {
        return Rect::from_xywh(span.x, span.y, span.width, span.height).map(PathBuilder::from_rect);
    }
    let bend = radius * (1.0 - 0.552_284_8);
    let (left, top, right, bottom) = (span.x, span.y, span.right(), span.bottom());
    let mut path = PathBuilder::new();
    path.move_to(left + radius, top);
    path.line_to(right - radius, top);
    path.cubic_to(right - bend, top, right, top + bend, right, top + radius);
    path.line_to(right, bottom - radius);
    path.cubic_to(right, bottom - bend, right - bend, bottom, right - radius, bottom);
    path.line_to(left + radius, bottom);
    path.cubic_to(left + bend, bottom, left, bottom - bend, left, bottom - radius);
    path.line_to(left, top + radius);
    path.cubic_to(left, top + bend, left + bend, top, left + radius, top);
    path.close();
    path.finish()
}

fn through(points: &[Dot]) -> Option<Path> {
    let mut path = PathBuilder::new();
    let (first, rest) = points.split_first()?;
    path.move_to(first.x, first.y);
    for dot in rest {
        path.line_to(dot.x, dot.y);
    }
    path.finish()
}

struct Brush<'a, 'b> {
    layer: &'a mut PixmapMut<'b>,
    region: Cut,
    picture: &'a Picture,
    letters: &'a dyn Letters,
}

impl Brush<'_, '_> {
    fn place(&self) -> Transform {
        Transform::from_translate(-self.region.x as f32, -self.region.y as f32)
    }

    fn fill(&mut self, path: Option<Path>, color: u32, alpha: u8) {
        if let Some(path) = path {
            let place = self.place();
            self.layer.fill_path(&path, &solid(color, alpha), FillRule::Winding, place, None);
        }
    }

    fn line(&mut self, path: Option<Path>, color: u32, alpha: u8, width: f32) {
        if let Some(path) = path {
            let stroke = Stroke { width, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Stroke::default() };
            let place = self.place();
            self.layer.stroke_path(&path, &solid(color, alpha), &stroke, place, None);
        }
    }

    fn outlined(&mut self, path: Option<Path>, mark: &Mark, fill: Fill) {
        match fill {
            Fill::None => {}
            Fill::Soft => self.fill(path.clone(), mark.color, SOFT),
            Fill::Solid => self.fill(path.clone(), mark.color, 255),
        }
        self.line(path, mark.color, 255, mark.size);
    }

    fn draw(&mut self, mark: &Mark, step: &mut Option<u32>) {
        match &mark.kind {
            Kind::Rect { from, to, fill } => {
                let span = Span::between(*from, *to);
                self.outlined(Rect::from_xywh(span.x, span.y, span.width, span.height).map(PathBuilder::from_rect), mark, *fill);
            }
            Kind::Ellipse { from, to, fill } => {
                let span = Span::between(*from, *to);
                self.outlined(Rect::from_xywh(span.x, span.y, span.width, span.height).and_then(PathBuilder::from_oval), mark, *fill);
            }
            Kind::Line { from, to } => self.line(through(&[*from, *to]), mark.color, 255, mark.size),
            Kind::Arrow { from, to } => self.arrow(*from, *to, mark),
            Kind::Pen { points } => self.line(through(points), mark.color, 255, mark.size),
            Kind::Highlighter { points } => self.line(through(points), mark.color, HIGHLIGHT, mark.size),
            Kind::Mosaic { from, to, auto: true } => {
                let area = Cut::rounded(Span::between(*from, *to)).span();
                self.fill(Rect::from_xywh(area.x, area.y, area.width, area.height).map(PathBuilder::from_rect), mark.color, 255);
            }
            Kind::Mosaic { from, to, .. } => {
                let area = Cut::rounded(Span::between(*from, *to));
                if let Some(limit) = area.overlap(self.picture.whole()) {
                    let step = *step.get_or_insert_with(|| cells::cell_size(self.picture, limit, mark.size));
                    cells::mosaic(self.layer.data_mut(), self.region, self.picture, limit, step);
                }
            }
            Kind::Blur { from, to } => {
                let area = Cut::rounded(Span::between(*from, *to));
                if let Some(limit) = area.overlap(self.picture.whole()) {
                    let step = *step.get_or_insert_with(|| cells::blur_step(self.picture, limit, mark.size));
                    cells::blur(self.layer.data_mut(), self.region, self.picture, limit, step);
                }
            }
            Kind::Spotlight { .. } => {}
            Kind::Magnify { from, to } => self.magnify(Span::between(*from, *to), mark),
            Kind::Text { at, text, boxed } => self.words(*at, text, *boxed, mark),
            Kind::Number { at, value } => self.number(*at, *value, mark),
            Kind::Patch { from, to, lines } => self.patch(Span::between(*from, *to), lines, mark),
        }
    }

    fn patch(&mut self, area: Span, lines: &[String], mark: &Mark) {
        let area = Cut::rounded(area).span();
        self.fill(Rect::from_xywh(area.x, area.y, area.width, area.height).map(PathBuilder::from_rect), mark.color, 255);
        let (pad, step) = (patch_pad(mark.size), mark.size * PATCH_LINE);
        let top = area.y + pad.max((area.height - lines.len() as f32 * step) / 2.0) + (step - mark.size) / 2.0;
        for (index, line) in lines.iter().enumerate() {
            if let Some(mask) = self.letters.mask(line, mark.size) {
                self.stamp(&mask, (area.x + pad).round() as i32, (top + index as f32 * step).round() as i32, ink_on(mark.color));
            }
        }
    }

    fn arrow(&mut self, from: Dot, to: Dot, mark: &Mark) {
        let length = from.distance(to).max(1.0);
        let head = (mark.size * 4.0).max(10.0).min(length / 2.0);
        let (ux, uy) = ((to.x - from.x) / length, (to.y - from.y) / length);
        let base = Dot::new(to.x - ux * head, to.y - uy * head);
        let half = head * 0.5;
        self.line(through(&[from, base]), mark.color, 255, mark.size);
        let mut tip = PathBuilder::new();
        tip.move_to(to.x, to.y);
        tip.line_to(base.x - uy * half, base.y + ux * half);
        tip.line_to(base.x + uy * half, base.y - ux * half);
        tip.close();
        self.fill(tip.finish(), mark.color, 255);
    }

    fn magnify(&mut self, frame: Span, mark: &Mark) {
        let path = rounded(frame, frame.width.min(frame.height).min(mark.size * 4.0) / 2.0);
        let Some(path) = path else { return };
        let (width, height) = (frame.width / MAGNIFY, frame.height / MAGNIFY);
        let (left, top) = (frame.x + (frame.width - width) / 2.0, frame.y + (frame.height - height) / 2.0);
        if let Some(source) = PixmapRef::from_bytes(&self.picture.pixels, self.picture.width, self.picture.height)
            && width >= 1.0
            && height >= 1.0
        {
            let onto = Transform::from_row(MAGNIFY, 0.0, 0.0, MAGNIFY, frame.x - left * MAGNIFY, frame.y - top * MAGNIFY);
            let shader: Shader = Pattern::new(source, SpreadMode::Pad, FilterQuality::Bicubic, 1.0, onto);
            let paint = Paint { shader, anti_alias: true, ..Paint::default() };
            let place = self.place();
            self.layer.fill_path(&path, &paint, FillRule::Winding, place, None);
        }
        self.line(Some(path), mark.color, 255, mark.size);
    }

    fn words(&mut self, at: Dot, text: &str, boxed: bool, mark: &Mark) {
        let step = mark.size * LINE_HEIGHT;
        let lines: Vec<Option<Mask>> = text.split('\n').map(|line| if line.is_empty() { None } else { self.letters.mask(line, mark.size) }).collect();
        let mut color = mark.color;
        if boxed {
            let pad = mark.size * 0.3;
            let wide = lines.iter().flatten().map(|mask| mask.width).max().unwrap_or(0) as f32;
            let tall = lines.len() as f32 * step;
            self.fill(rounded(Span { x: at.x, y: at.y, width: wide, height: tall }.grown(pad), pad), mark.color, 255);
            color = ink_on(mark.color);
        }
        for (index, mask) in lines.iter().enumerate() {
            if let Some(mask) = mask {
                self.stamp(mask, at.x.round() as i32, (at.y + index as f32 * step).round() as i32, color);
            }
        }
    }

    fn number(&mut self, at: Dot, value: u32, mark: &Mark) {
        self.fill(PathBuilder::from_circle(at.x, at.y, mark.size), mark.color, 255);
        let Some(mask) = self.letters.mask(&value.to_string(), mark.size * 1.1) else { return };
        let Some((left, top, right, bottom)) = mask.inked() else { return };
        let x = (at.x - (left + right) as f32 / 2.0).round() as i32;
        let y = (at.y - (top + bottom) as f32 / 2.0).round() as i32;
        self.stamp(&mask, x, y, ink_on(mark.color));
    }

    fn stamp(&mut self, mask: &Mask, left: i32, top: i32, color: u32) {
        let area = Cut { x: left, y: top, width: mask.width, height: mask.height };
        let Some(seen) = area.overlap(self.region) else { return };
        let [_, red, green, blue] = color.to_be_bytes();
        let region = self.region;
        let data = self.layer.data_mut();
        for y in seen.y..seen.y + seen.height as i32 {
            for x in seen.x..seen.x + seen.width as i32 {
                let cover = u32::from(mask.cover[((y - top) as u32 * mask.width + (x - left) as u32) as usize]);
                let to = ((y - region.y) as u32 * region.width + (x - region.x) as u32) as usize * 4;
                for (channel, ink) in [red, green, blue, 255].into_iter().enumerate() {
                    data[to + channel] = ((u32::from(ink) * cover + u32::from(data[to + channel]) * (255 - cover) + 127) / 255) as u8;
                }
            }
        }
    }
}
