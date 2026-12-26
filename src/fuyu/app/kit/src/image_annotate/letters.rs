#[cfg(target_os = "macos")]
mod mac;
#[cfg(windows)]
mod win;

use std::rc::Rc;

pub(super) const MAX_SIDE: f32 = 8192.0;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Mask {
    pub width: u32,
    pub height: u32,
    pub cover: Vec<u8>,
}

impl Mask {
    pub fn inked(&self) -> Option<(i32, i32, i32, i32)> {
        let width = self.width.max(1) as usize;
        let inked = self.cover.iter().enumerate().filter(|(_, cover)| **cover > 16).map(|(at, _)| ((at % width) as i32, (at / width) as i32));
        inked.fold(None, |found, (x, y)| {
            let (left, top, right, bottom) = found.unwrap_or((x, y, x + 1, y + 1));
            Some((left.min(x), top.min(y), right.max(x + 1), bottom.max(y + 1)))
        })
    }
}

pub trait Letters {
    fn mask(&self, text: &str, size: f32) -> Option<Mask>;
}

pub fn system(family: &str) -> Rc<dyn Letters> {
    #[cfg(windows)]
    let made: Rc<dyn Letters> = Rc::new(win::DirectWrite::new(family));
    #[cfg(target_os = "macos")]
    let made: Rc<dyn Letters> = Rc::new(mac::CoreText::new(family));
    #[cfg(not(any(windows, target_os = "macos")))]
    let made: Rc<dyn Letters> = {
        let _ = family;
        Rc::new(Unlettered)
    };
    made
}

#[cfg(not(any(windows, target_os = "macos")))]
struct Unlettered;

#[cfg(not(any(windows, target_os = "macos")))]
impl Letters for Unlettered {
    fn mask(&self, _: &str, _: f32) -> Option<Mask> {
        None
    }
}
