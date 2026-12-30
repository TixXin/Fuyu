use std::{path::PathBuf, rc::Rc};

use app_kit::{DragOut, Look, Spec, Theme};
use app_shell_core::{open::dim::SeeThrough, settings::{Face, IslandSettings, LookSettings, PowerMode, Side}};
use app_shell_native::{Comfort, comfort};
use app_system_input::drag;
use futures::channel::oneshot;
use fuyu_system_input::drag::DragOutcome;
use gpui::{App, AppContext, Task, Window, WindowAppearance};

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
        font_scale: look.font_scale as f32,
        font: look.font.or(face).map(Into::into),
        contrast: comfort.more_contrast,
        ..Spec::default()
    }
}

pub fn side_themes(look: &LookSettings, lang: Lang, cx: &mut App) -> (Option<Rc<Theme>>, Option<Rc<Theme>>) {
    let look = look.clone().cleaned();
    let dark = matches!(cx.window_appearance(), WindowAppearance::Dark | WindowAppearance::VibrantDark);
    let comfort = comfort();
    let installed = match look.face {
        Face::Usual => Vec::new(),
        _ => cx.text_system().all_font_names(),
    };
    let themed = |side| look.colored_apart(side).map(|own| Rc::new(Theme::new(&spec(own, dark, comfort, &installed, lang))));
    (themed(Side::Closed), themed(Side::Peek))
}

pub fn see_through(look: &LookSettings, less: bool) -> SeeThrough {
    let seen = look.clone().cleaned().see_through();
    if less { seen.solid() } else { seen }
}

fn is_still(comfort: Comfort, island: &IslandSettings) -> bool {
    comfort.less_motion || island.motion.reduced || island.power_mode == PowerMode::Saver
}

pub fn calm(island: &IslandSettings, cx: &mut App) {
    cx.set_reduce_motion(is_still(comfort(), island));
}

pub fn dress(look: LookSettings, island: &IslandSettings, lang: Lang, cx: &mut App) {
    let dark = matches!(cx.window_appearance(), WindowAppearance::Dark | WindowAppearance::VibrantDark);
    let comfort = comfort();
    cx.set_reduce_motion(is_still(comfort, island));
    let installed = match look.face {
        Face::Usual => Vec::new(),
        _ => cx.text_system().all_font_names(),
    };
    app_kit::install(Theme::new(&spec(look, dark, comfort, &installed, lang)), cx);
    DragOut::drive(carry, cx);
    #[cfg(target_os = "macos")]
    crate::menu::follow(lang, cx);
    cx.refresh_windows();
}

fn carry(files: Vec<PathBuf>, window: &mut Window, cx: &mut App) -> Option<Task<bool>> {
    let (done, landed) = oneshot::channel();
    let tell = Box::new(move |taken| {
        let _ = done.send(taken);
    });
    drag::start(window, files, tell).then(|| cx.background_spawn(async move { landed.await.unwrap_or(false) }))
}

pub fn carry_out(files: Vec<PathBuf>, answer: oneshot::Sender<DragOutcome>, cx: &mut App) {
    if DragOut::is_busy(cx) {
        let _ = answer.send(DragOutcome::Busy);
        return;
    }
    let pressed = cx.windows().into_iter().find(|window| {
        window.update(cx, |_, window, _| drag::is_held_over(window)).unwrap_or(false)
    });
    let (done, landed) = oneshot::channel();
    let started = pressed.is_some_and(|pressed| {
        let tell = move |taken, _: &mut App| {
            let _ = done.send(taken);
        };
        pressed.update(cx, |_, window, cx| DragOut::send(files, window, cx, tell)).unwrap_or(false)
    });
    if !started {
        let _ = answer.send(DragOutcome::NotHeld);
        return;
    }
    cx.background_spawn(async move {
        let taken = landed.await.unwrap_or(false);
        let _ = answer.send(if taken { DragOutcome::Dropped } else { DragOutcome::Cancelled });
    })
    .detach();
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
    fn the_system_the_island_and_saving_power_can_each_still_the_motion() {
        let calm = Comfort::default();
        let lively = IslandSettings::default();
        assert!(!is_still(calm, &lively));
        assert!(is_still(Comfort { less_motion: true, ..calm }, &lively));
        let mut reduced = lively.clone();
        reduced.motion.reduced = true;
        assert!(is_still(calm, &reduced));
        assert!(is_still(calm, &IslandSettings { power_mode: PowerMode::Saver, ..lively.clone() }));
        assert!(!is_still(calm, &IslandSettings { power_mode: PowerMode::Normal, ..lively }));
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
