use app_kit::{Look, Spec, Theme};
use app_shell_core::settings::LookSettings;
use app_shell_native::comfort;
use gpui::{App, WindowAppearance};

use crate::words::Lang;

fn spec(look: LookSettings, system_is_dark: bool, contrast: bool, lang: Lang) -> Spec {
    let look = look.cleaned();
    Spec {
        look: if look.is_dark(system_is_dark) { Look::Dark } else { Look::Light },
        lang: lang.kit(),
        base: look.base,
        ink: look.ink,
        accent: look.accent,
        font_scale: look.font_scale as f32,
        font: look.font.map(Into::into),
        contrast,
        ..Spec::default()
    }
}

pub fn dress(look: LookSettings, lang: Lang, cx: &mut App) {
    let dark = matches!(cx.window_appearance(), WindowAppearance::Dark | WindowAppearance::VibrantDark);
    let comfort = comfort();
    cx.set_reduce_motion(comfort.less_motion);
    app_kit::install(Theme::new(&spec(look, dark, comfort.more_contrast, lang)), cx);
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
        let usual = spec(LookSettings::default(), false, false, Lang::En);
        assert_eq!((usual.look, usual.accent, usual.font_scale, usual.contrast), (Look::Dark, None, 1.0, false));
        let follows = LookSettings { shade: Shade::System, accent: Some(0x33_66_99), font: Some(" Inter ".into()), ..LookSettings::default() };
        assert_eq!(spec(follows.clone(), true, false, Lang::En).look, Look::Dark);
        let light = spec(follows, false, true, Lang::En);
        assert!(light.contrast);
        assert_eq!((light.look, light.accent, light.font.as_deref()), (Look::Light, Some(0x33_66_99), Some("Inter")));
    }
}
