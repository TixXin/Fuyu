use std::rc::Rc;

use app_kit::{
    Look, Size, Spec, Theme, Tone,
    look_card::{Colors, LookCard, LookWall},
    side_shell::SideShell,
    text::Text,
};
use app_shell_core::settings::{LookSettings, PRESETS, Preset};
use gpui::{AnyElement, App, Context, IntoElement, ParentElement, Styled, Window, div};

use super::{FreshSettings, kept::read, undo::UndoOf};
use crate::{Source, Word, row::say};

const USUAL: Colors = Colors { base: 0x03_0303, accent: 0x74_d6ff };

pub(super) struct Worn(LookSettings);

fn write(source: &dyn Source, look: impl FnOnce(&mut LookSettings)) -> Result<(), String> {
    let mut now = read(source.look())?;
    look(&mut now);
    source.set_look(&now).map(|_| ())
}

fn put_back(now: &mut LookSettings, before: &LookSettings) {
    now.shade = before.shade;
    now.accent_from_system = before.accent_from_system;
    now.accent = before.accent;
    now.base = before.base;
    now.ink = before.ink;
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
        let before = Worn(self.known.look.shown.clone());
        if before.0.wears(preset) {
            return;
        }
        self.known.look.shown.wear(preset);
        self.worn.push(before);
        let extra = self.worn.len().saturating_sub(super::undo::MOST);
        self.worn.drain(..extra);
        self.appearance.set_all_aside();
        self.can_undo(UndoOf::Theme);
        self.changes += 1;
        self.problem = None;
        self.send(Box::new(move |source| write(source, |look| look.wear(preset)).map(|()| None)), cx);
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
        cx.notify();
    }

    pub(super) fn picture_theme(&self, cx: &App) -> Rc<Theme> {
        let around = Theme::of(cx);
        let mut look = self.known.look.shown.clone();
        if let Some(tried) = self.tried {
            look.wear(tried);
        }
        let face = look.face.family(&self.known.facts.fonts).map(str::to_owned);
        Rc::new(Theme::new(&Spec {
            look: if look.is_dark(around.look == Look::Dark) { Look::Dark } else { Look::Light },
            lang: around.lang,
            base: look.base,
            ink: look.ink,
            accent: self.appearance.system_accent().filter(|_| look.accent_from_system).or(look.accent),
            font: look.font.or(face).map(Into::into),
            font_scale: around.font_scale,
            zone: around.zone.clone(),
            contrast: around.contrast,
            ..Spec::default()
        }))
    }

    pub(super) fn take_off(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Worn(look)) = self.worn.pop() else { return };
        put_back(&mut self.known.look.shown, &look);
        self.changes += 1;
        self.send(Box::new(move |source| write(source, |now| put_back(now, &look)).map(|()| None)), cx);
        self.fill(window, cx);
        self.reload(cx);
        cx.notify();
    }

    pub(super) fn themes(&self, theme: &Theme, window: &Window, cx: &Context<Self>) -> AnyElement {
        let lang = theme.lang;
        let look = &self.known.look.shown;
        let worn = PRESETS.iter().find(|preset| look.wears(preset));
        let cards = PRESETS.iter().map(|preset| {
            let (this, tried) = (cx.weak_entity(), cx.weak_entity());
            let colors = Colors { base: preset.base.unwrap_or(USUAL.base), accent: preset.accent.unwrap_or(USUAL.accent) };
            LookCard::new(preset.id, say(preset.name, lang), colors)
                .picked(worn.is_some_and(|worn| worn.id == preset.id))
                .on_hover(move |over, _, cx| {
                    let _ = tried.update(cx, |this, cx| this.try_on(preset, over, cx));
                })
                .on_press(move |window, cx| {
                    let _ = this.update(cx, |this, cx| this.put_on(preset, window, cx));
                })
        });
        let tip = if worn.is_none() { Word::ThemesOwn } else { Word::ThemesTip };
        let tip = Text::plain("tip", tip.shared(lang)).size(Size::S).paint(Tone::Dim).lines(1);
        let head = div().w_full().min_h(theme.control_height(Size::S)).flex().items_center().gap(theme.space(Size::M)).px(theme.space(Size::Xs))
            .child(Text::plain("themes", Word::Themes.shared(lang)).size(Size::S).bold(true))
            .child(div().flex_1().min_w_0().child(tip));
        div().w_full().flex().flex_col().gap(theme.space(Size::Xs)).child(head)
            .child(LookWall::new("theme-cards", Word::Themes.shared(lang), columns(window)).cards(cards))
            .into_any_element()
    }
}
