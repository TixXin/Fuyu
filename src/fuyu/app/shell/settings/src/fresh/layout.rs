use std::collections::BTreeMap;

use app_kit::{Lang, icon::IconSource, side_shell::ShellStyle};
use gpui::SharedString;
use serde::Deserialize;

use super::pages::{ABOUT, INSIDE, PAGES};
use crate::Word;

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
struct Style {
    radius: Option<f32>,
    gap: Option<f32>,
    font_scale: Option<f32>,
    accent: Option<String>,
    ink: Option<String>,
    sidebar: Option<String>,
    sheet: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Layout {
    menu: Vec<String>,
    more: Vec<String>,
    #[serde(default)]
    labels: BTreeMap<String, [String; 2]>,
    #[serde(default)]
    icons: BTreeMap<String, String>,
    #[serde(default)]
    style: Style,
}

#[derive(Clone, Debug)]
pub struct SettingsLayout {
    pub(super) menu: Vec<String>,
    pub(super) more: Vec<String>,
    labels: BTreeMap<String, [String; 2]>,
    icons: BTreeMap<String, String>,
    pub(super) style: ShellStyle,
}

fn color(text: Option<String>) -> Result<Option<u32>, String> {
    text.map(|value| {
        value.strip_prefix('#')
            .filter(|digits| digits.len() == 6 && digits.bytes().all(|one| one.is_ascii_hexdigit()))
            .and_then(|digits| u32::from_str_radix(digits, 16).ok())
            .ok_or_else(|| format!("Expected #RRGGBB, got {value}"))
    }).transpose()
}

impl SettingsLayout {
    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        let Layout { menu, more, labels, icons, style } = serde_json::from_slice(bytes).map_err(|error| error.to_string())?;
        let mut ids: Vec<_> = menu.iter().chain(&more).map(String::as_str).collect();
        let mut expected: Vec<_> = PAGES.iter().map(|page| page.0).collect();
        ids.sort_unstable();
        expected.sort_unstable();
        if menu.is_empty() || ids != expected {
            return Err(format!("Use each page once in menu or more, with at least one in menu: {expected:?}"));
        }
        let known = |id: &String| expected.contains(&id.as_str()) || matches!(id.as_str(), "more" | "empty" | "settings") || id == ABOUT.0 || INSIDE.iter().any(|(_, inner)| inner.0 == id);
        if labels.iter().any(|(id, pair)| !known(id) || pair.iter().any(|text| text.trim().is_empty() || text.len() > 256)) {
            return Err("Expected a known id and two non-empty labels [zh, en]".into());
        }
        if icons.iter().any(|(id, icon)| !known(id) || matches!(id.as_str(), "empty" | "settings") || !app_kit::has_icon(icon)) {
            return Err("Expected a page id and a valid icon name".into());
        }
        for (name, value, range) in [
            ("fontScale", style.font_scale, 0.85..=1.25),
            ("gap", style.gap, 0.0..=20.0),
            ("radius", style.radius, 0.0..=32.0),
        ] {
            if value.is_some_and(|value| !range.contains(&value)) {
                return Err(format!("{name} must be in {range:?}"));
            }
        }
        let style = ShellStyle {
            radius: style.radius, gap: style.gap, font_scale: style.font_scale,
            accent: color(style.accent)?, ink: color(style.ink)?,
            sidebar: color(style.sidebar)?, sheet: color(style.sheet)?,
        };
        Ok(Self { menu, more, labels, icons, style })
    }

    pub(super) fn label(&self, id: &str, fallback: Word, lang: Lang) -> SharedString {
        self.labels.get(id).map_or_else(|| fallback.shared(lang), |pair| pair[usize::from(lang == Lang::En)].clone().into())
    }

    pub(super) fn icon(&self, id: &str, fallback: &'static str) -> IconSource {
        self.icons.get(id).map_or_else(|| fallback.into(), |name| IconSource::Name(name.clone().into()))
    }
}

impl Default for SettingsLayout {
    fn default() -> Self {
        Self::parse(include_bytes!("../../live.json")).unwrap_or_else(|_| Self {
            menu: PAGES.iter().map(|page| page.0.to_owned()).collect(),
            more: Vec::new(),
            labels: BTreeMap::new(),
            icons: BTreeMap::new(),
            style: ShellStyle::default(),
        })
    }
}
