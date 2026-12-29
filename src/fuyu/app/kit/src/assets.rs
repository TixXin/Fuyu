use std::borrow::Cow;

use gpui::{AssetSource, Result, SharedString};

const ICONS: &str = include_str!("../../assets/icons/lucide.tsv");
const APP_ICON: &[u8] = include_bytes!("../../assets/app-icon.png");
pub const APP_ICON_ASSET: &str = "brand/app-icon.png";
const OURS: [(&str, &str); 1] = [("two-corners", r#"<path d="M10 3.5h7.5a3 3 0 0 1 3 3V14"/><path d="M3.5 15v2.5a3 3 0 0 0 3 3H9"/>"#)];
const FOLDER: &str = "icons/";
const ENDING: &str = ".svg";

pub struct Assets;

pub fn has_icon(name: &str) -> bool {
    shapes(name).is_some()
}

pub fn icon_names() -> impl Iterator<Item = &'static str> {
    ICONS.lines().filter_map(|line| line.split('\t').next())
}

pub(crate) fn icon_path(name: &str) -> SharedString {
    format!("{FOLDER}{name}{ENDING}").into()
}

fn shapes(name: &str) -> Option<&'static str> {
    if let Some((_, shapes)) = OURS.iter().find(|(ours, _)| *ours == name) {
        return Some(shapes);
    }
    let bytes = ICONS.as_bytes();
    let (mut low, mut high) = (0, bytes.len());
    while low < high {
        let middle = low + (high - low) / 2;
        let start = bytes[..middle].iter().rposition(|byte| *byte == b'\n').map_or(0, |at| at + 1);
        let end = bytes[middle..].iter().position(|byte| *byte == b'\n').map_or(bytes.len(), |at| middle + at);
        let (found, shapes) = ICONS[start..end].split_once('\t')?;
        match found.cmp(name) {
            std::cmp::Ordering::Equal => return Some(shapes),
            std::cmp::Ordering::Less => low = end + 1,
            std::cmp::Ordering::Greater => high = start,
        }
    }
    None
}

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if path == APP_ICON_ASSET {
            return Ok(Some(Cow::Borrowed(APP_ICON)));
        }
        let shapes = path.strip_prefix(FOLDER).and_then(|path| path.strip_suffix(ENDING)).and_then(shapes);
        Ok(shapes.map(|shapes| {
            let svg = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">{shapes}</svg>"#);
            Cow::Owned(svg.into_bytes())
        }))
    }

    fn list(&self, _: &str) -> Result<Vec<SharedString>> {
        Ok(Vec::new())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_is_found_by_its_name() {
        let names: Vec<_> = icon_names().collect();
        assert!(names.len() > 1500, "{}", names.len());
        assert!(names.is_sorted());
        assert!(names.iter().all(|name| has_icon(name)));
        assert!(OURS.iter().all(|(name, _)| has_icon(name) && !names.contains(name)));
    }

    #[test]
    fn an_unknown_icon_is_not_found() {
        for name in ["", "0", "zzz", "not-an-icon", "alarm-clock\t"] {
            assert!(!has_icon(name), "{name:?}");
        }
        assert!(Assets.load("icons/not-an-icon.svg").unwrap().is_none());
        assert!(Assets.load("elsewhere/timer.svg").unwrap().is_none());
    }

    #[test]
    fn an_icon_is_a_whole_svg_file() {
        let svg = Assets.load(&icon_path("timer")).unwrap().unwrap();
        let text = std::str::from_utf8(&svg).unwrap();
        assert!(text.starts_with("<svg ") && text.ends_with("</svg>"));
    }
}
