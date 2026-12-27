use app_kit::{Lang, Look, Spec};

use crate::{Done, fake::Dataset};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    ZhDark,
    EnLight,
    ZhDark125,
    EnLight125,
    ZhStrongDark,
    EnStrongLight,
}

impl Style {
    pub fn name(self) -> &'static str {
        match self {
            Self::ZhDark => "zh-dark",
            Self::EnLight => "en-light",
            Self::ZhDark125 => "zh-dark-125",
            Self::EnLight125 => "en-light-125",
            Self::ZhStrongDark => "zh-strong-dark",
            Self::EnStrongLight => "en-strong-light",
        }
    }

    pub fn spec(self) -> Spec {
        match self {
            Self::ZhDark => Spec {
                lang: Lang::Zh,
                look: Look::Dark,
                font_scale: 1.0,
                contrast: false,
                ..Spec::default()
            },
            Self::EnLight => Spec {
                lang: Lang::En,
                look: Look::Light,
                font_scale: 1.0,
                contrast: false,
                ..Spec::default()
            },
            Self::ZhDark125 => Spec {
                lang: Lang::Zh,
                look: Look::Dark,
                font_scale: 1.25,
                contrast: false,
                ..Spec::default()
            },
            Self::EnLight125 => Spec {
                lang: Lang::En,
                look: Look::Light,
                font_scale: 1.25,
                contrast: false,
                ..Spec::default()
            },
            Self::ZhStrongDark => Spec {
                lang: Lang::Zh,
                look: Look::Dark,
                font_scale: 1.0,
                contrast: true,
                ..Spec::default()
            },
            Self::EnStrongLight => Spec {
                lang: Lang::En,
                look: Look::Light,
                font_scale: 1.0,
                contrast: true,
                ..Spec::default()
            },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flow {
    AsyncPair {
        save_empty: bool,
        save_loaded: bool,
    },
    OpenMore {
        scroll_bottom: bool,
        save_empty: bool,
        save_loaded: bool,
        save_more: bool,
        save_esc: bool,
    },
    BothMoreButtons,
    NarrowSwitchRestore {
        save_narrow_p2: bool,
        save_restore_p1: bool,
    },
}

#[derive(Clone, Copy, Debug)]
pub struct Case {
    pub id: &'static str,
    pub style: Style,
    pub width: f64,
    pub height: f64,
    pub notch: bool,
    pub pages: usize,
    pub dataset: Dataset,
    pub flow: Flow,
    pub compare_group: Option<&'static str>,
}

impl Case {
    pub fn form_tag(&self) -> String {
        if self.notch {
            format!("notch{}", self.width as u32)
        } else {
            format!("{}x{}", self.width as u32, self.height as u32)
        }
    }

    pub fn filename(&self, stage: &str) -> String {
        format!(
            "{}-{}-{}-{stage}.png",
            self.style.name(),
            self.form_tag(),
            self.id
        )
    }
}

pub const CASES: &[Case] = &[
    Case {
        id: "icons4",
        style: Style::ZhDark,
        width: 480.0,
        height: 240.0,
        notch: false,
        pages: 2,
        dataset: Dataset::Icons4,
        flow: Flow::AsyncPair {
            save_empty: false,
            save_loaded: true,
        },
        compare_group: Some("zh-dark-480x240"),
    },
    Case {
        id: "wide350",
        style: Style::ZhDark,
        width: 480.0,
        height: 240.0,
        notch: false,
        pages: 2,
        dataset: Dataset::Wide350,
        flow: Flow::AsyncPair {
            save_empty: true,
            save_loaded: true,
        },
        compare_group: Some("zh-dark-480x240"),
    },
    Case {
        id: "four80",
        style: Style::ZhDark,
        width: 480.0,
        height: 240.0,
        notch: false,
        pages: 16,
        dataset: Dataset::Four80More,
        flow: Flow::OpenMore {
            scroll_bottom: false,
            save_empty: false,
            save_loaded: true,
            save_more: true,
            save_esc: false,
        },
        compare_group: Some("zh-dark-480x240"),
    },
    Case {
        id: "mixed12",
        style: Style::ZhDark,
        width: 480.0,
        height: 240.0,
        notch: false,
        pages: 16,
        dataset: Dataset::Mixed12,
        flow: Flow::OpenMore {
            scroll_bottom: true,
            save_empty: false,
            save_loaded: true,
            save_more: true,
            save_esc: true,
        },
        compare_group: Some("zh-dark-480x240"),
    },
    Case {
        id: "late-tail",
        style: Style::ZhDark,
        width: 480.0,
        height: 240.0,
        notch: false,
        pages: 2,
        dataset: Dataset::LateTail,
        flow: Flow::OpenMore {
            scroll_bottom: false,
            save_empty: true,
            save_loaded: true,
            save_more: false,
            save_esc: false,
        },
        compare_group: Some("zh-dark-480x240"),
    },
    Case {
        id: "resize-cycle",
        style: Style::ZhDark,
        width: 800.0,
        height: 320.0,
        notch: false,
        pages: 16,
        dataset: Dataset::Mixed12,
        flow: Flow::NarrowSwitchRestore {
            save_narrow_p2: true,
            save_restore_p1: true,
        },
        compare_group: Some("zh-dark-480x240"),
    },
    Case {
        id: "wide350",
        style: Style::ZhDark,
        width: 800.0,
        height: 320.0,
        notch: false,
        pages: 2,
        dataset: Dataset::Wide350,
        flow: Flow::AsyncPair {
            save_empty: false,
            save_loaded: true,
        },
        compare_group: None,
    },
    Case {
        id: "four80",
        style: Style::ZhDark,
        width: 800.0,
        height: 320.0,
        notch: false,
        pages: 16,
        dataset: Dataset::Four80More,
        flow: Flow::AsyncPair {
            save_empty: false,
            save_loaded: true,
        },
        compare_group: None,
    },
    Case {
        id: "mixed12-both-more",
        style: Style::ZhDark,
        width: 800.0,
        height: 320.0,
        notch: false,
        pages: 24,
        dataset: Dataset::Mixed12,
        flow: Flow::BothMoreButtons,
        compare_group: None,
    },
    Case {
        id: "icons4",
        style: Style::EnLight,
        width: 480.0,
        height: 240.0,
        notch: false,
        pages: 2,
        dataset: Dataset::Icons4,
        flow: Flow::AsyncPair {
            save_empty: false,
            save_loaded: false,
        },
        compare_group: Some("en-light-480x240"),
    },
    Case {
        id: "wide350",
        style: Style::EnLight,
        width: 480.0,
        height: 240.0,
        notch: false,
        pages: 2,
        dataset: Dataset::Wide350,
        flow: Flow::AsyncPair {
            save_empty: false,
            save_loaded: true,
        },
        compare_group: Some("en-light-480x240"),
    },
    Case {
        id: "four80",
        style: Style::EnLight,
        width: 480.0,
        height: 240.0,
        notch: false,
        pages: 16,
        dataset: Dataset::Four80More,
        flow: Flow::OpenMore {
            scroll_bottom: false,
            save_empty: false,
            save_loaded: true,
            save_more: false,
            save_esc: false,
        },
        compare_group: Some("en-light-480x240"),
    },
    Case {
        id: "mixed12",
        style: Style::EnLight,
        width: 480.0,
        height: 240.0,
        notch: false,
        pages: 16,
        dataset: Dataset::Mixed12,
        flow: Flow::OpenMore {
            scroll_bottom: true,
            save_empty: false,
            save_loaded: false,
            save_more: true,
            save_esc: false,
        },
        compare_group: Some("en-light-480x240"),
    },
    Case {
        id: "late-tail",
        style: Style::EnLight,
        width: 480.0,
        height: 240.0,
        notch: false,
        pages: 2,
        dataset: Dataset::LateTail,
        flow: Flow::AsyncPair {
            save_empty: false,
            save_loaded: false,
        },
        compare_group: Some("en-light-480x240"),
    },
    Case {
        id: "resize-cycle",
        style: Style::EnLight,
        width: 800.0,
        height: 320.0,
        notch: false,
        pages: 16,
        dataset: Dataset::Mixed12,
        flow: Flow::NarrowSwitchRestore {
            save_narrow_p2: true,
            save_restore_p1: true,
        },
        compare_group: Some("en-light-480x240"),
    },
    Case {
        id: "icons4",
        style: Style::ZhDark,
        width: 800.0,
        height: 320.0,
        notch: true,
        pages: 16,
        dataset: Dataset::Icons4,
        flow: Flow::AsyncPair {
            save_empty: false,
            save_loaded: true,
        },
        compare_group: None,
    },
    Case {
        id: "wide350",
        style: Style::ZhDark,
        width: 800.0,
        height: 320.0,
        notch: true,
        pages: 16,
        dataset: Dataset::Wide350,
        flow: Flow::AsyncPair {
            save_empty: false,
            save_loaded: true,
        },
        compare_group: None,
    },
    Case {
        id: "four80",
        style: Style::ZhDark,
        width: 800.0,
        height: 320.0,
        notch: true,
        pages: 16,
        dataset: Dataset::Four80More,
        flow: Flow::OpenMore {
            scroll_bottom: false,
            save_empty: false,
            save_loaded: true,
            save_more: false,
            save_esc: false,
        },
        compare_group: None,
    },
    Case {
        id: "mixed12",
        style: Style::EnLight,
        width: 800.0,
        height: 320.0,
        notch: true,
        pages: 16,
        dataset: Dataset::Mixed12,
        flow: Flow::OpenMore {
            scroll_bottom: true,
            save_empty: false,
            save_loaded: true,
            save_more: true,
            save_esc: false,
        },
        compare_group: None,
    },
    Case {
        id: "four80",
        style: Style::ZhDark,
        width: 480.0,
        height: 240.0,
        notch: true,
        pages: 16,
        dataset: Dataset::Four80More,
        flow: Flow::OpenMore {
            scroll_bottom: true,
            save_empty: false,
            save_loaded: false,
            save_more: true,
            save_esc: false,
        },
        compare_group: None,
    },
    Case {
        id: "four80",
        style: Style::ZhDark125,
        width: 480.0,
        height: 240.0,
        notch: false,
        pages: 16,
        dataset: Dataset::Four80More,
        flow: Flow::AsyncPair {
            save_empty: false,
            save_loaded: true,
        },
        compare_group: None,
    },
    Case {
        id: "mixed12",
        style: Style::EnLight125,
        width: 800.0,
        height: 320.0,
        notch: false,
        pages: 16,
        dataset: Dataset::Mixed12,
        flow: Flow::OpenMore {
            scroll_bottom: true,
            save_empty: false,
            save_loaded: false,
            save_more: true,
            save_esc: false,
        },
        compare_group: None,
    },
    Case {
        id: "mixed12",
        style: Style::ZhStrongDark,
        width: 480.0,
        height: 240.0,
        notch: false,
        pages: 16,
        dataset: Dataset::Mixed12,
        flow: Flow::OpenMore {
            scroll_bottom: true,
            save_empty: false,
            save_loaded: false,
            save_more: true,
            save_esc: false,
        },
        compare_group: None,
    },
    Case {
        id: "wide350",
        style: Style::EnStrongLight,
        width: 800.0,
        height: 320.0,
        notch: true,
        pages: 16,
        dataset: Dataset::Wide350,
        flow: Flow::AsyncPair {
            save_empty: false,
            save_loaded: true,
        },
        compare_group: None,
    },
];

pub fn select(filters: &[String]) -> Done<Vec<Case>> {
    if filters.is_empty() {
        return Ok(CASES.to_vec());
    }
    let mut picked = Vec::new();
    let mut matched = vec![false; filters.len()];
    for case in CASES {
        let key = format!("{}-{}-{}", case.style.name(), case.form_tag(), case.id);
        let mut take = false;
        for (filter, hit) in filters.iter().zip(&mut matched) {
            if key.contains(filter.as_str()) || case.id == filter.as_str() {
                *hit = true;
                take = true;
            }
        }
        if take {
            picked.push(*case);
        }
    }
    if let Some(at) = matched.iter().position(|hit| !hit) {
        return Err(format!("未匹配场景 / Unknown filter: {}", filters[at]).into());
    }
    Ok(picked)
}
