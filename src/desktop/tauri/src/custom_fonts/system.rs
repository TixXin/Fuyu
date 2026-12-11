use std::collections::BTreeMap;

use fontdb::Language;
use serde::Serialize;

const MAX_FAMILY_CHARS: usize = 120;

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SystemFont {
    pub family: String,
    pub local_name: Option<String>,
}

pub(crate) fn usable_family(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('.')
        && name.chars().count() <= MAX_FAMILY_CHARS
        && !name
            .chars()
            .any(|c| c.is_control() || matches!(c, '"' | '\'' | '\\' | ';' | '{' | '}' | '<' | '>'))
}

fn is_chinese(language: Language) -> bool {
    matches!(
        language,
        Language::Chinese_PeoplesRepublicOfChina
            | Language::Chinese_Singapore
            | Language::Chinese_Taiwan
            | Language::Chinese_HongKongSAR
            | Language::Chinese_MacaoSAR
    )
}

pub(crate) fn system_font_families<'a>(faces: impl IntoIterator<Item = &'a [(String, Language)]>) -> Vec<SystemFont> {
    let mut found: BTreeMap<String, SystemFont> = BTreeMap::new();
    for names in faces {
        let Some((family, _)) = names.first() else { continue };
        let family = family.trim();
        if !usable_family(family) {
            continue;
        }
        let local = names
            .iter()
            .filter(|(_, language)| is_chinese(*language))
            .map(|(name, _)| name.trim())
            .find(|name| *name != family && usable_family(name))
            .map(str::to_string);
        let entry = found
            .entry(family.to_lowercase())
            .or_insert_with(|| SystemFont { family: family.to_string(), local_name: None });
        if entry.local_name.is_none() {
            entry.local_name = local;
        }
    }
    found.into_values().collect()
}

pub(crate) fn installed_font_families() -> Vec<SystemFont> {
    let mut db = fontdb::Database::new();
    db.load_system_fonts();
    system_font_families(db.faces().map(|face| face.families.as_slice()))
}
