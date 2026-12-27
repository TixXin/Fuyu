use std::rc::Rc;

use app_kit::{
    Look, Size, Spec, Theme, Tone,
    button::Button,
    look_card::{Colors, LookCard, LookWall},
    side_shell::SideShell,
    text::Text,
};
use app_shell_core::settings::{LookSettings, PRESETS, Preset, Shade};
use gpui::{AnyElement, App, Context, IntoElement, ParentElement, Styled, Window, div};

use super::{FreshSettings, kept::read, undo::UndoOf};
use crate::{Source, Word, row::say};

const USUAL: Colors = Colors { base: 0x03_0303, accent: 0x74_d6ff };

pub(super) struct Worn {
    look: LookSettings,
    radius: f64,
}

fn write(source: &dyn Source, look: impl FnOnce(&mut LookSettings), radius: f64) -> Result<(), String> {
    let (mut now, mut island) = (read(source.look())?, read(source.island())?);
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
        self.worn.push(before);
        let extra = self.worn.len().saturating_sub(super::undo::MOST);
        self.worn.drain(..extra);
        self.appearance.set_all_aside();
        self.can_undo(UndoOf::Theme);
        self.changes += 1;
        self.problem = None;
        self.send(Box::new(move |source| write(source, |look| look.wear(preset), preset.radius).map(|()| None)), cx);
        self.fill(window, cx);
        self.reload(cx);
        cx.notify();
    }

    fn try_on(&mut self, preset: &'static Preset, over: bool, cx: &mut Context<Self>) {
        let next = if over { Some(preset) } else { self.tried.filter(|tried| tried.id != preset.id) };
        self.show_tried(next, cx);
    }

    pub(super) fn show_tried(&mut self, next: Option<&'static Preset>, cx: &mut Context<Self>) {
        if self.tried == next {
            return;
        }
        self.tried = next;
        self.stage.try_corner(next.map(|preset| preset.radius), cx);
        cx.notify();
    }

    pub(super) fn picture_theme(&self, cx: &App) -> Rc<Theme> {
        let around = Theme::of(cx);
        let tried = self.tried.filter(|_| self.at == crate::pages::LOOK);
        let Some(preset) = tried.or_else(|| PRESETS.iter().find(|preset| self.known.look.shown.wears(preset))) else { return around };
        Rc::new(Theme::new(&Spec {
            look: if preset.shade == Shade::Light { Look::Light } else { Look::Dark },
            lang: around.lang,
            base: preset.base,
            accent: preset.accent,
            font: preset.face.family(&self.known.facts.fonts).map(Into::into),
            font_scale: around.font_scale,
            zone: around.zone.clone(),
            contrast: around.contrast,
            ..Spec::default()
        }))
    }

    fn take_off(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Worn { look, radius }) = self.worn.pop() else { return };
        put_back(&mut self.known.look.shown, &look);
        self.known.island.corner_radius = radius;
        self.changes += 1;
        self.send(Box::new(move |source| write(source, |now| put_back(now, &look), radius).map(|()| None)), cx);
        self.fill(window, cx);
        self.reload(cx);
        cx.notify();
    }

    pub(super) fn theme_feedback(&self, theme: &Theme, cx: &Context<Self>) -> Option<AnyElement> {
        let keys = self.undo_keys(UndoOf::Theme, cx);
        if self.worn.is_empty() || keys.is_empty() {
            return None;
        }
        let this = cx.weak_entity();
        let undo = Button::undo("undo-theme", Word::UndoSetting.shared(theme.lang), keys).on_press(move |window, cx| {
            let _ = this.update(cx, |this, cx| {
                this.take_off(window, cx);
                this.undid(UndoOf::Theme);
            });
        });
        let message = format!("{} · {}", Word::Themes.text(theme.lang), Word::SavedSetting.text(theme.lang));
        Some(super::body::said("theme-feedback", message.into(), Some(undo), theme))
    }

    pub(super) fn themes(&self, theme: &Theme, window: &Window, cx: &Context<Self>) -> AnyElement {
        let lang = theme.lang;
        let look = &self.known.look.shown;
        let fonts = &self.known.facts.fonts;
        let worn = PRESETS.iter().find(|preset| look.wears(preset));
        let cards = PRESETS.iter().map(|preset| {
            let (this, tried) = (cx.weak_entity(), cx.weak_entity());
            let colors = Colors { base: preset.base.unwrap_or(USUAL.base), accent: preset.accent.unwrap_or(USUAL.accent) };
            LookCard::new(preset.id, say(preset.name, lang), colors)
                .family(preset.face.family(fonts))
                .radius(preset.radius as f32)
                .picked(worn.is_some_and(|worn| worn.id == preset.id))
                .on_hover(move |over, _, cx| {
                    let _ = tried.update(cx, |this, cx| this.try_on(preset, over, cx));
                })
                .on_press(move |window, cx| {
                    let _ = this.update(cx, |this, cx| this.put_on(preset, window, cx));
                })
        });
        let own = worn.is_none().then(|| Text::plain("own", Word::ThemesOwn.shared(lang)).size(Size::S).paint(Tone::Dim));
        let head = div().w_full().min_h(theme.control_height(Size::S)).flex().items_center().gap(theme.space(Size::M)).px(theme.space(Size::Xs))
            .child(Text::plain("themes", Word::Themes.shared(lang)).size(Size::S).bold(true))
            .children(own);
        div().w_full().flex().flex_col().gap(theme.space(Size::Xs)).child(head)
            .child(LookWall::new("theme-cards", Word::Themes.shared(lang), columns(window)).cards(cards))
            .into_any_element()
    }
}
