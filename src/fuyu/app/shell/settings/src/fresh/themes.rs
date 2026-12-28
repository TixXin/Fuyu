use std::rc::Rc;

use app_kit::{
    Lang, Look, Size, Spec, Theme, Tone,
    look_card::{Colors, LookCard, LookWall, Pane},
    side_shell::SideShell,
    text::Text,
};
use app_shell_core::settings::{FadePreset, LookSettings, Material, PRESETS, Preset};
use gpui::{AnyElement, App, Context, Hsla, IntoElement, ParentElement, SharedString, Styled, Window, div, rgb};

use super::{FreshSettings, kept::read, undo::UndoOf};
use crate::{Source, Word, look::{FADES, MATERIALS}, row::{Say, say}};

const FADE_TITLE: Say = ("渐透", "Fade");
const FADE_TIP: Say = ("靠屏幕边的一头是实的，往外慢慢透出后面", "Solid at the screen edge, and shows more of what is behind further out");
const LIGHT: u32 = 0xf2_f2f5;
const USUAL: Colors = Colors { base: 0x03_0303, accent: 0x74_d6ff };

pub(super) struct Worn(LookSettings);

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Dress {
    Colors(&'static Preset),
    Material(Material),
    Fade(FadePreset),
}

impl Dress {
    fn put_on(self, look: &mut LookSettings) {
        match self {
            Self::Colors(preset) => look.wear(preset),
            Self::Material(material) => look.put_on(material),
            Self::Fade(preset) => look.fade_like(preset),
        }
    }

    fn is_on(self, look: &LookSettings) -> bool {
        match self {
            Self::Colors(preset) => look.wears(preset),
            Self::Material(material) => look.material() == material,
            Self::Fade(preset) => look.fades_like(preset),
        }
    }

    pub(super) fn name(self, lang: Lang) -> SharedString {
        match self {
            Self::Colors(preset) => say(preset.name, lang),
            Self::Material(material) => named(&MATERIALS, material, lang),
            Self::Fade(preset) => named(&FADES, preset, lang),
        }
    }
}

fn named<T: Copy + PartialEq>(all: &[(T, Say)], one: T, lang: Lang) -> SharedString {
    all.iter().find(|(id, _)| *id == one).map_or_else(SharedString::default, |(_, name)| say(*name, lang))
}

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
    now.material = before.material;
    now.opacity = before.opacity;
    now.fade = before.fade;
    now.fade_start = before.fade_start;
    now.fade_end = before.fade_end;
    now.fade_floor = before.fade_floor;
    now.fade_curve = before.fade_curve;
}

fn columns(window: &Window) -> u16 {
    let one = f32::from(window.rem_size()) / 16.0;
    let wide = f32::from(window.viewport_size().width) / one;
    let sheet = if wide < 712.0 { wide - SideShell::RAIL } else { wide - SideShell::SIDE };
    match (sheet - SideShell::INSET * 2.0).min(super::body::FORM_WIDTH) {
        wide if wide >= 660.0 => 6,
        wide if wide >= 460.0 => 4,
        wide if wide >= 340.0 => 3,
        _ => 2,
    }
}

impl FreshSettings {
    fn put_on(&mut self, dress: Dress, window: &mut Window, cx: &mut Context<Self>) {
        let before = Worn(self.known.look.shown.clone());
        if dress.is_on(&before.0) {
            return;
        }
        dress.put_on(&mut self.known.look.shown);
        self.worn.push(before);
        let extra = self.worn.len().saturating_sub(super::undo::MOST);
        self.worn.drain(..extra);
        self.appearance.set_all_aside();
        self.can_undo(UndoOf::Theme);
        self.changes += 1;
        self.problem = None;
        self.send(Box::new(move |source| write(source, |look| dress.put_on(look)).map(|()| None)), cx);
        self.fill(window, cx);
        self.reload(cx);
        cx.notify();
    }

    fn try_on(&mut self, dress: Dress, over: bool, cx: &mut Context<Self>) {
        let next = if over { Some(dress) } else { self.tried.filter(|tried| *tried != dress) };
        self.show_tried(next, cx);
    }

    pub(super) fn show_tried(&mut self, next: Option<Dress>, cx: &mut Context<Self>) {
        if self.tried != next {
            self.tried = next;
            cx.notify();
        }
    }

    pub(super) fn picture_look(&self) -> LookSettings {
        let mut look = self.known.look.shown.clone();
        if let Some(tried) = self.tried {
            tried.put_on(&mut look);
        }
        look
    }

    pub(super) fn picture_theme(&self, cx: &App) -> Rc<Theme> {
        let around = Theme::of(cx);
        let look = self.picture_look();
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
            let colors = Colors { base: preset.base.unwrap_or(USUAL.base), accent: preset.accent.unwrap_or(USUAL.accent) };
            let card = LookCard::new(preset.id, say(preset.name, lang), colors).picked(worn.is_some_and(|worn| worn.id == preset.id));
            Self::dressing(card, Dress::Colors(preset), cx)
        });
        let tip = if worn.is_none() { Word::ThemesOwn } else { Word::ThemesTip };
        let (materials, fades) = (self.materials(theme, window, cx), self.fades(theme, window, cx));
        let own = !FadePreset::ALL.into_iter().any(|preset| look.fades_like(preset));
        let fade_tip = if own { Word::ThemesOwn.shared(lang) } else { say(FADE_TIP, lang) };
        div().w_full().flex().flex_col().gap(theme.space(Size::Xs))
            .child(head("materials", Word::Materials.shared(lang), Word::MaterialsTip.shared(lang), theme)).child(div().w_full().pb(theme.space(Size::M)).child(materials))
            .child(head("themes", Word::Themes.shared(lang), tip.shared(lang), theme))
            .child(div().w_full().pb(theme.space(Size::M)).child(LookWall::new("theme-cards", Word::Themes.shared(lang), columns(window)).cards(cards)))
            .child(head("fades", say(FADE_TITLE, lang), fade_tip, theme)).child(fades)
            .into_any_element()
    }

    fn dressing(card: LookCard, dress: Dress, cx: &Context<Self>) -> LookCard {
        let (this, tried) = (cx.weak_entity(), cx.weak_entity());
        card.on_hover(move |over, _, cx| {
            let _ = tried.update(cx, |this, cx| this.try_on(dress, over, cx));
        }).on_press(move |window, cx| {
            let _ = this.update(cx, |this, cx| this.put_on(dress, window, cx));
        })
    }

    fn island_colors(&self, theme: &Theme) -> Colors {
        let look = &self.known.look.shown;
        let usual = if look.is_dark(theme.look == Look::Dark) { USUAL.base } else { LIGHT };
        Colors { base: look.base.unwrap_or(usual), accent: look.accent.unwrap_or(USUAL.accent) }
    }

    fn fades(&self, theme: &Theme, window: &Window, cx: &Context<Self>) -> LookWall {
        let look = &self.known.look.shown;
        let colors = self.island_colors(theme);
        let cards = FadePreset::ALL.into_iter().map(|preset| {
            let dress = Dress::Fade(preset);
            let mut tried = look.clone();
            tried.fade_like(preset);
            let seen = tried.see_through();
            let base: Hsla = rgb(colors.base).into();
            let fade = seen.fade.map_or_else(|| vec![(0.0, base.opacity(seen.ground as f32)), (1.0, base.opacity(seen.ground as f32))], |fade| {
                fade.stops().into_iter().map(|(at, faded)| (at as f32, base.opacity(fade.opacity(faded) as f32))).collect()
            });
            let pane = Pane { wall: self.stage.wall_picture(), behind: self.stage.mist(seen.material), opacity: 1.0, rim: false, fade };
            let id = format!("fade-{}", preset.id());
            Self::dressing(LookCard::new(id, dress.name(theme.lang), colors).picked(dress.is_on(look)).pane(pane), dress, cx)
        });
        LookWall::new("fade-cards", say(FADE_TITLE, theme.lang), if columns(window) >= 4 { 4 } else { 2 }).cards(cards)
    }

    fn materials(&self, theme: &Theme, window: &Window, cx: &Context<Self>) -> LookWall {
        let colors = self.island_colors(theme);
        let now = self.known.look.shown.material();
        let cards = Material::ALL.into_iter().map(|material| {
            let dress = Dress::Material(material);
            let card = LookCard::new(material.id(), dress.name(theme.lang), colors).picked(material == now).pane(Pane {
                wall: self.stage.wall_picture(),
                behind: self.stage.mist(material),
                opacity: material.usual_opacity() as f32,
                rim: material == Material::Liquid,
                fade: Vec::new(),
            });
            Self::dressing(card, dress, cx)
        });
        let columns = columns(window);
        LookWall::new("material-cards", Word::Materials.shared(theme.lang), if columns >= 6 { 5 } else { columns.min(3) }).cards(cards)
    }
}

fn head(id: &'static str, title: SharedString, tip: SharedString, theme: &Theme) -> impl IntoElement {
    div().w_full().min_h(theme.control_height(Size::S)).flex().items_center().gap(theme.space(Size::M)).px(theme.space(Size::Xs))
        .child(Text::plain(id, title).size(Size::S).bold(true))
        .child(div().flex_1().min_w_0().child(Text::plain("tip", tip).size(Size::S).paint(Tone::Dim).lines(1)))
}
