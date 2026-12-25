use app_kit::{Look, Spec, Theme};
use app_shell_core::{open::dim::SeeThrough, settings::{Face, LookSettings}};
use app_shell_native::{Comfort, comfort};
use gpui::{App, WindowAppearance};

use crate::words::Lang;

fn spec(look: LookSettings, system_is_dark: bool, comfort: Comfort, installed: &[String], lang: Lang) -> Spec {
    let look = look.cleaned();
    let system_accent = comfort.accent.filter(|_| look.accent_from_system);
    let face = look.face.family(installed).map(str::to_owned);
    Spec {
        look: if look.is_dark(system_is_dark) { Look::Dark } else { Look::Light },
        lang: lang.kit(),
        base: look.base,
        ink: look.ink,
        accent: system_accent.or(look.accent),
        pulse: look.pulse,
        pulse_brightness: look.pulse_brightness as f32,
        font_scale: look.font_scale as f32,
        font: look.font.or(face).map(Into::into),
        contrast: comfort.more_contrast,
        ..Spec::default()
    }
}

pub fn see_through(look: &LookSettings, less: bool) -> SeeThrough {
    let seen = look.clone().cleaned().see_through();
    if less { seen.solid() } else { seen }
}

pub fn dress(look: LookSettings, lang: Lang, cx: &mut App) {
    let dark = matches!(cx.window_appearance(), WindowAppearance::Dark | WindowAppearance::VibrantDark);
    let comfort = comfort();
    cx.set_reduce_motion(comfort.less_motion);
    let installed = match look.face {
        Face::Usual => Vec::new(),
        _ => cx.text_system().all_font_names(),
    };
    app_kit::install(Theme::new(&spec(look, dark, comfort, &installed, lang)), cx);
    #[cfg(target_os = "macos")]
    crate::menu::follow(lang, cx);
    cx.refresh_windows();
}

#[cfg(test)]
mod tests {
    use app_shell_core::settings::Shade;

    use super::*;

    #[test]
    fn it_wears_what_was_chosen_and_follows_the_system_only_when_asked() {
        let calm = Comfort::default();
        let contrasting = Comfort { more_contrast: true, ..calm };
        let usual = spec(LookSettings::default(), false, calm, &[], Lang::En);
        assert_eq!((usual.look, usual.accent, usual.font_scale, usual.contrast), (Look::Dark, None, 1.0, false));
        let follows = LookSettings { shade: Shade::System, accent: Some(0x33_66_99), font: Some(" Inter ".into()), ..LookSettings::default() };
        assert_eq!(spec(follows.clone(), true, calm, &[], Lang::En).look, Look::Dark);
        let light = spec(follows, false, contrasting, &[], Lang::En);
        assert!(light.contrast);
        assert_eq!((light.look, light.accent, light.font.as_deref()), (Look::Light, Some(0x33_66_99), Some("Inter")));
    }

    #[test]
    fn the_system_accent_and_a_built_in_face_are_worn_only_when_chosen() {
        let comfort = Comfort { accent: Some(0x11_2233), ..Comfort::default() };
        let installed = ["SimSun".to_owned()];
        let own = LookSettings { accent: Some(0x33_6699), face: Face::Serif, ..LookSettings::default() };
        let kept = spec(own.clone(), false, comfort, &installed, Lang::En);
        assert_eq!((kept.accent, kept.font.as_deref()), (Some(0x33_6699), Some("SimSun")));
        let follows = LookSettings { accent_from_system: true, font: Some("Inter".into()), ..own };
        let worn = spec(follows, false, comfort, &installed, Lang::En);
        assert_eq!((worn.accent, worn.font.as_deref()), (Some(0x11_2233), Some("Inter")));
    }
}
