use core_foundation::{base::{CFType, TCFType}, dictionary::CFDictionary, string::CFString};
use core_text::{font, font_descriptor::{self, kCTFontFamilyNameAttribute}};

const MEASURED_BY: u16 = b'm' as u16;

fn has_latin_letters(family: &str) -> bool {
    let key = unsafe { CFString::wrap_under_get_rule(kCTFontFamilyNameAttribute) };
    let wanted: CFDictionary<CFString, CFType> = CFDictionary::from_CFType_pairs(&[(key, CFString::new(family).as_CFType())]);
    let face = font::new_from_descriptor(&font_descriptor::new_from_attributes(&wanted), 12.0);
    let mut glyph = 0;
    unsafe { face.get_glyphs_for_characters(&MEASURED_BY, &mut glyph, 1) }
}

pub fn with_latin_letters(mut families: Vec<String>) -> Vec<String> {
    families.retain(|family| has_latin_letters(family));
    families
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_family_without_latin_letters_is_left_out() {
        let families = ["Helvetica", "Zapf Dingbats", "PingFang SC", "Apple Braille", "Menlo"].map(str::to_owned).to_vec();
        assert_eq!(with_latin_letters(families), ["Helvetica", "PingFang SC", "Menlo"]);
    }
}
