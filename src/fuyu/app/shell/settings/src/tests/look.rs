use app_kit::{
    Lang,
    form::{Control, Field, Value},
};
use app_shell_core::settings::{Face, FadeCurve, FadeToward, LookSettings, Material, Shade};

use crate::look::{listed, sections, store};

fn fields(now: &LookSettings, fonts: &[String]) -> Vec<Field> {
    let sections = sections(now, fonts, Lang::Zh);
    sections
        .into_iter()
        .flat_map(|section| section.fields)
        .collect()
}

fn text(value: &str) -> Value {
    Value::Text(value.to_owned().into())
}

fn color(value: u32) -> Value {
    Value::Text(format!("#{value:06X}").into())
}

#[test]
fn every_row_of_the_look_can_be_changed_and_put_back() {
    let mut look = LookSettings::default();
    assert!(!fields(&look, &[]).iter().any(Field::changed));
    let given = [
        ("look/shade", text("system")),
        ("look/accent_from_system", Value::Flag(true)),
        ("look/accent", color(0x3B_82F6)),
        ("look/base", color(0x10_1214)),
        ("look/ink", color(0xFF_FFFF)),
        ("look/font", text("Consolas")),
        ("look/font_scale", Value::Number(115.0)),
        ("look/fade", Value::Flag(false)),
        ("look/fade_start", Value::Number(30.0)),
        ("look/fade_end", Value::Number(80.0)),
        ("look/fade_floor", Value::Number(25.0)),
        ("look/fade_curve", text("late")),
        ("look/fade_toward", text("up")),
        ("look/fade_color", color(0x33_6699)),
        ("look/material", text("frosted")),
        ("look/opacity", Value::Number(80.0)),
        ("look/island_opacity", Value::Number(60.0)),
        ("look/idle_dim", Value::Flag(true)),
        ("look/idle_dim_seconds", Value::Number(90.0)),
        ("look/idle_dim_opacity", Value::Number(20.0)),
    ];
    for (key, value) in &given {
        assert!(store(&mut look, key, value), "{key}");
    }
    let expected = LookSettings {
        shade: Shade::System,
        accent_from_system: true,
        accent: Some(0x3B_82F6),
        base: Some(0x10_1214),
        ink: Some(0xFF_FFFF),
        font: Some("Consolas".into()),
        font_scale: 1.15,
        fade: false,
        fade_start: 0.3,
        fade_end: 0.8,
        fade_floor: 0.25,
        fade_curve: FadeCurve::Late,
        fade_toward: FadeToward::Up,
        fade_color: Some(0x33_6699),
        material: Some(Material::Frosted),
        opacity: 0.8,
        island_opacity: 0.6,
        idle_dim: true,
        idle_dim_seconds: 90.0,
        idle_dim_opacity: 0.2,
        ..LookSettings::default()
    };
    assert_eq!(look, expected);
    let changed = fields(&look, &[]);
    for (field, (key, value)) in changed.iter().zip(&given) {
        assert_eq!(field.key, *key);
        assert_eq!(field.control.value().as_ref(), Some(value));
        assert!(field.changed());
    }
    for field in fields(&LookSettings::default(), &[]) {
        let usual = field.control.value().expect("a value");
        assert!(store(&mut look, &field.key, &usual));
    }
    assert_eq!(look, LookSettings::default());
}

#[test]
fn what_is_not_a_look_is_left_alone() {
    let mut look = LookSettings::default();
    for (key, value) in [
        ("look/shade", text("pink")),
        ("look/accent", text("#nothex")),
        ("look/font_scale", text("1")),
        ("look/other", text("x")),
        ("island/shade", text("light")),
    ] {
        assert!(!store(&mut look, key, &value), "{key}");
    }
    assert!(store(
        &mut look,
        "look/font_scale",
        &Value::Number(f64::NAN)
    ));
    assert_eq!(look, LookSettings::default());
}

#[test]
fn a_font_that_was_removed_stays_picked_and_sideways_ones_are_not_offered() {
    let raw = vec![
        "".into(),
        "   ".into(),
        " Arial ".into(),
        "Bad\nFont".into(),
        "face:serif".into(),
        "@Arial".into(),
        ".Hidden".into(),
        "Arial".into(),
    ];
    let fonts = listed(raw.clone());
    assert_eq!(fonts, ["Arial"]);
    let look = LookSettings {
        font: Some("Gone".into()),
        ..LookSettings::default()
    };
    let all = fields(&look, &raw);
    let font = all.iter().find(|field| field.key == "look/font");
    let Some(Control::Select { options, value, .. }) = font.map(|font| &font.control) else {
        panic!("the font is picked from a list");
    };
    let ids: Vec<_> = options.iter().map(|option| option.id.as_ref()).collect();
    assert_eq!(ids, ["", "face:rounded", "face:serif", "face:mono", "Gone", "Arial"]);
    assert_eq!(value, "Gone");
    let default_all = fields(&LookSettings::default(), &raw);
    let Some(Control::Select { options, value, .. }) =
        default_all.iter().find(|field| field.key == "look/font").map(|font| &font.control)
    else {
        panic!("the font is picked from a list");
    };
    assert_eq!(value, "");
    assert_eq!(options.iter().filter(|option| option.id.is_empty()).count(), 1);
}

#[test]
fn a_built_in_face_and_an_installed_font_replace_each_other() {
    let mut look = LookSettings::default();
    assert!(store(&mut look, "look/font", &text("face:serif")));
    assert_eq!((look.face, look.font.as_deref()), (Face::Serif, None));
    assert!(store(&mut look, "look/font", &text("Consolas")));
    assert_eq!((look.face, look.font.as_deref()), (Face::Usual, Some("Consolas")));
    assert!(!store(&mut look, "look/font", &text("face:wavy")));
}
