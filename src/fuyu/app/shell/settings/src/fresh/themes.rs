use app_kit::{
    Size, Theme, Tone,
    button::{Button, ButtonStyle},
    look_card::{Colors, LookCard},
    side_shell::SideShell,
    text::Text,
};
use app_shell_core::settings::{LookSettings, PRESETS, Preset};
use gpui::{AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Role, StatefulInteractiveElement, Styled, Window, div};

use super::FreshSettings;
use crate::{Source, Word, row::say};

const USUAL: Colors = Colors { base: 0x03_0303, accent: 0x74_d6ff };

pub(super) struct Worn {
    look: LookSettings,
    radius: f64,
}

fn write(source: &dyn Source, look: impl FnOnce(&mut LookSettings), radius: f64) -> Result<(), String> {
    let (mut now, trouble) = source.look();
    if let Some(why) = trouble {
        return Err(why);
    }
    let (mut island, trouble) = source.island();
    if let Some(why) = trouble {
        return Err(why);
    }
    look(&mut now);
    source.set_look(&now)?;
    if (island.corner_radius - radius).abs() > f64::EPSILON {
        island.corner_radius = radius;
        source.set_island(&island)?;
    }
    Ok(())
}

fn put_back(now: &mut LookSettings, before: &LookSettings) {
    now.shade = before.shade;
    now.accent_from_system = before.accent_from_system;
    now.accent = before.accent;
    now.base = before.base;
    now.ink = before.ink;
    now.face = before.face;
    now.font.clone_from(&before.font);
}

fn columns(window: &Window) -> u16 {
    let one = f32::from(window.rem_size()) / 16.0;
    let wide = f32::from(window.viewport_size().width) / one;
    let sheet = if wide < 712.0 { wide } else { wide - SideShell::SIDE };
    match (sheet - SideShell::INSET * 2.0).min(super::body::FORM_WIDTH) {
        wide if wide >= 660.0 => 6,
        wide if wide >= 460.0 => 4,
        wide if wide >= 340.0 => 3,
        _ => 2,
    }
}

impl FreshSettings {
    fn put_on(&mut self, preset: &'static Preset, window: &mut Window, cx: &mut Context<Self>) {
        let before = Worn { look: self.known.look.shown.clone(), radius: self.known.island.corner_radius };
        if before.look.wears(preset) {
            return;
        }
        self.known.look.shown.wear(preset);
        self.known.island.corner_radius = preset.radius;
        self.worn.get_or_insert(before);
        self.changes += 1;
        self.problem = None;
        self.send(Box::new(move |source| write(source, |look| look.wear(preset), preset.radius).map(|()| None)), cx);
        self.fill(window, cx);
        self.reload(cx);
        cx.notify();
    }

    fn take_off(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Worn { look, radius }) = self.worn.take() else { return };
        put_back(&mut self.known.look.shown, &look);
        self.known.island.corner_radius = radius;
        self.changes += 1;
        self.send(Box::new(move |source| write(source, |now| put_back(now, &look), radius).map(|()| None)), cx);
        self.fill(window, cx);
        self.reload(cx);
        cx.notify();
    }

    pub(super) fn themes(&self, theme: &Theme, window: &Window, cx: &Context<Self>) -> AnyElement {
        let lang = theme.lang;
        let look = &self.known.look.shown;
        let fonts = &self.known.facts.fonts;
        let worn = PRESETS.iter().find(|preset| look.wears(preset));
        let cards = PRESETS.iter().map(|preset| {
            let this = cx.weak_entity();
            let colors = Colors { base: preset.base.unwrap_or(USUAL.base), accent: preset.accent.unwrap_or(USUAL.accent) };
            div().min_w_0().child(LookCard::new(preset.id, say(preset.name, lang), colors)
                .family(preset.face.family(fonts))
                .radius(preset.radius as f32)
                .picked(worn.is_some_and(|worn| worn.id == preset.id))
                .on_press(move |window, cx| {
                    let _ = this.update(cx, |this, cx| this.put_on(preset, window, cx));
                }))
        });
        let undo = self.worn.is_some().then(|| {
            let this = cx.weak_entity();
            Button::new("undo-theme", Word::UndoSetting.shared(lang)).icon("undo-2").style(ButtonStyle::Ghost).size(Size::S).on_press(move |window, cx| {
                let _ = this.update(cx, |this, cx| this.take_off(window, cx));
            })
        });
        let own = worn.is_none().then(|| Text::plain("own", Word::ThemesOwn.shared(lang)).size(Size::S).paint(Tone::Dim));
        let head = div().w_full().min_h(theme.control_height(Size::S)).flex().items_center().gap(theme.space(Size::M)).px(theme.space(Size::Xs))
            .child(Text::plain("themes", Word::Themes.shared(lang)).size(Size::S).paint(Tone::Dim))
            .children(own)
            .child(div().flex_1())
            .children(undo);
        div().w_full().flex().flex_col().gap(theme.space(Size::Xs)).child(head)
            .child(div().id("theme-cards").role(Role::RadioGroup).aria_label(Word::Themes.shared(lang)).w_full().grid().grid_cols(columns(window)).gap(theme.space(Size::Xs)).children(cards))
            .into_any_element()
    }
}
