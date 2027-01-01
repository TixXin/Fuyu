use std::path::{Path, PathBuf};

use crate::system;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub whole: u32,
    pub bgra: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fit {
    Longest(u32),
    Cover { width: u32, height: u32, shapes: (f32, f32) },
}

impl Fit {
    pub(crate) fn longest(self, (width, height): (u32, u32)) -> u32 {
        match self {
            Self::Longest(longest) => longest,
            Self::Cover { width: wide, height: tall, .. } => {
                let share = |shown: u32, side: u32| f64::from(shown) / f64::from(side.max(1));
                let scale = share(wide, width).max(share(tall, height)).min(1.0);
                let longest = (f64::from(width.max(height)) * scale).round() as u32;
                longest.clamp(1, wide.max(tall).saturating_mul(2).max(1))
            }
        }
    }

    pub(crate) fn kept(self, size: (u32, u32)) -> (u32, u32) {
        match self {
            Self::Longest(_) => size,
            Self::Cover { shapes, .. } => kept(size, shapes),
        }
    }
}

fn kept((width, height): (u32, u32), (narrowest, widest): (f32, f32)) -> (u32, u32) {
    if width == 0 || height == 0 {
        return (width, height);
    }
    let held = |side: u32, wanted: f32| {
        let wanted = (wanted.ceil() as u32).clamp(1, side);
        wanted + (side - wanted) % 2
    };
    let shape = width as f32 / height as f32;
    if shape < narrowest {
        (width, held(height, width as f32 / narrowest))
    } else if shape > widest {
        (held(width, height as f32 * widest), height)
    } else {
        (width, height)
    }
}

pub fn file() -> Option<PathBuf> {
    system::wallpaper_file()
}

pub fn frame(file: &Path) -> usize {
    system::wallpaper_frame(file)
}

pub fn read(file: &Path, fit: Fit) -> Option<Picture> {
    system::wallpaper_picture(file, fit)
}

const GRAIN: i32 = 1;
const PASSES: usize = 3;
const FINE: f32 = 257.0;

type Light = [f32; 3];

fn softened(line: &mut Vec<Light>, spare: &mut Vec<Light>, reach: usize) {
    let Some(last) = line.len().checked_sub(1) else { return };
    let share = 1.0 / (2 * reach + 1) as f32;
    for _ in 0..PASSES {
        let mut sum = [0.0_f32; 3];
        for at in 0..=2 * reach {
            let light = line[at.saturating_sub(reach).min(last)];
            sum.iter_mut().zip(light).for_each(|(sum, part)| *sum += part);
        }
        spare.clear();
        for at in 0..=last {
            spare.push(sum.map(|part| part * share));
            let (next, gone) = (line[(at + reach + 1).min(last)], line[at.saturating_sub(reach)]);
            sum.iter_mut().zip(next).zip(gone).for_each(|((sum, next), gone)| *sum += next - gone);
        }
        std::mem::swap(line, spare);
    }
}

fn chance(at: u32) -> i32 {
    let mut mixed = at.wrapping_mul(0x9e37_79b9);
    mixed = (mixed ^ (mixed >> 15)).wrapping_mul(0x2c1b_3c6d);
    mixed = (mixed ^ (mixed >> 12)).wrapping_mul(0x297a_2d39);
    ((mixed ^ (mixed >> 15)) % (2 * GRAIN as u32 + 1)) as i32 - GRAIN
}

impl Picture {
    #[must_use]
    pub fn misted(mut self, reach: usize, saturation: f32) -> Self {
        let (width, height) = (self.width as usize, self.height as usize);
        if width == 0 || height == 0 || self.bgra.len() != width * height * 4 {
            return self;
        }
        let pixels = self.bgra.as_chunks_mut::<4>().0;
        let mut turned = vec![[0_u16; 3]; width * height];
        let (mut line, mut spare) = (Vec::<Light>::new(), Vec::<Light>::new());
        for (y, row) in pixels.chunks_exact(width).enumerate() {
            line.clear();
            line.extend(row.iter().map(|[blue, green, red, _]| [*blue, *green, *red].map(f32::from)));
            softened(&mut line, &mut spare, reach);
            for (x, light) in line.iter().enumerate() {
                turned[x * height + y] = light.map(|part| (part * FINE).round() as u16);
            }
        }
        for (x, column) in turned.chunks_exact(height).enumerate() {
            line.clear();
            line.extend(column.iter().map(|light| light.map(|part| f32::from(part) / FINE)));
            softened(&mut line, &mut spare, reach);
            for (y, [blue, green, red]) in line.iter().enumerate() {
                let gray = red.mul_add(0.299, green.mul_add(0.587, blue * 0.114));
                let part = |value: f32| (gray + (value - gray) * saturation).round() as u8;
                pixels[y * width + x] = [part(*blue), part(*green), part(*red), u8::MAX];
            }
        }
        self
    }

    #[must_use]
    pub fn cropped(mut self, shapes: (f32, f32)) -> Self {
        let (width, height) = kept((self.width, self.height), shapes);
        if (width, height) == (self.width, self.height) {
            return self;
        }
        let (left, top) = ((self.width - width) as usize / 2, (self.height - height) as usize / 2);
        let (row, wide) = (self.width as usize * 4, width as usize * 4);
        for y in 0..height as usize {
            let from = (y + top) * row + left * 4;
            self.bgra.copy_within(from..from + wide, y * wide);
        }
        self.bgra.truncate(wide * height as usize);
        self.bgra.shrink_to_fit();
        Self { width, height, ..self }
    }

    #[must_use]
    pub fn enlarged(&self, longest: u32) -> Self {
        let made = Self::resized(&self.bgra, (self.width, self.height), longest);
        let most = f64::from(self.width.max(self.height).max(1));
        let whole = f64::from(self.whole) * f64::from(made.width.max(made.height)) / most;
        Self { whole: whole.round() as u32, ..made }
    }

    #[must_use]
    pub fn resized(from: &[u8], (wide, tall): (u32, u32), longest: u32) -> Self {
        let most = wide.max(tall);
        if wide < 2 || tall < 2 {
            return Self { width: wide, height: tall, whole: most, bgra: from.to_vec() };
        }
        let scale = longest as f32 / most as f32;
        let side = |side: u32| (side as f32 * scale).round().max(1.0) as u32;
        let (width, height) = (side(wide), side(tall));
        let mut bgra = Vec::with_capacity(width as usize * height as usize * 4);
        let place = |at: u32, count: u32, most: u32| {
            let at = at as f32 * (most - 1) as f32 / count.max(2) as f32;
            (at as usize, at.fract())
        };
        for y in 0..height {
            let (top, down) = place(y, height, tall);
            for x in 0..width {
                let (left, along) = place(x, width, wide);
                let grain = chance(y * width + x);
                for channel in 0..3 {
                    let at = |x: usize, y: usize| f32::from(from[(y * wide as usize + x) * 4 + channel]);
                    let above = at(left, top) + (at(left + 1, top) - at(left, top)) * along;
                    let below = at(left, top + 1) + (at(left + 1, top + 1) - at(left, top + 1)) * along;
                    bgra.push(((above + (below - above) * down) as i32 + grain).clamp(0, 255) as u8);
                }
                bgra.push(u8::MAX);
            }
        }
        Self { width, height, whole: width.max(height), bgra }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn halves() -> Picture {
        let bgra = (0..16 * 8).flat_map(|at| if at % 16 < 8 { [0, 0, 0, 255] } else { [200, 200, 200, 255] }).collect();
        Picture { width: 16, height: 8, whole: 16, bgra }
    }

    fn speckled(width: u32, height: u32) -> Picture {
        let part = |at: u32, step: u32| (at.wrapping_mul(step) >> 24) as u8;
        let bgra = (0..width * height).flat_map(|at| [part(at, 0x9e37_79b9), part(at, 0x2c1b_3c6d), part(at, 0x297a_2d39), 255]).collect();
        Picture { width, height, whole: width.max(height), bgra }
    }

    fn slowly_misted(from: &Picture, reach: isize, saturation: f32) -> Vec<u8> {
        let (width, height) = (from.width as isize, from.height as isize);
        let mut light: Vec<Light> = from.bgra.as_chunks::<4>().0.iter().map(|[blue, green, red, _]| [*blue, *green, *red].map(f32::from)).collect();
        for (across, down) in [(1, 0), (0, 1)].repeat(PASSES) {
            light = (0..width * height).map(|at| {
                let near = (-reach..=reach).map(|step| {
                    let (x, y) = ((at % width + step * across).clamp(0, width - 1), (at / width + step * down).clamp(0, height - 1));
                    light[(y * width + x) as usize]
                });
                near.fold([0.0; 3], |sum: Light, light| [0, 1, 2].map(|channel| sum[channel] + light[channel]))
                    .map(|sum| sum / (2 * reach + 1) as f32)
            }).collect();
        }
        light.into_iter().flat_map(|[blue, green, red]| {
            let gray = red.mul_add(0.299, green.mul_add(0.587, blue * 0.114));
            let part = |value: f32| (gray + (value - gray) * saturation).round() as u8;
            [part(blue), part(green), part(red), u8::MAX]
        }).collect()
    }

    #[test]
    fn mist_softens_an_edge_and_leaves_the_far_sides_alone() {
        let misted = halves().misted(1, 1.0);
        assert_eq!((misted.width, misted.height, misted.bgra.len()), (16, 8, 16 * 8 * 4));
        assert_eq!((misted.bgra[0], misted.bgra[15 * 4]), (0, 200));
        assert!((1..200).contains(&misted.bgra[8 * 4]));
    }

    #[test]
    fn mist_made_line_by_line_matches_the_plain_way() {
        for (width, height, reach, saturation) in [(24, 15, 1, 1.2), (15, 24, 6, 1.5), (9, 5, 12, 1.2)] {
            let from = speckled(width, height);
            let slow = slowly_misted(&from, reach, saturation);
            let quick = from.misted(reach as usize, saturation).bgra;
            assert_eq!(quick.len(), slow.len());
            assert!(quick.iter().zip(&slow).all(|(quick, slow)| quick.abs_diff(*slow) <= 1));
        }
    }

    #[test]
    fn a_larger_picture_is_dithered_so_soft_colors_show_no_bands() {
        let large = Picture { width: 4, height: 2, whole: 8, bgra: vec![100; 32] }.enlarged(40);
        assert_eq!((large.width, large.height, large.whole, large.bgra.len()), (40, 20, 80, 40 * 20 * 4));
        assert!(large.bgra.as_chunks::<4>().0.iter().any(|pixel| pixel[0] != 100));
    }

    #[test]
    fn only_what_no_shape_shows_is_cut_away_evenly() {
        assert_eq!(kept((2048, 2048), (2.0, 4.0)), (2048, 1024));
        assert_eq!(kept((5000, 1000), (2.0, 4.0)), (4000, 1000));
        assert_eq!(kept((3000, 1000), (2.0, 4.0)), (3000, 1000));
        assert_eq!(kept((101, 101), (2.0, 4.0)), (101, 51));
        assert_eq!(kept((101, 100), (2.0, 4.0)), (101, 52));
        assert_eq!(kept((0, 9), (2.0, 4.0)), (0, 9));
        assert_eq!(kept((9, 9), (0.0, f32::INFINITY)), (9, 9));
    }

    #[test]
    fn the_middle_is_kept_and_remembers_how_large_the_whole_was() {
        let numbered = |width: u32, height: u32| {
            let bgra = (0..width * height).flat_map(|at| [at as u8, 0, 0, 255]).collect();
            Picture { width, height, whole: width.max(height), bgra }
        };
        let blues = |picture: &Picture| picture.bgra.as_chunks::<4>().0.iter().map(|pixel| pixel[0]).collect::<Vec<_>>();
        let low = numbered(4, 6).cropped((2.0, 2.0));
        assert_eq!((low.width, low.height, low.whole, blues(&low)), (4, 2, 6, (8..16).collect()));
        let slim = numbered(6, 2).cropped((1.0, 1.0));
        assert_eq!((slim.width, slim.height, slim.whole, blues(&slim)), (2, 2, 6, vec![2, 3, 8, 9]));
    }

    #[test]
    fn a_picture_is_read_just_large_enough_to_cover_what_shows_it() {
        let fit = Fit::Cover { width: 1840, height: 600, shapes: (2.0, 4.0) };
        assert_eq!(fit.longest((6016, 6016)), 1840);
        assert_eq!(fit.longest((3000, 4000)), 2453);
        assert_eq!(fit.longest((8000, 1000)), 3680);
        assert_eq!(fit.longest((800, 600)), 800);
        assert_eq!(fit.longest((u32::MAX, u32::MAX)), 1840);
        assert_eq!(fit.kept((1840, 1840)), (1840, 920));
        assert_eq!((Fit::Longest(320).longest((6016, 6016)), Fit::Longest(320).kept((320, 320))), (320, (320, 320)));
    }
}
