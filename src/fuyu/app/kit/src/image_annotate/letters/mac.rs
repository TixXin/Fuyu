use core_foundation::{array::CFArray, attributed_string::CFMutableAttributedString, base::{CFRange, CFType, TCFType}, boolean::CFBoolean, dictionary::CFDictionary, number::CFNumber, set::CFSet, string::{CFString, CFStringRef}};
use core_graphics::{base::kCGImageAlphaNone, color_space::CGColorSpace, context::CGContext};
use core_text::{
    font::{self, CTFont},
    font_descriptor::{self, CTFontDescriptor, CTFontDescriptorCreateMatchingFontDescriptors, CTFontTraits, kCTFontCascadeListAttribute, kCTFontFamilyNameAttribute, kCTFontSlantTrait, kCTFontWeightTrait, kCTFontWidthTrait},
    line::CTLine,
    string_attributes::{kCTFontAttributeName, kCTForegroundColorFromContextAttributeName},
};

use super::{Letters, MAX_SIDE, Mask};

const CHINESE: &str = "PingFangSC-Semibold";
const SEMIBOLD: f64 = 0.3;

pub struct CoreText {
    chosen: Option<CTFontDescriptor>,
}

impl CoreText {
    pub fn new(family: &str) -> Self {
        Self { chosen: semibold(family).map(backed_by_chinese) }
    }

    fn face(&self, size: f64) -> Option<CTFont> {
        match &self.chosen {
            Some(chosen) => Some(font::new_from_descriptor(chosen, size)),
            None => [CHINESE, "Helvetica-Bold"].into_iter().find_map(|name| font::new_from_name(name, size).ok()),
        }
    }
}

fn measure(traits: &CTFontTraits, name: CFStringRef) -> f64 {
    let name = unsafe { CFString::wrap_under_get_rule(name) };
    traits.find(&name).and_then(|value| value.downcast::<CFNumber>()).and_then(|value| value.to_f64()).unwrap_or(0.0)
}

fn distance(face: &CTFontDescriptor) -> [f64; 3] {
    let traits = face.traits();
    let (slant, width, weight) = unsafe { (measure(&traits, kCTFontSlantTrait), measure(&traits, kCTFontWidthTrait), measure(&traits, kCTFontWeightTrait)) };
    [slant.abs(), width.abs(), (weight - SEMIBOLD).abs()]
}

fn semibold(family: &str) -> Option<CTFontDescriptor> {
    if family.is_empty() || family.starts_with('.') {
        return None;
    }
    let key = unsafe { CFString::wrap_under_get_rule(kCTFontFamilyNameAttribute) };
    let wanted = font_descriptor::new_from_attributes(&CFDictionary::from_CFType_pairs(&[(key.clone(), CFString::new(family).as_CFType())]));
    let must = CFSet::from_slice(&[key.as_CFType()]);
    let found: CFArray<CTFontDescriptor> = unsafe {
        let found = CTFontDescriptorCreateMatchingFontDescriptors(wanted.as_concrete_TypeRef(), must.as_concrete_TypeRef());
        if found.is_null() {
            return None;
        }
        CFArray::wrap_under_create_rule(found)
    };
    let same = |face: &CTFontDescriptor| face.family_name().to_lowercase() == family.to_lowercase();
    found.iter().filter(|face| same(face)).map(|face| face.clone()).min_by(|one, two| distance(one).partial_cmp(&distance(two)).unwrap_or(std::cmp::Ordering::Equal))
}

fn backed_by_chinese(face: CTFontDescriptor) -> CTFontDescriptor {
    let usual = font::cascade_list_for_languages(&font::new_from_descriptor(&face, 16.0), &CFArray::<CFString>::from_CFTypes(&[]));
    let mut list = vec![font_descriptor::new_from_postscript_name(&CFString::new(CHINESE))];
    list.extend(usual.iter().map(|one| one.clone()));
    let key = unsafe { CFString::wrap_under_get_rule(kCTFontCascadeListAttribute) };
    let attributes: CFDictionary<CFString, CFType> = CFDictionary::from_CFType_pairs(&[(key, CFArray::from_CFTypes(&list).as_CFType())]);
    let untyped = unsafe { CFDictionary::wrap_under_get_rule(attributes.as_concrete_TypeRef()) };
    face.create_copy_with_attributes(untyped).unwrap_or(face)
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
