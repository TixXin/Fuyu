use app_kit::{
    Lang, Opt,
    form::{Control, Field, Section, Value},
    input::Limits,
    with_latin_letters,
};
use app_shell_core::settings::{
    DIM_OPACITY_RANGE, DIM_SECONDS_RANGE, FADE_END_RANGE, FADE_FLOOR_RANGE, FADE_START_RANGE, FadeCurve, FadePreset, FadeToward, FONT_SCALE_RANGE, Face, ISLAND_OPACITY_RANGE,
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

pub const FADES: [(FadePreset, Say); 5] = [
    (FadePreset::Off, ("不渐透", "No fade")),
    (FadePreset::Light, ("轻", "Light")),
    (FadePreset::Medium, ("中", "Medium")),
    (FadePreset::Airy, ("通透", "Airy")),
    (FadePreset::Sheer, ("极透", "Sheer")),
];
pub const FADE: &str = "look/fade";
const CURVES: [(FadeCurve, Choice); 4] = [
    (FadeCurve::Smooth, ("smooth", "平滑", "Smooth")),
    (FadeCurve::Even, ("even", "均匀", "Even")),
    (FadeCurve::Late, ("late", "先慢后快", "Late")),
    (FadeCurve::Early, ("early", "先快后慢", "Early")),
];
const TOWARDS: [(FadeToward, Choice); 3] = [
    (FadeToward::Auto, ("auto", "自动", "Automatic")),
    (FadeToward::Down, ("down", "向下", "Down")),
    (FadeToward::Up, ("up", "向上", "Up")),
];

pub(crate) fn curve_said(now: FadeCurve) -> (&'static str, &'static str) {
    CURVES.iter().find(|(curve, _)| *curve == now).map_or(("", ""), |(_, (_, zh, en))| (*zh, *en))
}

pub(crate) fn toward_said(now: FadeToward) -> (&'static str, &'static str) {
    TOWARDS.iter().find(|(toward, _)| *toward == now).map_or(("", ""), |(_, (_, zh, en))| (*zh, *en))
}

fn one_of<T: Copy + PartialEq>(all: &[(T, Choice)], now: T, lang: Lang) -> Control {
    Control::Choice {
        options: all.iter().map(|(_, (id, zh, en))| Opt::new(*id, say((zh, en), lang))).collect(),
        value: all.iter().find(|(one, _)| *one == now).map_or("", |(_, (id, ..))| *id).into(),
        cards: false,
    }
}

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
    let now = now.filter(|name| !name.trim().is_empty());
    let installed = fonts.iter().map(String::as_str).filter(|font| usable_font(font));
    let lost = now.filter(|now| !installed.clone().any(|font| font == *now));
    let named = lost
        .into_iter()
        .chain(installed)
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
    let shipped = LookSettings::default();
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
            ("渐透", "Fade"),
            vec![
                field("fade", ("渐透", "Fade"), ("靠屏幕边的一头是实的，往外慢慢透出后面", "Solid at the screen edge, and shows more of what is behind further out"), Control::Toggle(now.fade), Value::Flag(shipped.fade)),
                field("fade_start", ("从哪里开始", "Starts at"), ("从靠边的一头算起", "Measured from the screen edge"), share(now.fade_start, FADE_START_RANGE, lang), Value::Number(45.0)),
                field("fade_end", ("到哪里最淡", "Faintest at"), ("比开始的地方还靠前时，按紧挨着开始的地方算", "If it comes before the start, it is taken as right after it"), share(now.fade_end, FADE_END_RANGE, lang), Value::Number(95.0)),
                field("fade_floor", ("最淡处的浓度", "Strength at the faintest"), ("越低越透，字下面的底也越淡", "Lower shows more, and leaves less behind the text"), share(now.fade_floor, FADE_FLOOR_RANGE, lang), Value::Number(40.0)),
                field("fade_curve", ("怎么过渡", "How it changes"), ("", ""), one_of(&CURVES, now.fade_curve, lang), Value::Text("smooth".into())),
                field("fade_toward", ("往哪边淡", "Direction"), ("自动时从靠边的一头往外淡", "Automatic goes away from the screen edge"), one_of(&TOWARDS, now.fade_toward, lang), Value::Text("auto".into())),
                painted("fade_color", ("淡出处的颜色", "Color where it fades"), ("不选就跟岛的底色", "Uses the background color when none is picked"), now.fade_color),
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
                    Value::Text(shipped.material().id().into()),
                ),
                field(
                    OPACITY,
                    ("底色浓度", "Strength of the background"),
                    (
                        "越低越透，字和图标照常。纯色时不起作用",
                        "Lower shows more of what is behind. Text and icons stay solid. Does nothing for Solid",
                    ),
                    share(now.opacity, OPACITY_RANGE, lang),
                    Value::Number((shipped.opacity * WHOLE).round()),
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
    let digits = text.strip_prefix('#')?;
    if digits.len() != 6 || !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    u32::from_str_radix(digits, 16).ok().map(Some)
}

pub(crate) fn validate(settings: &LookSettings, key: &str, value: &Value) -> Result<bool, crate::LookError> {
    let field = sections(settings, &[], Lang::Zh)
        .into_iter()
        .flat_map(|section| section.fields)
        .find(|field| field.key == key)
        .ok_or(crate::LookError::InvalidKey)?;
    match (&field.control, value) {
        (Control::Color { .. }, Value::Text(text)) if !text.is_empty() => {
            if read_color(text).is_none() {
                return Err(crate::LookError::InvalidColor);
            }
        }
        (Control::Select { .. }, Value::Text(name))
            if name.trim() != name.as_ref() || name.contains(char::is_control) =>
        {
            return Err(crate::LookError::InvalidInput);
        }
        (Control::Slider { limits, .. } | Control::Number { limits, .. }, Value::Number(n)) => {
            if !n.is_finite() {
                return Err(crate::LookError::NonFinite);
            }
            if !(limits.min..=limits.max).contains(n) {
                return Err(crate::LookError::OutOfRange);
            }
        }
        _ => {}
    }
    Ok(field.control.value().as_ref() == Some(value))
}

pub fn store(settings: &mut LookSettings, key: &str, value: &Value) -> bool {
    let changed = match (key.strip_prefix(PREFIX), value) {
        (Some(SHADE), Value::Text(id)) => {
            let picked = SHADES.iter().find(|(_, (one, ..))| *one == id.as_ref());
            picked.map(|(shade, _)| settings.shade = *shade)
        }
        (Some("fade"), Value::Flag(on)) => {
            settings.fade = *on;
            Some(())
        }
        (Some("fade_start"), Value::Number(percent)) => {
            settings.fade_start = percent / WHOLE;
            Some(())
        }
        (Some("fade_end"), Value::Number(percent)) => {
            settings.fade_end = percent / WHOLE;
            Some(())
        }
        (Some("fade_floor"), Value::Number(percent)) => {
            settings.fade_floor = percent / WHOLE;
            Some(())
        }
        (Some("fade_curve"), Value::Text(id)) => {
            CURVES.iter().find(|(_, (one, ..))| *one == id.as_ref()).map(|(curve, _)| settings.fade_curve = *curve)
        }
        (Some("fade_toward"), Value::Text(id)) => {
            TOWARDS.iter().find(|(_, (one, ..))| *one == id.as_ref()).map(|(toward, _)| settings.fade_toward = *toward)
        }
        (Some("fade_color"), Value::Text(text)) => read_color(text).map(|color| settings.fade_color = color),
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

fn usable_font(font: &str) -> bool {
    !font.is_empty()
        && !font.starts_with(['@', '.'])
        && !font.starts_with(FACE)
        && font.trim() == font
        && !font.contains(char::is_control)
}

pub fn listed(mut fonts: Vec<String>) -> Vec<String> {
    fonts.retain(|font| usable_font(font));
    with_latin_letters(fonts)
}
