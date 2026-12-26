use app_system_base::{Error, Result};
use fuyu_system_image::{
    Source,
    image::{Direction, MAX_STITCHED, Stitch},
};
use image::{RgbaImage, imageops};

use super::scroll::{Scroller, Step};
use crate::load::check_size;

pub(crate) type Load<'a> = dyn FnMut(&Source) -> Result<RgbaImage> + 'a;

pub(crate) fn stitch(first: RgbaImage, wanted: &Stitch, load: &mut Load<'_>) -> Result<RgbaImage> {
    if wanted.with.len() > MAX_STITCHED {
        return Err(Error::invalid(format!(
            "one stitch adds at most {MAX_STITCHED} pictures"
        )));
    }
    if wanted.overlap {
        scrolled(first, wanted, load)
    } else {
        joined(first, wanted, load)
    }
}

fn joined(first: RgbaImage, wanted: &Stitch, load: &mut Load<'_>) -> Result<RgbaImage> {
    let down = wanted.direction == Direction::Down;
    let mut size = (u64::from(first.width()), u64::from(first.height()));
    let mut pictures = vec![first];
    for source in &wanted.with {
        let next = load(source)?;
        let (width, height) = (u64::from(next.width()), u64::from(next.height()));
        size = if down {
            (size.0.max(width), size.1 + height)
        } else {
            (size.0 + width, size.1.max(height))
        };
        check_size(size.0, size.1)?;
        pictures.push(next);
    }
    if pictures.len() == 1 {
        return Ok(pictures.remove(0));
    }
    let mut out = RgbaImage::new(size.0 as u32, size.1 as u32);
    let mut at = 0i64;
    for picture in pictures {
        let (x, y) = if down { (0, at) } else { (at, 0) };
        imageops::replace(&mut out, &picture, x, y);
        at += i64::from(if down {
            picture.height()
        } else {
            picture.width()
        });
    }
    Ok(out)
}

fn scrolled(first: RgbaImage, wanted: &Stitch, load: &mut Load<'_>) -> Result<RgbaImage> {
    let sideways = wanted.direction == Direction::Right;
    let lie = |picture: RgbaImage| {
        if sideways {
            transpose(&picture)
        } else {
            picture
        }
    };
    let first = lie(first);
    let (width, height) = first.dimensions();
    let mut scroller = Scroller::new(width, height, first.into_raw());
    for (index, source) in wanted.with.iter().enumerate() {
        let next = lie(load(source)?);
        if next.dimensions() != (width, height) {
            return Err(Error::invalid(
                "views of a scrolled thing are all the same size",
            ));
        }
        if scroller.push(next.into_raw()) == Step::Lost {
            return Err(Error::not_found(format!(
                "view {} does not follow on from the one before",
                index + 2
            )));
        }
        check_size(width.into(), scroller.height().into())?;
    }
    let (height, pixels) = scroller.finish();
    let out = RgbaImage::from_raw(width, height, pixels)
        .ok_or_else(|| Error::failed("the stitched picture came out the wrong size"))?;
    Ok(lie(out))
}

fn transpose(picture: &RgbaImage) -> RgbaImage {
    RgbaImage::from_fn(picture.height(), picture.width(), |x, y| {
        *picture.get_pixel(y, x)
    })
}
