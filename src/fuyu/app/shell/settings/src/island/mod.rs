mod apps;
mod bar;
mod corners;
mod keys;
pub(crate) mod motion;
mod opening;
mod panel;
mod peek;
mod tuck;

use app_kit::form::Value;
use app_shell_core::settings::IslandSettings;

use crate::{
    Facts,
    row::{PREFIX, Part},
};

pub const OPENING: &[Part] = opening::PARTS;
pub const MOTION: &[Part] = motion::PARTS;
pub const TUCK: &[Part] = tuck::PARTS;
pub const YIELDING: &[Part] = apps::PARTS;
pub const BAR: &[Part] = bar::PARTS;
pub const PANEL: &[Part] = panel::PARTS;
pub const CORNERS: &[Part] = panel::CORNERS;
pub const KEYS: &[Part] = keys::PARTS;
pub const GLANCE: &[Part] = peek::SIZE;
pub(crate) use peek::ARRANGE as ARRANGE_GLANCE;

pub use bar::{is_on_island, turned as turned_item};
pub use panel::{is_page_on, turned_page};

const ALL: [&[Part]; 10] = [
    OPENING,
    MOTION,
    TUCK,
    YIELDING,
    BAR,
    PANEL,
    GLANCE,
    CORNERS,
    KEYS,
    crate::wings::PLACES,
];

pub fn store(settings: &mut IslandSettings, facts: &Facts, key: &str, value: &Value) -> bool {
    let Some(path) = key.strip_prefix(PREFIX) else {
        return false;
    };
    ALL.iter()
        .flat_map(|parts| parts.iter())
        .any(|part| part.store(settings, facts, path, value))
}
