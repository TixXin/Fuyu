use std::ops::Range;

use objc2::{rc::Retained, runtime::AnyObject};
use objc2_app_kit::NSWindow;
use objc2_core_foundation::{CFData, CFRetained, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{CGDataProvider, CGImage, CGRectNull, CGWindowImageOption, CGWindowListOption};
use objc2_quartz_core::{CAEdgeAntialiasingMask, CALayer, kCAGravityResize};

const STEP: usize = 4;
const FAINT: u32 = 8;
const LEAST: usize = 4;
const TRIM: usize = 16;

pub(super) struct Picture {
    image: CFRetained<CGImage>,
    data: CFRetained<CFData>,
    row: usize,
    wide: usize,
    high: usize,
    pub(super) across: Range<usize>,
    pub(super) down: Range<usize>,
    pub(super) scale: f64,
}

#[derive(Clone, Copy)]
pub(super) enum Pick {
    First,
    Longest,
    Last,
}

fn within(count: usize, is_solid: impl Fn(usize) -> bool) -> Option<Range<usize>> {
    let first = (0..count).find(|at| is_solid(*at))?;
    let last = (0..count).rev().find(|at| is_solid(*at))?;
    Some(first..last + 1)
}

fn calm(whole: Range<usize>, pick: Pick, is_calm: impl Fn(usize) -> bool) -> Option<Range<usize>> {
    let (mut found, mut start) = (Vec::new(), whole.start);
    for at in whole.start..=whole.end {
        if at < whole.end && is_calm(at) {
            continue;
        }
        if at - start >= LEAST {
            found.push(start..at);
        }
        start = at + 1;
    }
    let picked = match pick {
        Pick::First => found.first(),
        Pick::Longest => found.iter().max_by_key(|calm| calm.len()),
        Pick::Last => found.last(),
    };
    picked.map(|calm| {
        let rim = (calm.len() / 4).min(TRIM);
        calm.start + rim..calm.end - rim
    })
}

impl Picture {
    #[expect(deprecated, reason = "the newer way asks for the right to record the screen and answers later")]
    pub(super) fn of(window: &NSWindow) -> Option<Self> {
        use objc2_core_graphics::CGWindowListCreateImage;
        let number = u32::try_from(window.windowNumber()).ok()?;
        let image = CGWindowListCreateImage(unsafe { CGRectNull }, CGWindowListOption::OptionIncludingWindow, number, CGWindowImageOption::BestResolution)?;
        if CGImage::bits_per_pixel(Some(&image)) != 32 {
            return None;
        }
        let data = CGDataProvider::data(CGImage::data_provider(Some(&image)).as_deref())?;
        let (wide, high) = (CGImage::width(Some(&image)), CGImage::height(Some(&image)));
        let mut picture = Self {
            row: CGImage::bytes_per_row(Some(&image)), wide, high, across: 0..wide, down: 0..high, scale: window.backingScaleFactor(), image, data,
        };
        let across = within(wide, |x| picture.dot(x, high / 2)[3] == u8::MAX)?;
        let down = within(high, |y| picture.dot(wide / 2, y)[3] == u8::MAX)?;
        let size = window.frame().size;
        let fits = |dots: usize, points: f64| (dots as f64 - points * picture.scale).abs() <= picture.scale;
        if !fits(across.len(), size.width) || !fits(down.len(), size.height) {
            return None;
        }
        (picture.across, picture.down) = (across, down);
        Some(picture)
    }

    pub(super) fn dot(&self, x: usize, y: usize) -> [u8; 4] {
        let start = y * self.row + x * 4;
        let bytes = unsafe { self.data.as_bytes_unchecked() };
        bytes.get(start..start + 4).and_then(|dot| dot.try_into().ok()).unwrap_or_default()
    }

    fn alike(&self, one: (usize, usize), other: (usize, usize)) -> bool {
        self.is_like(one.0, one.1, self.dot(other.0, other.1))
    }

    pub(super) fn is_like(&self, x: usize, y: usize, other: [u8; 4]) -> bool {
        let one = self.dot(x, y);
        one.iter().zip(other).map(|(one, other)| u32::from(one.abs_diff(other))).sum::<u32>() <= FAINT
    }

    pub(super) fn whole(&self) -> (Range<usize>, Range<usize>) {
        (0..self.wide, 0..self.high)
    }

    pub(super) fn calm_column(&self, across: Range<usize>, down: &Range<usize>, pick: Pick) -> Range<usize> {
        self.empty_column(across.clone(), down, pick).unwrap_or(across)
    }

    pub(super) fn empty_column(&self, across: Range<usize>, down: &Range<usize>, pick: Pick) -> Option<Range<usize>> {
        calm(across, pick, |x| down.clone().step_by(STEP).all(|y| self.alike((x, y), (x + 1, y))))
    }

    pub(super) fn calm_row(&self, across: &Range<usize>, down: Range<usize>, pick: Pick) -> Range<usize> {
        calm(down.clone(), pick, |y| across.clone().step_by(STEP).all(|x| self.alike((x, y), (x, y + 1)))).unwrap_or(down)
    }

    pub(super) fn blank_column(&self, across: Range<usize>, down: &Range<usize>, ground: [u8; 4], pick: Pick) -> Option<Range<usize>> {
        calm(across, pick, |x| down.clone().step_by(2).all(|y| self.is_like(x, y, ground)))
    }

    pub(super) fn is_plain(&self, x: usize, down: &Range<usize>) -> bool {
        let count = down.len().div_ceil(STEP);
        (1..4).any(|part| {
            let common = self.dot(x, down.start + down.len() * part / 4);
            down.clone().step_by(STEP).filter(|y| self.is_like(x, *y, common)).count() * 10 >= count * 6
        })
    }

    pub(super) fn piece(&self, across: &Range<usize>, down: &Range<usize>, column: &Range<usize>, row: &Range<usize>) -> Retained<CALayer> {
        let layer = CALayer::new();
        let image: &AnyObject = self.image.as_ref();
        unsafe {
            layer.setContents(Some(image));
            layer.setContentsGravity(kCAGravityResize);
        }
        layer.setContentsScale(self.scale);
        layer.setContentsRect(part(&(0..self.wide), &(0..self.high), across, down));
        layer.setContentsCenter(part(across, down, column, row));
        layer.setEdgeAntialiasingMask(CAEdgeAntialiasingMask::empty());
        layer
    }
}

fn part(wide: &Range<usize>, high: &Range<usize>, across: &Range<usize>, down: &Range<usize>) -> CGRect {
    let share = |dots: usize, of: &Range<usize>| dots as f64 / of.len() as f64;
    CGRect::new(
        CGPoint::new(share(across.start - wide.start, wide), share(high.end - down.end, high)),
        CGSize::new(share(across.len(), wide), share(down.len(), high)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_calm_stretch_is_pulled() {
        let is_calm = |at: usize| ![4, 6, 12, 18].contains(&at);
        assert_eq!(calm(0..19, Pick::Longest, is_calm), Some(8..11));
        assert_eq!(calm(0..19, Pick::Last, is_calm), Some(14..17));
        assert_eq!(calm(0..4, Pick::Last, |_| false), None);
    }

    #[test]
    fn the_shadow_around_the_window_is_left_out() {
        let alpha = [0, 40, 90, 255, 255, 254, 255, 90, 0];
        assert_eq!(within(9, |at| alpha[at] == 255), Some(3..7));
        assert_eq!(within(2, |at| alpha[at] == 255), None);
    }

    #[test]
    fn a_part_is_counted_from_the_bottom() {
        assert_eq!(part(&(0..100), &(0..200), &(25..75), &(0..50)), CGRect::new(CGPoint::new(0.25, 0.75), CGSize::new(0.5, 0.25)));
        assert_eq!(part(&(100..200), &(100..200), &(150..151), &(180..190)), CGRect::new(CGPoint::new(0.5, 0.1), CGSize::new(0.01, 0.1)));
    }
}
