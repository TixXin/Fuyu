use app_kit::{
    Lang, Opt,
    form::{Control, Field, Section, Value},
};
use app_shell_core::open::haptic::Strength;
use gpui::SharedString;
use serde::{Deserialize, Serialize};

use crate::row::{Choice, Say, say};

pub const PREFIX: &str = "mac/";
const HOVER_HAPTIC: &str = "hover_haptic";
const HOVER_HAPTIC_STRENGTH: &str = "hover_haptic_strength";
const SPACE_SWEEP: &str = "space_sweep";
const SPACE_NUMBER: &str = "space_number";

const STRENGTHS: [(Strength, Choice); 3] = [
    (Strength::Light, ("light", "轻", "Light")),
    (Strength::Medium, ("medium", "中", "Medium")),
    (Strength::Strong, ("strong", "重", "Strong")),
];

const fn default_on_mac() -> bool {
    cfg!(target_os = "macos")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MacSettings {
    pub hover_haptic: bool,
    pub hover_haptic_strength: Strength,
    pub space_sweep: bool,
    pub space_number: bool,
}

impl MacSettings {
    #[must_use]
    pub const fn for_system(is_mac: bool) -> Self {
        Self {
            hover_haptic: false,
            hover_haptic_strength: Strength::Light,
            space_sweep: is_mac,
            space_number: is_mac,
        }
    }
}

impl Default for MacSettings {
    fn default() -> Self {
        Self::for_system(default_on_mac())
    }
}

fn key(name: &str) -> SharedString {
    format!("{PREFIX}{name}").into()
}

fn strength(now: Strength, lang: Lang) -> Control {
    let named = |(_, (id, zh, en)): &(Strength, Choice)| Opt::new(*id, say((zh, en), lang));
    let picked = STRENGTHS.iter().find(|(one, _)| *one == now);
    Control::Choice {
        options: STRENGTHS.iter().map(named).collect(),
        value: picked.map_or("light", |(_, (id, ..))| *id).into(),
        cards: false,
    }
}

fn field(
    name: &str,
    title: Say,
    help: Say,
    control: Control,
    usual: Value,
    lang: Lang,
) -> Field {
    Field::new(key(name), say(title, lang), control)
        .help(say(help, lang))
        .default(usual)
}

fn desktops(now: &MacSettings, lang: Lang) -> Section {
    let fields = vec![
        field(
            SPACE_SWEEP,
            ("切换桌面时刘海扫光", "Notch light sweep on desktop switch"),
            (
                "收起的岛贴在真刘海上时，往右切桌面一道光从左扫到右，往左切反过来；打开「减少动画」时不扫光",
                "Sends a light streak around the real camera notch when switching desktops while collapsed: left to right when moving right, and reversed when moving left; skipped when Reduce animations is on",
            ),
            Control::Toggle(now.space_sweep),
            Value::Flag(true),
            lang,
        ),
        field(
            SPACE_NUMBER,
            ("切换桌面时显示是第几个", "Show the desktop number on switch"),
            (
                "收起的岛在真刘海下面多出一行，短暂显示「桌面 2」；只有一个桌面或切到全屏程序时不显示",
                "Drops a row below the real notch on the collapsed island briefly showing \"Desktop 2\"; skipped with a single desktop or for a full-screen app",
            ),
            Control::Toggle(now.space_number),
            Value::Flag(true),
            lang,
        ),
    ];
    Section {
        title: say(("切换桌面", "Switching desktops"), lang),
        hint: SharedString::default(),
        fields,
    }
}

fn trackpad(now: &MacSettings, lang: Lang) -> Section {
    let mut fields = vec![field(
        HOVER_HAPTIC,
        ("鼠标进岛时触控板轻震", "Trackpad haptic on island hover"),
        (
            "鼠标从外面移进收起的岛时轻震一下；展开后在面板里移动不震，短时间内来回划过不连震",
            "Gives a subtle trackpad tap when the pointer enters the collapsed island; ignored while expanded or during rapid back-and-forth passes",
        ),
        Control::Toggle(now.hover_haptic),
        Value::Flag(false),
        lang,
    )];
    if now.hover_haptic {
        fields.push(field(
            HOVER_HAPTIC_STRENGTH,
            ("震动强度", "Haptic strength"),
            (
                "切换档位时立刻轻震一次以供对比",
                "Plays a sample tap whenever you pick a level",
            ),
            strength(now.hover_haptic_strength, lang),
            Value::Text("light".into()),
            lang,
        ));
    }
    Section {
        title: say(("触控板", "Trackpad"), lang),
        hint: SharedString::default(),
        fields,
    }
}

pub fn sections(page: &str, now: &MacSettings, is_mac: bool, lang: Lang) -> Vec<Section> {
    if !is_mac {
        return Vec::new();
    }
    match page {
        "motion" => vec![desktops(now, lang)],
        "opening" => vec![trackpad(now, lang)],
        _ => Vec::new(),
    }
}

pub fn store(settings: &mut MacSettings, key: &str, value: &Value) -> bool {
    match (key.strip_prefix(PREFIX), value) {
        (Some(HOVER_HAPTIC), Value::Flag(on)) => {
            settings.hover_haptic = *on;
            true
        }
        (Some(HOVER_HAPTIC_STRENGTH), Value::Text(id)) => {
            let Some((picked, _)) = STRENGTHS.iter().find(|(_, (one, ..))| *one == id.as_ref())
            else {
                return false;
            };
            settings.hover_haptic_strength = *picked;
            true
        }
        (Some(SPACE_SWEEP), Value::Flag(on)) => {
            settings.space_sweep = *on;
            true
        }
        (Some(SPACE_NUMBER), Value::Flag(on)) => {
            settings.space_number = *on;
            true
        }
        _ => false,
    }
}
