use core_foundation::{attributed_string::CFMutableAttributedString, base::{CFRange, TCFType}, boolean::CFBoolean, string::CFString};
use core_graphics::{base::kCGImageAlphaNone, color_space::CGColorSpace, context::CGContext};
use core_text::{
    font::{self, CTFont},
    line::CTLine,
    string_attributes::{kCTFontAttributeName, kCTForegroundColorFromContextAttributeName},
};

use super::{Letters, MAX_SIDE, Mask};

pub struct CoreText {
    family: String,
}

impl CoreText {
    pub fn new(family: &str) -> Self {
        Self { family: family.to_owned() }
    }

    fn face(&self, size: f64) -> Option<CTFont> {
        ["PingFangSC-Semibold", self.family.as_str(), "Helvetica-Bold"].into_iter().find_map(|name| font::new_from_name(name, size).ok())
    }
}

impl Letters for CoreText {
    fn mask(&self, text: &str, size: f32) -> Option<Mask> {
        let face = self.face(f64::from(size.clamp(1.0, 1024.0)))?;
        let mut string = CFMutableAttributedString::new();
        string.replace_str(&CFString::new(text), CFRange::init(0, 0));
        let all = CFRange::init(0, string.char_len());
        unsafe {
            string.set_attribute(all, kCTFontAttributeName, &face);
            string.set_attribute(all, kCTForegroundColorFromContextAttributeName, &CFBoolean::true_value());
        }
        let line = CTLine::new_with_attributed_string(string.as_concrete_TypeRef());
        let bounds = line.get_typographic_bounds();
        let width = (bounds.width.min(f64::from(MAX_SIDE)).ceil() as usize + 4).max(1);
        let height = ((bounds.ascent + bounds.descent).min(f64::from(MAX_SIDE)).ceil() as usize + 2).max(1);
        let gray = CGColorSpace::create_device_gray();
        let mut context = CGContext::create_bitmap_context(None, width, height, 8, width, &gray, kCGImageAlphaNone);
        context.set_should_smooth_fonts(false);
        context.set_gray_fill_color(1.0, 1.0);
        context.set_text_position(2.0, bounds.descent + 1.0);
        line.draw(&context);
        let cover = context.data().get(..width * height)?.to_vec();
        Some(Mask { width: u32::try_from(width).ok()?, height: u32::try_from(height).ok()?, cover })
    }
}
