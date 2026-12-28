use std::collections::BTreeMap;

use fuyu_api::{BlockKind, SettingKind, SettingsBlock};
use gpui::SharedString;
use serde_json::Value;

use crate::{Entry, spec};

impl Entry {
    pub fn plugin_views(&self) -> impl Iterator<Item = (SharedString, &SettingsBlock)> {
        self.values.blocks.iter()
            .filter(|block| matches!(block.kind, BlockKind::View | BlockKind::Preview))
            .map(|block| (spec::key(&self.plugin, &format!("{}{}", spec::BLOCK, block.id)), block))
    }

    pub fn preview_values(&self, block: &SettingsBlock, mut draft: BTreeMap<String, Value>) -> Option<BTreeMap<String, Value>> {
        if block.kind != BlockKind::Preview { return None; }
        draft.retain(|name, value| block.watch.contains(name) && self.settings.iter().any(|field| {
            field.key == *name && !matches!(field.kind, SettingKind::Password | SettingKind::File | SettingKind::Folder)
                && self.editable(field) && field.accepts(value)
        }));
        Some(draft)
    }
}

#[cfg(test)]
mod tests;
