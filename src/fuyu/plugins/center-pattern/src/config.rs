use serde::{Deserialize, Serialize};

use crate::mood::CenterMood;

pub const SIZE_MIN: u32 = 16;
pub const SIZE_MAX: u32 = 30;
pub const SIZE_DEFAULT: u32 = 24;
pub const DEFAULT_PET: &str = "xiaoba";
pub const JELLY_VIEW_WIDTH: u32 = 58;
pub const JELLY_VIEW_HEIGHT: u32 = 43;
pub const AGENT_ICON_PET_HEIGHT: u32 = 18;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Pattern {
    #[default]
    Eyes,
    Bird,
    Orb,
    Cat,
    Mark,
    Pet,
}

impl Pattern {
    pub const ALL: [Self; 6] = [
        Self::Eyes,
        Self::Bird,
        Self::Orb,
        Self::Cat,
        Self::Mark,
        Self::Pet,
    ];

    pub const fn id(self) -> &'static str {
        match self {
            Self::Eyes => "eyes",
            Self::Bird => "bird",
            Self::Orb => "orb",
            Self::Cat => "cat",
            Self::Mark => "mark",
            Self::Pet => "pet",
        }
    }

    pub const fn text_key(self) -> &'static str {
        match self {
            Self::Eyes => "pattern.eyes",
            Self::Bird => "pattern.bird",
            Self::Orb => "pattern.orb",
            Self::Cat => "pattern.cat",
            Self::Mark => "pattern.mark",
            Self::Pet => "pattern.pet",
        }
    }

    pub fn parse(raw: &str) -> Self {
        match raw.trim() {
            "eyes" => Self::Eyes,
            "bird" => Self::Bird,
            "orb" => Self::Orb,
            "cat" => Self::Cat,
            "mark" => Self::Mark,
            "pet" => Self::Pet,
            _ => Self::Eyes,
        }
    }

    pub fn try_parse(raw: &str) -> Option<Self> {
        match raw.trim() {
            "eyes" => Some(Self::Eyes),
            "bird" => Some(Self::Bird),
            "orb" => Some(Self::Orb),
            "cat" => Some(Self::Cat),
            "mark" => Some(Self::Mark),
            "pet" => Some(Self::Pet),
            _ => None,
        }
    }

    pub const fn asset(self, mood: CenterMood) -> &'static str {
        match self {
            Self::Eyes | Self::Pet => "assets/patterns/eyes.svg",
            Self::Bird => "assets/patterns/bird.svg",
            Self::Orb => "assets/patterns/orb.svg",
            Self::Cat => "assets/patterns/cat.svg",
            Self::Mark => match mood {
                CenterMood::Idle => "assets/patterns/mark-idle.svg",
                CenterMood::Running => "assets/patterns/mark-running.svg",
                CenterMood::Waiting => "assets/patterns/mark-waiting.svg",
                CenterMood::Failed => "assets/patterns/mark-failed.svg",
                CenterMood::Done => "assets/patterns/mark-done.svg",
                CenterMood::Sleep => "assets/patterns/mark-sleep.svg",
                CenterMood::Stale => "assets/patterns/mark-stale.svg",
                CenterMood::Compacting => "assets/patterns/mark-compacting.svg",
            },
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Choice {
    Builtin(Pattern),
    Pet(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    pub pattern: Pattern,
    pub pet: String,
    pub size: u32,
    pub night_doze: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            pattern: Pattern::Eyes,
            pet: DEFAULT_PET.to_owned(),
            size: SIZE_DEFAULT,
            night_doze: false,
        }
    }
}

impl Config {
    pub fn choice(&self) -> Choice {
        if self.pattern == Pattern::Pet {
            let trimmed = self.pet.trim();
            if trimmed.is_empty() {
                Choice::Builtin(Pattern::Eyes)
            } else {
                Choice::Pet(trimmed.to_owned())
            }
        } else {
            Choice::Builtin(self.pattern)
        }
    }
}

pub fn clamp_size(raw: f64) -> u32 {
    if !raw.is_finite() {
        return SIZE_DEFAULT;
    }
    raw.round().clamp(f64::from(SIZE_MIN), f64::from(SIZE_MAX)) as u32
}

pub fn clamp_size_u32(raw: u32) -> u32 {
    if raw == 0 {
        SIZE_DEFAULT
    } else {
        raw.clamp(SIZE_MIN, SIZE_MAX)
    }
}

pub const fn center_height(pattern: Pattern, size: u32) -> u32 {
    match pattern {
        Pattern::Pet => size + 4,
        _ => size,
    }
}

pub const fn pet_display_width(height: u32) -> u32 {
    (height * 192).div_ceil(208)
}

pub const fn mark_display_width(size: u32) -> u32 {
    (size * JELLY_VIEW_WIDTH).div_ceil(JELLY_VIEW_HEIGHT)
}

pub const fn center_width(pattern: Pattern, size: u32) -> u32 {
    match pattern {
        Pattern::Pet => pet_display_width(size + 4) + 4,
        Pattern::Mark => mark_display_width(size) + 2,
        _ => size * 2,
    }
}

pub const fn agent_icon_mark_extra_width(size: u32) -> i32 {
    mark_display_width(size) as i32 - 16
}
