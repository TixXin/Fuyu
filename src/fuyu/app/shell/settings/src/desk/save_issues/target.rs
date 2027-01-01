use app_kernel::is_plugin_id;
use app_shell_core::settings::Language;
use fuyu_api::{PluginRuntime, Setting, SettingKind};

use super::NoticeChange;
use crate::{Entry, Offer};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LookField(&'static str);

impl LookField {
    pub fn key(self) -> &'static str {
        self.0
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PluginLocation {
    plugin: Option<Box<str>>,
    runtime: PluginRuntime,
    field: Option<Box<str>>,
}

pub(super) fn ordinary<'a>(settings: &'a [Setting], key: &str) -> Option<(usize, &'a Setting)> {
    let mut declared = settings.iter().enumerate().filter(|(_, field)| field.key == key);
    let (index, field) = declared.next()?;
    if declared.next().is_some()
        || matches!(field.kind, SettingKind::Password | SettingKind::Unknown)
        || field.extra.contains_key("secret_id") || field.extra.contains_key("item_fields")
        || field.details().is_err()
    {
        return None;
    }
    Some((index, field))
}

impl PluginLocation {
    fn new(plugin: &str, runtime: PluginRuntime, field: Option<&str>) -> Self {
        let plugin = is_plugin_id(plugin).then(|| Box::<str>::from(plugin));
        let field = field.filter(|key| {
            plugin.is_some()
                && key.len() <= 64
                && key.starts_with(|c: char| c.is_ascii_alphanumeric())
                && key.bytes().all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
        }).map(Box::<str>::from);
        Self { plugin, runtime, field }
    }

    pub(super) fn setting<'a>(entry: &'a Entry, key: &str, runtime: PluginRuntime) -> Option<(Self, &'a Setting)> {
        if entry.values.failed {
            return None;
        }
        let (_, field) = ordinary(&entry.settings, key)?;
        let location = Self::new(&entry.plugin, runtime, Some(&field.key));
        location.field()?;
        Some((location, field))
    }

    pub fn plugin(&self) -> Option<&str> {
        self.plugin.as_deref()
    }

    pub fn runtime(&self) -> PluginRuntime {
        self.runtime
    }

    pub fn field(&self) -> Option<&str> {
        self.field.as_deref()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SaveTarget {
    Language { original: Language, proposed: Language },
    IslandShown { original: bool, proposed: bool },
    AtLogin,
    Look(LookField),
    BarItems,
    NoticePaused,
    NoticeMode,
    NoticeSeconds,
    NoticeSource(PluginLocation),
    PluginSwitch(PluginLocation),
    PluginSetting(PluginLocation),
    Ground,
    Sidebar,
    Sizes,
    WheelSwitch,
    WheelModifier,
    Turn(super::TurnChange),
    Dock(super::dock::DockChange),
    Gesture(super::gesture::GestureChange),
}

impl SaveTarget {
    pub fn look(key: &str) -> Option<Self> {
        const FIELDS: [&str; 12] = [
            "look/shade",
            "look/accent_from_system",
            "look/accent",
            "look/base",
            "look/ink",
            "look/font",
            "look/font_scale",
            "look/opacity",
            "look/island_opacity",
            "look/idle_dim",
            "look/idle_dim_seconds",
            "look/idle_dim_opacity",
        ];
        FIELDS.into_iter().find(|name| *name == key).map(|name| Self::Look(LookField(name)))
    }

    pub fn plugin_switch(plugin: &str, runtime: PluginRuntime) -> Self {
        Self::PluginSwitch(PluginLocation::new(plugin, runtime, None))
    }

    pub fn plugin_setting(entry: &Entry, key: &str, runtime: PluginRuntime) -> Self {
        let location = PluginLocation::setting(entry, key, runtime)
            .map(|(location, _)| location)
            .unwrap_or_else(|| PluginLocation::new(&entry.plugin, runtime, None));
        Self::PluginSetting(location)
    }

    pub(super) fn notice(change: NoticeChange) -> Self {
        match change {
            NoticeChange::Paused { .. } => Self::NoticePaused,
            NoticeChange::Mode { .. } => Self::NoticeMode,
            NoticeChange::Seconds { .. } => Self::NoticeSeconds,
        }
    }

    pub fn notice_source(offer: &Offer, runtime: PluginRuntime) -> Self {
        let (plugin, field) = offer.key.split_once('#').unwrap_or_default();
        Self::NoticeSource(PluginLocation::new(plugin, runtime, Some(field)))
    }

    pub(super) fn same_field(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Turn(a), Self::Turn(b)) => a.field == b.field,
            (Self::Dock(a), Self::Dock(b)) => a.same_page(b),
            (Self::Gesture(a), Self::Gesture(b)) => a.field == b.field,
            (Self::Language { .. }, Self::Language { .. })
            | (Self::IslandShown { .. }, Self::IslandShown { .. }) => true,
            (Self::PluginSwitch(_) | Self::PluginSetting(_) | Self::NoticeSource(_), _) => false,
            _ => self == other,
        }
    }
}
