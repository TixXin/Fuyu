use app_kit::{
    Lang, Opt,
    form::{Control, Field, Section, Value},
    input::Limits,
    with_latin_letters,
};
use app_shell_core::settings::{
    DIM_OPACITY_RANGE, DIM_SECONDS_RANGE, FONT_SCALE_RANGE, Face, ISLAND_OPACITY_RANGE,
    LookSettings, Material, OPACITY_RANGE, Shade,
};
use gpui::SharedString;

use crate::row::{Choice, PERCENT, Say, say};

pub const PREFIX: &str = "look/";
const WHOLE: f64 = 100.0;
const SHADE: &str = "shade";
const ACCENT_FROM_SYSTEM: &str = "accent_from_system";
const ACCENT: &str = "accent";
const BASE: &str = "base";
const INK: &str = "ink";
const FONT: &str = "font";
const FONT_SCALE: &str = "font_scale";
const FACE: &str = "face:";
const FACES: [(Face, Choice); 4] = [
    (Face::Rounded, ("face:rounded", "圆体", "Rounded")),
    (Face::Serif, ("face:serif", "衬线", "Serif")),
    (Face::Mono, ("face:mono", "等宽", "Monospace")),
    (Face::Pixel, ("face:pixel", "像素", "Pixel")),
];
pub const MATERIAL: &str = "look/material";
const OPACITY: &str = "opacity";
const ISLAND_OPACITY: &str = "island_opacity";
const IDLE_DIM: &str = "idle_dim";
const IDLE_DIM_SECONDS: &str = "idle_dim_seconds";
const IDLE_DIM_OPACITY: &str = "idle_dim_opacity";

pub const MATERIALS: [(Material, Say); 5] = [
    (Material::Solid, ("纯色", "Solid")),
    (Material::Clear, ("透明", "Clear")),
    (Material::Matte, ("磨砂", "Matte")),
    (Material::Frosted, ("毛玻璃", "Frosted glass")),
    (Material::Liquid, ("液态玻璃", "Liquid glass")),
];

const SHADES: [(Shade, Choice); 3] = [
    (Shade::Dark, ("dark", "深色", "Dark")),
    (Shade::Light, ("light", "浅色", "Light")),
    (Shade::System, ("system", "跟随系统", "Follow the system")),
];

fn key(name: &str) -> SharedString {
    format!("{PREFIX}{name}").into()
}

fn color(value: Option<u32>) -> SharedString {
    value
        .map(|color| format!("#{color:06X}"))
        .unwrap_or_default()
        .into()
}

fn shade(shade: Shade, lang: Lang) -> Control {
    let named = |(_, (id, zh, en)): &(Shade, Choice)| Opt::new(*id, say((zh, en), lang));
    let now = SHADES.iter().find(|(one, _)| *one == shade);
    Control::Choice {
        options: SHADES.iter().map(named).collect(),
        value: now.map_or("", |(_, (id, ..))| *id).into(),
        cards: false,
    }
}

fn material(now: Material, lang: Lang) -> Control {
    Control::Choice {
        options: MATERIALS.iter().map(|(one, name)| Opt::new(one.id(), say(*name, lang))).collect(),
        value: now.id().into(),
        cards: false,
    }
}

fn font(face: Face, now: Option<&str>, fonts: &[String], lang: Lang) -> Control {
    let offered = FACES
        .iter()
        .filter(move |(one, _)| *one != Face::Pixel || face == Face::Pixel);
    let faces = offered.map(|(_, (id, zh, en))| Opt::new(*id, say((zh, en), lang)));
    let chosen = FACES.iter().find(|(one, _)| *one == face);
    let usual = Opt::new("", say(("自带的字体", "The usual font"), lang));
    let lost = now.filter(|now| !fonts.iter().any(|font| font == now));
    let named = lost
        .into_iter()
        .chain(fonts.iter().map(String::as_str))
        .map(|font| Opt::new(font.to_owned(), font.to_owned()));
    Control::Select {
        options: std::iter::once(usual).chain(faces).chain(named).collect(),
        value: now
            .or_else(|| chosen.map(|(_, (id, ..))| *id))
            .unwrap_or_default()
            .to_owned()
            .into(),
        search: true,
    }
}

fn share(now: f64, (min, max): (f64, f64), lang: Lang) -> Control {
    Control::Slider {
        value: (now * WHOLE).round(),
        limits: Limits {
            min: min * WHOLE,
            max: max * WHOLE,
            step: 5.0,
        },
        unit: say(PERCENT, lang),
        bound: None,
    }
}

pub fn sections(now: &LookSettings, fonts: &[String], lang: Lang) -> Vec<Section> {
    let field = |name: &str, title: Say, help: Say, control: Control, usual: Value| {
        Field::new(key(name), say(title, lang), control)
            .help(say(help, lang))
            .default(usual)
    };
    let painted = |name: &str, title: Say, help: Say, value: Option<u32>| {
        let control = Control::Color {
            value: color(value),
        };
        field(name, title, help, control, Value::Text("".into()))
    };
    let section = |title: Say, fields: Vec<Field>| Section {
        title: say(title, lang),
        hint: SharedString::default(),
        fields,
    };
    vec![
        section(
            ("颜色", "Colors"),
            vec![
                field(
                    SHADE,
                    ("深浅", "Dark or light"),
                    ("", ""),
                    shade(now.shade, lang),
                    Value::Text("dark".into()),
                ),
                field(
                    ACCENT_FROM_SYSTEM,
                    ("跟随系统强调色", "Follow the system accent color"),
                    (
                        "开着时用系统的颜色，下面的主题色不起作用",
                        "Uses the color of the system instead of the one below",
                    ),
                    Control::Toggle(now.accent_from_system),
                    Value::Flag(false),
                ),
                painted(
                    ACCENT,
                    ("主题色", "Accent color"),
                    (
                        "按钮、开关和选中的地方用它",
                        "Used by buttons, switches and what is selected",
                    ),
                    now.accent,
                ),
                painted(
                    BASE,
                    ("岛的底色", "Background"),
                    (
                        "不选就跟着上面的深浅走",
                        "Follows dark or light when none is picked",
                    ),
                    now.base,
                ),
                painted(
                    INK,
                    ("字的颜色", "Text color"),
                    (
                        "不选就按底色自动配",
                        "Matched to the background when none is picked",
                    ),
                    now.ink,
                ),
            ],
        ),
        section(
            ("岛上的文字", "Text on the island"),
            vec![
                field(
                    FONT,
                    ("字体", "Font"),
                    (
                        "这台电脑上装了的都能选",
                        "Any font installed on this computer",
                    ),
                    font(now.face, now.font.as_deref(), fonts, lang),
                    Value::Text("".into()),
                ),
                field(
                    FONT_SCALE,
                    ("字号", "Text size"),
                    ("", ""),
                    share(now.font_scale, FONT_SCALE_RANGE, lang),
                    Value::Number(WHOLE),
                ),
            ],
        ),
        section(
            ("透明和变淡", "See-through and dimming"),
            vec![
                field(
                    "material",
                    ("材质", "Material"),
                    ("", ""),
                    material(now.material(), lang),
                    Value::Text(Material::Solid.id().into()),
                ),
                field(
                    OPACITY,
                    ("底色浓度", "Strength of the background"),
                    (
                        "越低越透，字和图标照常。纯色时不起作用",
                        "Lower shows more of what is behind. Text and icons stay solid. Does nothing for Solid",
                    ),
                    share(now.opacity, OPACITY_RANGE, lang),
                    Value::Number(WHOLE),
                ),
                field(
                    ISLAND_OPACITY,
                    ("整体不透明度", "Opacity of the whole island"),
                    (
                        "连字、图标和面板一起淡",
                        "Fades text, icons and the panel too",
                    ),
                    share(now.island_opacity, ISLAND_OPACITY_RANGE, lang),
                    Value::Number(WHOLE),
                ),
                field(
                    IDLE_DIM,
                    ("闲置时变淡", "Fade when idle"),
                    (
                        "收着又没事的时候变淡，鼠标移上去就恢复",
                        "Fades while closed and quiet, and comes back when the pointer is over it",
                    ),
                    Control::Toggle(now.idle_dim),
                    Value::Flag(false),
                ),
                field(
                    IDLE_DIM_SECONDS,
                    ("闲置多少秒后", "After this many idle seconds"),
                    ("", ""),
                    Control::Number {
                        value: now.idle_dim_seconds.round(),
                        limits: Limits {
                            min: DIM_SECONDS_RANGE.0,
                            max: DIM_SECONDS_RANGE.1,
                            step: 1.0,
                        },
                    },
                    Value::Number(30.0),
                ),
                field(
                    IDLE_DIM_OPACITY,
                    ("变淡到", "Fade down to"),
                    ("", ""),
                    share(now.idle_dim_opacity, DIM_OPACITY_RANGE, lang),
                    Value::Number(35.0),
                ),
            ],
        ),
    ]
}

fn read_color(text: &str) -> Option<Option<u32>> {
    if text.is_empty() {
        return Some(None);
    }
    u32::from_str_radix(text.trim_start_matches('#'), 16)
        .ok()
        .map(Some)
}

pub fn store(settings: &mut LookSettings, key: &str, value: &Value) -> bool {
    let changed = match (key.strip_prefix(PREFIX), value) {
        (Some(SHADE), Value::Text(id)) => {
            let picked = SHADES.iter().find(|(_, (one, ..))| *one == id.as_ref());
            picked.map(|(shade, _)| settings.shade = *shade)
        }
        (Some("material"), Value::Text(id)) => {
            let picked = Material::ALL.into_iter().find(|one| one.id() == id.as_ref());
            picked.map(|material| settings.put_on(material))
        }
        (Some(ACCENT), Value::Text(text)) => read_color(text).map(|color| settings.accent = color),
        (Some(BASE), Value::Text(text)) => read_color(text).map(|color| settings.base = color),
        (Some(INK), Value::Text(text)) => read_color(text).map(|color| settings.ink = color),
        (Some(ACCENT_FROM_SYSTEM), Value::Flag(on)) => {
            settings.accent_from_system = *on;
            Some(())
        }
        (Some(FONT), Value::Text(name)) if name.starts_with(FACE) => {
            let picked = FACES.iter().find(|(_, (id, ..))| *id == name.as_ref());
            picked.map(|(face, _)| {
                settings.face = *face;
                settings.font = None;
            })
        }
        (Some(FONT), Value::Text(name)) => {
            settings.face = Face::Usual;
            settings.font = Some(name.to_string());
            Some(())
        }
        (Some(FONT_SCALE), Value::Number(percent)) => {
            settings.font_scale = percent / WHOLE;
            Some(())
        }
        (Some(OPACITY), Value::Number(percent)) => {
            settings.opacity = percent / WHOLE;
            Some(())
        }
        (Some(ISLAND_OPACITY), Value::Number(percent)) => {
            settings.island_opacity = percent / WHOLE;
            Some(())
        }
        (Some(IDLE_DIM), Value::Flag(on)) => {
            settings.idle_dim = *on;
            Some(())
        }
        (Some(IDLE_DIM_SECONDS), Value::Number(seconds)) => {
            settings.idle_dim_seconds = *seconds;
            Some(())
        }
        (Some(IDLE_DIM_OPACITY), Value::Number(percent)) => {
            settings.idle_dim_opacity = percent / WHOLE;
            Some(())
        }
        _ => None,
    };
    if changed.is_none() {
        return false;
    }
    *settings = settings.clone().cleaned();
    true
}

pub fn listed(mut fonts: Vec<String>) -> Vec<String> {
    fonts.retain(|font| !font.starts_with(['@', '.']));
    with_latin_letters(fonts)
}
