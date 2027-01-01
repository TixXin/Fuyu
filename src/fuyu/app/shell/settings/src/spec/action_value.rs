use crate::store::ReadOwner;

use super::{
    Control, Entry, Field, Json, Kind, Lang, SettingsBlock, SharedString, Tone, Word,
    is_wanted, key, said, shown, text, visible_settings,
};

#[cfg(test)]
mod tests;

pub(super) fn source(owner: &Entry, entries: &[Entry], lang: Lang) -> SharedString {
    let name = said(&owner.title, lang);
    let locale = match lang { Lang::Zh => "zh", Lang::En => "en" };
    if entries.iter().any(|other| other.plugin != owner.plugin && other.title.get(locale) == name.as_ref()) {
        format!("{name} ({})", owner.plugin).into()
    } else { name }
}

pub(super) fn row(
    owner: &Entry, entries: &[Entry], block: &SettingsBlock, source: Option<&str>, lang: Lang,
) -> Option<Field> {
    if entries.iter().filter(|entry| entry.plugin == owner.plugin).count() != 1
        || owner.values.blocks.iter().filter(|item| item.id == block.id).count() != 1
    {
        return None;
    }
    let mut matches = owner.settings.iter().filter(|field| field.key == block.result_from);
    let field = matches.next()?;
    if owner.values.read_owner != ReadOwner::default() {
        let manifest = owner.values.read_owner.upgrade()?;
        if manifest.id != owner.plugin || manifest.version != owner.values.version
            || !manifest.settings_blocks.contains(block)
            || !manifest.settings.iter().any(|s| s.key == field.key && s.kind == field.kind
                && s.systems == field.systems && s.extra == field.extra)
        {
            return None;
        }
    }
    if matches.next().is_some() || !shown(field)
        || matches!(field.kind, Kind::Password | Kind::File | Kind::Folder | Kind::Unknown)
        || ["secret_id", "item_fields", "command"].iter().any(|key| field.extra.contains_key(*key))
        || !field.condition_problems(&owner.settings).is_empty()
        || !is_wanted(&visible_settings(owner), &field.key, &|s| owner.now(s).clone())
    {
        return None;
    }
    let value = owner.now(field);
    if !field.accepts(value) { return None; }
    let scalar = |value: &Json| match value {
        Json::String(s) => Some(s.clone()),
        Json::Number(n) => Some(n.to_string()),
        Json::Bool(on) => Some(if *on { Word::NoticeOn } else { Word::NoticeOff }.text(lang).to_owned()),
        _ => None,
    };
    let value = match value {
        Json::Array(items) => items.iter().map(scalar).collect::<Option<Vec<_>>>()?.join(" · "),
        value => scalar(value)?,
    };
    let current = text(lang, "当前值", "Current value");
    let setting = said(&field.title, lang);
    let action = said(block.title.as_ref()?, lang);
    let title = match source {
        Some(source) => format!("{current} · {source} · {setting}"),
        None => format!("{current} · {setting} · {action}"),
    };
    let value = if value.is_empty() { Word::PluginEditEmpty.shared(lang) } else { value.into() };
    let mut row = Field::new(key(&owner.plugin, &format!("result {}", block.id)), title,
        Control::Status { text: value, tone: Tone::Dim });
    if source.is_some() { row.help = action; }
    Some(row)
}
