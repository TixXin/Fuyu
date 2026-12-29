mod receipt;
mod reveal;

use std::rc::Rc;

use app_kit::{
    Lang, Look, Size, Spec, Theme, Tone,
    button::Button,
    look_card::{Colors, LookCard, LookWall, Pane},
    side_shell::SideShell,
    text::Text,
};
use app_shell_core::settings::{FadePreset, LookSettings, Material, PRESETS};
use gpui::{AnyElement, App, Context, Hsla, InteractiveElement, IntoElement, ParentElement, Role, SharedString, StatefulInteractiveElement, Styled, Window, div, rgb};

use super::{FreshSettings, pages};
pub(super) use receipt::{History, View};
pub(super) use crate::desk::theme_edit::Dress;
use crate::{Word, look::{FADES, MATERIALS}, row::{Say, say}};

const FADE_TIP: Say = ("靠屏幕边的一头是实的，往外慢慢透出后面", "Solid at the screen edge, and shows more of what is behind further out");
const LIGHT: u32 = 0xf2_f2f5;
const USUAL: Colors = Colors { base: 0x03_0303, accent: 0x74_d6ff };

impl Dress {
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
    fn try_on(&mut self, dress: Dress, over: bool, cx: &mut Context<Self>) {
        let next = if over { Some(dress) } else { self.tried.filter(|tried| *tried != dress) };
        self.show_tried(next, cx);
    }

    pub(super) fn show_tried(&mut self, next: Option<Dress>, cx: &mut Context<Self>) {
        if self.tried != next {
            self.tried = next;
            self.preview_corner(cx);
            cx.notify();
        }
    }

    fn preview_corner(&self, cx: &mut Context<Self>) {
        if self.at == crate::pages::LOOK || pages::is_deep(&self.at) {
            let radius = self.tried.and_then(Dress::style).map(|(_, radius)| radius)
                .or(self.known.theme.radius);
            self.stage.try_corner(radius, cx);
        }
    }

    pub(super) fn picture_look(&self) -> LookSettings {
        let mut look = if self.at == crate::pages::LOOK || pages::is_deep(&self.at) {
            self.known.theme.shown.clone()
        } else {
            self.known.look.shown.clone()
        };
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

    fn wears(&self, dress: Dress) -> bool {
        self.known.theme.latest.as_ref().is_ok_and(|snapshot| snapshot.wears(dress))
    }

    fn theme_reload(&self, word: Word, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let this = cx.weak_entity();
        let lang = theme.lang;
        let reload = Button::new("reload-theme", Word::ReadAgain.shared(lang))
            .name(Word::ThemeReload.shared(lang)).size(Size::S).on_press(move |_, cx| {
                let _ = this.update(cx, |this, cx| {
                    this.show_tried(None, cx);
                    this.reload(cx);
                    cx.notify();
                });
            });
        div().id("theme-warning").role(Role::Status).aria_label(word.shared(lang))
            .w_full().flex().items_center().gap(theme.space(Size::S))
            .child(div().flex_1().min_w_0().child(Text::plain("theme-message", word.shared(lang)).size(Size::S).lines(2)))
            .child(reload).into_any_element()
    }

    fn colors(&self, most: usize, theme: &Theme, window: &Window, cx: &Context<Self>) -> LookWall {
        let worn = PRESETS.iter().position(|preset| self.wears(Dress::Colors(preset)));
        let mut shown: Vec<_> = PRESETS.iter().enumerate().take(most).collect();
        if let Some(at) = worn.filter(|at| *at >= most) && let Some(last) = shown.last_mut() {
            *last = (at, &PRESETS[at]);
        }
        let cards = shown.into_iter().map(|(at, preset)| {
            let colors = Colors { base: preset.base.unwrap_or(USUAL.base), accent: preset.accent.unwrap_or(USUAL.accent) };
            let dress = Dress::Colors(preset);
            let mut card = LookCard::new(preset.id, say(preset.name, theme.lang), colors).picked(worn == Some(at));
            if let Some((face, radius)) = dress.style() {
                card = card.radius(radius as f32).family(face.family(&self.known.facts.fonts));
            }
            Self::dressing(card, dress, cx)
        });
        LookWall::new("theme-cards", Word::Themes.shared(theme.lang), columns(window)).cards(cards)
    }

    pub(super) fn themes(&self, theme: &Theme, window: &Window, cx: &Context<Self>) -> AnyElement {
        let lang = theme.lang;
        self.refresh_theme(cx);
        if let Err(error) = self.known.theme.latest {
            return self.theme_reload(self.theme_notice().unwrap_or_else(|| receipt::why(error, false)), theme, cx);
        }
        let reveal = self.worn.reveal.take();
        let is_faded = FadePreset::ALL.into_iter().any(|preset| self.wears(Dress::Fade(preset)));
        let parts = [
            (pages::MATERIAL, Word::Materials, Word::MaterialsTip.shared(lang)),
            (pages::COLORS, Word::Themes, Word::ThemeIncludes.shared(lang)),
            (pages::FADE, Word::TabFade, if is_faded { say(FADE_TIP, lang) } else { Word::ThemesOwn.shared(lang) }),
        ];
        let is_deep = pages::is_deep(&self.at);
        let most = if is_deep { PRESETS.len() } else { columns(window).into() };
        let parts = parts.into_iter().filter(|(page, ..)| !is_deep || self.at == *page).map(|(page, title, tip)| {
            let wall = match page {
                pages::MATERIAL => self.materials(theme, window, cx),
                pages::COLORS => self.colors(most, theme, window, cx),
                _ => self.fades(theme, window, cx),
            };
            let title = title.shared(lang);
            let head = if is_deep { self.deep_head(title, tip, theme, cx) } else {
                let more = self.more(page, &title, lang, cx);
                head(page, title, tip, more, theme).into_any_element()
            };
            let group = div().w_full().flex().flex_col().gap(theme.space(Size::Xs)).child(head).child(wall);
            self.reveal_card(group, reveal, page, theme, window)
        });
        div().w_full().flex().flex_col().gap(theme.space(Size::L)).children(parts).into_any_element()
    }

    fn dressing(card: LookCard, dress: Dress, cx: &Context<Self>) -> LookCard {
        let (this, tried) = (cx.weak_entity(), cx.weak_entity());
        card.on_hover(move |over, window, cx| {
            let _ = tried.update(cx, |this, cx| {
                if over && window.last_input_was_keyboard() {
                    this.worn.reveal.set(Some(dress));
                }
                this.try_on(dress, over, cx);
            });
        }).on_press(move |window, cx| {
            let _ = this.update(cx, |this, cx| this.put_on(dress, window, cx));
        })
    }

    fn island_colors(&self, theme: &Theme) -> Colors {
        let look = &self.known.theme.shown;
        let usual = if look.is_dark(theme.look == Look::Dark) { USUAL.base } else { LIGHT };
        Colors { base: look.base.unwrap_or(usual), accent: look.accent.unwrap_or(USUAL.accent) }
    }

    fn fades(&self, theme: &Theme, window: &Window, cx: &Context<Self>) -> LookWall {
        let look = &self.known.theme.shown;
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
            Self::dressing(LookCard::new(id, dress.name(theme.lang), colors).picked(self.wears(dress)).pane(pane), dress, cx)
        });
        LookWall::new("fade-cards", Word::TabFade.shared(theme.lang), reveal::across(pages::FADE, window)).cards(cards)
    }

    fn materials(&self, theme: &Theme, window: &Window, cx: &Context<Self>) -> LookWall {
        let colors = self.island_colors(theme);
        let cards = Material::ALL.into_iter().map(|material| {
            let dress = Dress::Material(material);
            let card = LookCard::new(material.id(), dress.name(theme.lang), colors).picked(self.wears(dress)).pane(Pane {
                wall: self.stage.wall_picture(),
                behind: self.stage.mist(material),
                opacity: material.usual_opacity() as f32,
                rim: material == Material::Liquid,
                fade: Vec::new(),
            });
            Self::dressing(card, dress, cx)
        });
        LookWall::new("material-cards", Word::Materials.shared(theme.lang), reveal::across(pages::MATERIAL, window)).cards(cards)
    }
}

fn head(id: &'static str, title: SharedString, tip: SharedString, more: Button, theme: &Theme) -> impl IntoElement {
    div().id(id).w_full().min_h(theme.control_height(Size::S)).flex().items_center().gap(theme.space(Size::M)).px(theme.space(Size::Xs))
        .child(Text::plain("title", title).size(Size::S).bold(true))
        .child(div().flex_1().min_w_0().child(Text::plain("tip", tip).size(Size::S).paint(Tone::Dim).lines(1)))
        .child(div().flex_none().child(more))
}
