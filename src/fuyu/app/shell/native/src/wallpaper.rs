use std::path::{Path, PathBuf};

use crate::system;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

pub fn file() -> Option<PathBuf> {
    system::wallpaper_file()
}

pub fn frame(file: &Path) -> usize {
    system::wallpaper_frame(file)
}

pub fn read(file: &Path, longest: u32) -> Option<Picture> {
    system::wallpaper_picture(file, longest)
}

const GRAIN: i32 = 1;

fn swept(from: &[f32], width: usize, height: usize, reach: usize) -> Vec<f32> {
    let mut to = vec![0.0; from.len()];
    let share = 1.0 / (2 * reach + 1) as f32;
    for y in 0..height {
        for channel in 0..3 {
            let at = |x: isize| from[(y * width + x.clamp(0, width as isize - 1) as usize) * 3 + channel];
            let reach = reach as isize;
            let mut sum: f32 = (-reach..=reach).map(at).sum();
            for x in 0..width as isize {
                to[(x as usize * height + y) * 3 + channel] = sum * share;
                sum += at(x + reach + 1) - at(x - reach);
            }
        }
    }
    to
}

fn chance(at: u32) -> i32 {
    let mut mixed = at.wrapping_mul(0x9e37_79b9);
    mixed = (mixed ^ (mixed >> 15)).wrapping_mul(0x2c1b_3c6d);
    mixed = (mixed ^ (mixed >> 12)).wrapping_mul(0x297a_2d39);
    ((mixed ^ (mixed >> 15)) % (2 * GRAIN as u32 + 1)) as i32 - GRAIN
}

impl Picture {
    #[must_use]
    pub fn misted(&self, reach: usize, saturation: f32) -> Self {
        let (width, height) = (self.width as usize, self.height as usize);
        let mut light: Vec<f32> = self.bgra.as_chunks::<4>().0.iter().flat_map(|[blue, green, red, _]| [blue, green, red]).map(|part| f32::from(*part)).collect();
        if width == 0 || height == 0 || light.len() != width * height * 3 {
            return self.clone();
        }
        for _ in 0..3 {
            light = swept(&swept(&light, width, height, reach), height, width, reach);
        }
        let bgra = light.as_chunks::<3>().0.iter().flat_map(|[blue, green, red]| {
            let gray = red.mul_add(0.299, green.mul_add(0.587, blue * 0.114));
            let part = |value: f32| (gray + (value - gray) * saturation).round() as u8;
            [part(*blue), part(*green), part(*red), u8::MAX]
        }).collect();
        Self { width: self.width, height: self.height, bgra }
    }

    #[must_use]
    pub fn enlarged(&self, longest: u32) -> Self {
        let most = self.width.max(self.height);
        if most == 0 || self.width < 2 || self.height < 2 {
            return self.clone();
        }
        let scale = longest as f32 / most as f32;
        let (width, height) = ((self.width as f32 * scale) as u32, (self.height as f32 * scale) as u32);
        let mut bgra = Vec::with_capacity(width as usize * height as usize * 4);
        let place = |at: u32, count: u32, most: u32| {
            let at = at as f32 * (most - 1) as f32 / count.max(2) as f32;
            (at as usize, at.fract())
        };
        for y in 0..height {
            let (top, down) = place(y, height, self.height);
            for x in 0..width {
                let (left, along) = place(x, width, self.width);
                let grain = chance(y * width + x);
                for channel in 0..3 {
                    let at = |x: usize, y: usize| f32::from(self.bgra[(y * self.width as usize + x) * 4 + channel]);
                    let above = at(left, top) + (at(left + 1, top) - at(left, top)) * along;
                    let below = at(left, top + 1) + (at(left + 1, top + 1) - at(left, top + 1)) * along;
                    bgra.push(((above + (below - above) * down) as i32 + grain).clamp(0, 255) as u8);
                }
                bgra.push(u8::MAX);
            }
        }
        Self { width, height, bgra }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn halves() -> Picture {
        let bgra = (0..16 * 8).flat_map(|at| if at % 16 < 8 { [0, 0, 0, 255] } else { [200, 200, 200, 255] }).collect();
        Picture { width: 16, height: 8, bgra }
    }

    #[test]
    fn mist_softens_an_edge_and_leaves_the_far_sides_alone() {
        let misted = halves().misted(1, 1.0);
        assert_eq!((misted.width, misted.height, misted.bgra.len()), (16, 8, 16 * 8 * 4));
        assert_eq!((misted.bgra[0], misted.bgra[15 * 4]), (0, 200));
        assert!((1..200).contains(&misted.bgra[8 * 4]));
    }

    #[test]
    fn a_larger_picture_is_dithered_so_soft_colors_show_no_bands() {
        let large = Picture { width: 4, height: 2, bgra: vec![100; 32] }.enlarged(40);
        assert_eq!((large.width, large.height, large.bgra.len()), (40, 20, 40 * 20 * 4));
        assert!(large.bgra.as_chunks::<4>().0.iter().any(|pixel| pixel[0] != 100));
    }
}
