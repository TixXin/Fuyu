use serde::{de, Deserialize, Deserializer, Serialize};

pub(super) const CLASSIC_LAYOUT_ID: &str = "classic";
pub(super) const ISLAND_LAYOUT_ID: &str = "island";
pub(super) const MAX_LAYOUT_ID_LEN: usize = 64;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(transparent)]
pub struct SettingsLayout(String);

impl Default for SettingsLayout {
    fn default() -> Self {
        Self::classic()
    }
}

impl SettingsLayout {
    pub fn classic() -> Self {
        Self(CLASSIC_LAYOUT_ID.to_string())
    }

    #[cfg(test)]
    pub fn island() -> Self {
        Self(ISLAND_LAYOUT_ID.to_string())
    }

    pub fn parse(raw: &str) -> Option<Self> {
        if !is_valid_layout_id(raw) {
            return None;
        }
        Some(Self(raw.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl<'de> Deserialize<'de> for SettingsLayout {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        Self::parse(&raw).ok_or_else(|| de::Error::custom("invalid settings layout id"))
    }
}

pub(super) fn is_valid_layout_id(raw: &str) -> bool {
    if raw == CLASSIC_LAYOUT_ID || raw == ISLAND_LAYOUT_ID {
        return true;
    }
    if raw.is_empty() || raw.len() > MAX_LAYOUT_ID_LEN || raw.contains("..") {
        return false;
    }
    let Some((owner, local)) = raw.split_once(':') else {
        return false;
    };
    if owner.is_empty() || local.is_empty() || local.contains(':') {
        return false;
    }
    let valid_owner_first = owner
        .bytes()
        .next()
        .is_some_and(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'@');
    let valid_owner = valid_owner_first
        && owner.bytes().all(|byte| {
            byte.is_ascii_lowercase()
                || byte.is_ascii_digit()
                || matches!(byte, b'.' | b'_' | b'-' | b'/' | b'@')
        });
    let valid_local_first = local
        .bytes()
        .next()
        .is_some_and(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit());
    let valid_local = valid_local_first
        && local.bytes().all(|byte| {
            byte.is_ascii_lowercase()
                || byte.is_ascii_digit()
                || matches!(byte, b'.' | b'_' | b'-')
        });
    valid_owner && valid_local
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Size {
    pub width: f64,
    pub height: f64,
}

impl Size {
    pub(super) fn is_valid(self) -> bool {
        self.width.is_finite() && self.height.is_finite() && self.width > 0.0 && self.height > 0.0
    }

    pub(super) fn approx_eq(self, other: Self) -> bool {
        (self.width - other.width).abs() <= 2.0 && (self.height - other.height).abs() <= 2.0
    }
}

pub(super) const SCREEN_MARGIN: f64 = 48.0;
pub(super) const DEFAULT_MIN_WIDTH: f64 = 680.0;
pub(super) const DEFAULT_MIN_HEIGHT: f64 = 420.0;

pub(super) const ISLAND_WANTED: Size = Size {
    width: 1120.0,
    height: 760.0,
};

pub(super) const CLASSIC_WANTED: Size = Size {
    width: 980.0,
    height: 720.0,
};

const LEGACY_ISLAND_WANTED: Size = Size {
    width: 1255.0,
    height: 1193.0,
};

const LEGACY_CLASSIC_WANTED: Size = Size {
    width: 1080.0,
    height: 860.0,
};

pub(super) fn wanted_for(layout: &SettingsLayout, default_size: Option<Size>) -> Size {
    if let Some(size) = default_size.filter(|size| size.is_valid()) {
        return size;
    }
    match layout.as_str() {
        ISLAND_LAYOUT_ID => ISLAND_WANTED,
        _ => CLASSIC_WANTED,
    }
}

pub(super) fn is_legacy_default(size: Size) -> bool {
    size.approx_eq(LEGACY_ISLAND_WANTED) || size.approx_eq(LEGACY_CLASSIC_WANTED)
}

pub(super) fn fit(wanted: Size, min: Size, screen: Size) -> Size {
    let axis =
        |wanted: f64, min: f64, usable: f64| wanted.min(usable - SCREEN_MARGIN * 2.0).max(min);
    Size {
        width: axis(wanted.width, min.width, screen.width),
        height: axis(wanted.height, min.height, screen.height),
    }
}

pub(super) fn clamp_saved(saved: Size, min: Size, screen: Size) -> Size {
    let axis = |saved: f64, min: f64, usable: f64| saved.min(usable).max(min);
    Size {
        width: axis(saved.width, min.width, screen.width),
        height: axis(saved.height, min.height, screen.height),
    }
}
