use app_kit::{Lang, Look, Spec};

use crate::{Done, data::Case};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeKind {
    Dark,
    Light,
    HcDark,
    HcLight,
}

impl ThemeKind {
    pub const fn slug(self) -> &'static str {
        match self {
            Self::Dark => "dark",
            Self::Light => "light",
            Self::HcDark => "hc-dark",
            Self::HcLight => "hc-light",
        }
    }

    pub fn spec(self, lang: Lang, font_scale: f32) -> Spec {
        let (look, contrast) = match self {
            Self::Dark => (Look::Dark, false),
            Self::Light => (Look::Light, false),
            Self::HcDark => (Look::Dark, true),
            Self::HcLight => (Look::Light, true),
        };
        Spec {
            lang,
            look,
            contrast,
            font_scale,
            ..Spec::default()
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RoomPreset {
    Usual,
    Narrow,
    Small,
    Wide,
}

impl RoomPreset {
    pub const fn room(self) -> (f32, f32) {
        match self {
            Self::Usual => (760.0, 242.0),
            Self::Narrow => (440.0, 242.0),
            Self::Small => (440.0, 162.0),
            Self::Wide => (1240.0, 342.0),
        }
    }

    pub const fn panel(self) -> (f32, f32) {
        let (width, height) = self.room();
        (width + 40.0, height + 78.0)
    }

    pub const fn slug(self) -> &'static str {
        match self {
            Self::Usual => "760x242",
            Self::Narrow => "440x242",
            Self::Small => "440x162",
            Self::Wide => "1240x342",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FocusMode {
    None,
    ScrollBottomTabLast,
    ScrollBottomTabLastWelcome,
}

#[derive(Clone, Copy, Debug)]
pub struct Shot {
    pub group: &'static str,
    pub scene: &'static str,
    pub lang: Lang,
    pub theme: ThemeKind,
    pub room: RoomPreset,
    pub scale_pct: u16,
    pub case: Case,
    pub focus: FocusMode,
}

impl Shot {
    pub fn lang_slug(self) -> &'static str {
        match self.lang {
            Lang::Zh => "zh",
            Lang::En => "en",
        }
    }

    pub fn filename(self) -> String {
        format!(
            "{}-{}-{}-{}-{}.png",
            self.lang_slug(),
            self.theme.slug(),
            self.room.slug(),
            self.scale_pct,
            self.scene
        )
    }

    pub fn spec(self) -> Spec {
        self.theme.spec(self.lang, f32::from(self.scale_pct) / 100.0)
    }
}

use Case::*;
use FocusMode::*;
use Lang::{En, Zh};
use RoomPreset::*;
use ThemeKind::*;

pub const ALL: &[Shot] = &[
    Shot {
        group: "step",
        scene: "plugin-step",
        lang: Zh,
        theme: Dark,
        room: Usual,
        scale_pct: 100,
        case: PluginStep,
        focus: None,
    },
    Shot {
        group: "step",
        scene: "plugin-step-widgets",
        lang: En,
        theme: Light,
        room: Wide,
        scale_pct: 100,
        case: PluginStepWithWidgets,
        focus: None,
    },
    Shot {
        group: "hello",
        scene: "hello",
        lang: Zh,
        theme: Dark,
        room: Usual,
        scale_pct: 100,
        case: HelloNew,
        focus: None,
    },
    Shot {
        group: "hello",
        scene: "hello",
        lang: En,
        theme: Light,
        room: Usual,
        scale_pct: 100,
        case: HelloNew,
        focus: None,
    },
    Shot {
        group: "hello",
        scene: "hello-narrow",
        lang: Zh,
        theme: HcDark,
        room: Narrow,
        scale_pct: 125,
        case: HelloNew,
        focus: None,
    },
    Shot {
        group: "hello",
        scene: "hello-wide",
        lang: En,
        theme: HcLight,
        room: Wide,
        scale_pct: 100,
        case: HelloExisting,
        focus: None,
    },
    Shot {
        group: "tour",
        scene: "tour-closed",
        lang: Zh,
        theme: Dark,
        room: Usual,
        scale_pct: 100,
        case: TourClosed,
        focus: None,
    },
    Shot {
        group: "tour",
        scene: "tour-open",
        lang: En,
        theme: Light,
        room: Usual,
        scale_pct: 100,
        case: TourOpen,
        focus: None,
    },
    Shot {
        group: "choose",
        scene: "choose-picked",
        lang: Zh,
        theme: Dark,
        room: Usual,
        scale_pct: 100,
        case: ChoosePicked,
        focus: None,
    },
    Shot {
        group: "choose",
        scene: "choose-zero",
        lang: En,
        theme: Light,
        room: Usual,
        scale_pct: 100,
        case: ChooseZero,
        focus: None,
    },
    Shot {
        group: "choose",
        scene: "choose-none-left",
        lang: Zh,
        theme: Light,
        room: Narrow,
        scale_pct: 125,
        case: ChooseNoneLeft,
        focus: None,
    },
    Shot {
        group: "idle",
        scene: "empty-idle",
        lang: Zh,
        theme: Dark,
        room: Usual,
        scale_pct: 100,
        case: EmptyIdle,
        focus: None,
    },
    Shot {
        group: "idle",
        scene: "empty-idle",
        lang: En,
        theme: Dark,
        room: Usual,
        scale_pct: 100,
        case: EmptyIdle,
        focus: None,
    },
    Shot {
        group: "idle",
        scene: "inventory-loading",
        lang: Zh,
        theme: Dark,
        room: Usual,
        scale_pct: 100,
        case: InventoryLoading,
        focus: None,
    },
    Shot {
        group: "idle",
        scene: "inventory-disabled",
        lang: En,
        theme: Light,
        room: Usual,
        scale_pct: 100,
        case: InventoryDisabled,
        focus: None,
    },
    Shot {
        group: "idle",
        scene: "inventory-broken",
        lang: Zh,
        theme: HcDark,
        room: Usual,
        scale_pct: 100,
        case: InventoryBroken,
        focus: None,
    },
    Shot {
        group: "errors",
        scene: "storage-error",
        lang: En,
        theme: HcLight,
        room: Usual,
        scale_pct: 100,
        case: StorageError,
        focus: None,
    },
    Shot {
        group: "errors",
        scene: "safe-mode",
        lang: Zh,
        theme: Dark,
        room: Usual,
        scale_pct: 100,
        case: SafeMode,
        focus: None,
    },
    Shot {
        group: "errors",
        scene: "host-failed",
        lang: En,
        theme: Light,
        room: Usual,
        scale_pct: 100,
        case: HostFailed,
        focus: None,
    },
    Shot {
        group: "pending",
        scene: "pending-installing",
        lang: Zh,
        theme: Dark,
        room: Usual,
        scale_pct: 100,
        case: PendingInstalling,
        focus: None,
    },
    Shot {
        group: "pending",
        scene: "pending-offline",
        lang: En,
        theme: Light,
        room: Usual,
        scale_pct: 100,
        case: PendingOffline,
        focus: None,
    },
    Shot {
        group: "pending",
        scene: "pending-failed-details",
        lang: Zh,
        theme: HcDark,
        room: Narrow,
        scale_pct: 125,
        case: PendingFailedDetails,
        focus: None,
    },
    Shot {
        group: "pending",
        scene: "pending-missing",
        lang: En,
        theme: Dark,
        room: Usual,
        scale_pct: 100,
        case: PendingMissingDetails,
        focus: None,
    },
    Shot {
        group: "pending",
        scene: "pending-unavailable",
        lang: Zh,
        theme: Light,
        room: Usual,
        scale_pct: 100,
        case: PendingUnavailable,
        focus: None,
    },
    Shot {
        group: "widgets",
        scene: "changes-widgets",
        lang: Zh,
        theme: Dark,
        room: Usual,
        scale_pct: 100,
        case: ChangesWithWidgets,
        focus: None,
    },
    Shot {
        group: "widgets",
        scene: "pending-widgets",
        lang: En,
        theme: Light,
        room: Wide,
        scale_pct: 100,
        case: PendingWithWidgets,
        focus: None,
    },
    Shot {
        group: "small",
        scene: "hello-small-end",
        lang: Zh,
        theme: Dark,
        room: Small,
        scale_pct: 125,
        case: HelloNew,
        focus: ScrollBottomTabLast,
    },
    Shot {
        group: "small",
        scene: "choose-small-end",
        lang: En,
        theme: Light,
        room: Small,
        scale_pct: 125,
        case: ChoosePicked,
        focus: ScrollBottomTabLast,
    },
    Shot {
        group: "small",
        scene: "pending-small-end",
        lang: Zh,
        theme: HcDark,
        room: Small,
        scale_pct: 125,
        case: PendingFailedDetails,
        focus: ScrollBottomTabLast,
    },
    Shot {
        group: "small",
        scene: "pending-widgets-end",
        lang: En,
        theme: HcLight,
        room: Small,
        scale_pct: 100,
        case: PendingWithWidgetsSmall,
        focus: ScrollBottomTabLastWelcome,
    },
];

pub fn select(filters: &[String]) -> Done<(Vec<Shot>, bool)> {
    if filters.is_empty() {
        return Ok((ALL.to_vec(), true));
    }
    let mut matched = vec![false; filters.len()];
    let mut shots = Vec::new();
    let mut run_probes = false;
    for (index, word) in filters.iter().enumerate() {
        if word == "probe" || word == "all" {
            matched[index] = true;
            run_probes = true;
        }
    }
    for shot in ALL {
        let name = shot.filename();
        let stem = name.strip_suffix(".png").unwrap_or(&name);
        let mut pick = false;
        for (word, hit) in filters.iter().zip(&mut matched) {
            let clean = word.strip_suffix(".png").unwrap_or(word);
            if word == "all"
                || clean == stem
                || word == shot.scene
                || word == shot.group
                || word == shot.lang_slug()
                || word == shot.theme.slug()
            {
                *hit = true;
                pick = true;
            }
        }
        if pick {
            shots.push(*shot);
        }
    }
    if let Some(index) = matched.iter().position(|hit| !hit) {
        return Err(format!(
            "unknown filter {:?}; groups: all | probe | hello | tour | choose | idle | errors | pending | widgets | small | zh | en | dark | light | hc-dark | hc-light | <scene> | <filename>",
            filters[index]
        )
        .into());
    }
    Ok((shots, run_probes))
}
