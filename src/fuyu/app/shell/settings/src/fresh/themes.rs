use std::rc::Rc;

use app_kit::{
    Lang, Look, Size, Spec, Theme, Tone,
    button::Button,
    look_card::{Colors, LookCard, LookWall, Pane},
    side_shell::SideShell,
    text::Text,
    tab_pill::TabPill,
};
use app_shell_core::settings::{FadePreset, LookSettings, Material, PRESETS, Preset};
use gpui::{AnyElement, App, Context, Hsla, InteractiveElement, IntoElement, ParentElement, SharedString, Styled, Window, div, rgb};

use super::{FreshSettings, pages, kept::read, undo::UndoOf};
use crate::{Source, Word, look::{FADES, MATERIALS}, row::{Say, say}};

const FADE_TIP: Say = ("靠屏幕边的一头是实的，往外慢慢透出后面", "Solid at the screen edge, and shows more of what is behind further out");
const LEAD: Say = ("展开后的材质，没单独设过的都跟着它", "Used when open, and by the others unless set on their own");
const PEEK_FOLLOWS: Say = ("小卡片现在跟展开后一样", "The small card is the same as when open");
const PEEK_OWN: Say = ("小卡片单独设置中，选跟展开后一样的就改回去", "The small card has its own. Pick the open one to follow again");
const CLOSED_FOLLOWS: Say = ("收起时跟展开后一样，带刘海的屏幕固定纯黑", "Closed is the same as when open. Always black on a notch screen");
const CLOSED_OWN: Say = ("收起时单独设置中，带刘海的屏幕固定纯黑", "Closed has its own. Always black on a notch screen");
const LIGHT: u32 = 0xf2_f2f5;
const USUAL: Colors = Colors { base: 0x03_0303, accent: 0x74_d6ff };

pub(super) struct Worn(LookSettings);

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) enum Side {
    #[default]
    Open,
    Peek,
    Closed,
}

impl Side {
    const ALL: [(Self, &str, Say); 3] = [
        (Self::Open, "open", ("展开后", "When open")),
        (Self::Peek, "peek", ("小卡片", "Small card")),
        (Self::Closed, "closed", ("收起时", "When closed")),
    ];

    fn dress(self, material: Material) -> Dress {
        match self {
            Self::Open => Dress::Material(material),
            Self::Peek => Dress::Peek(material),
            Self::Closed => Dress::Closed(material),
        }
    }

    fn own(self, look: &LookSettings) -> Option<Material> {
        let chosen = match self {
            Self::Open => None,
            Self::Peek => look.peek_material,
            Self::Closed => look.closed_material,
        };
        chosen.filter(|chosen| *chosen != look.material())
    }
}

fn apart(look: &LookSettings, material: Material) -> Option<Material> {
    (material != look.material()).then_some(material)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Dress {
    Colors(&'static Preset),
    Material(Material),
    Closed(Material),
    Peek(Material),
    Fade(FadePreset),
}

impl Dress {
    fn put_on(self, look: &mut LookSettings) {
        match self {
            Self::Colors(preset) => look.wear(preset),
            Self::Material(material) => look.put_on(material),
            Self::Closed(material) => look.closed_material = apart(look, material),
            Self::Peek(material) => look.peek_material = apart(look, material),
            Self::Fade(preset) => look.fade_like(preset),
        }
    }

    fn is_on(self, look: &LookSettings) -> bool {
        match self {
            Self::Colors(preset) => look.wears(preset),
            Self::Material(material) => look.material() == material,
            Self::Closed(material) => Side::Closed.own(look) == apart(look, material),
            Self::Peek(material) => Side::Peek.own(look) == apart(look, material),
            Self::Fade(preset) => look.fades_like(preset),
        }
    }

    pub(super) fn name(self, lang: Lang) -> SharedString {
        match self {
            Self::Colors(preset) => say(preset.name, lang),
            Self::Material(material) | Self::Closed(material) | Self::Peek(material) => named(&MATERIALS, material, lang),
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
    now.closed_material = before.closed_material;
    now.peek_material = before.peek_material;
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

    fn change_side(&mut self, side: Side, window: &mut Window, cx: &mut Context<Self>) {
        self.stage.side = side;
        self.show_stage(side == Side::Open, window, cx);
        if side == Side::Peek {
            self.show_stage_peek(window, cx);
        }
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

    fn colors(&self, most: usize, theme: &Theme, window: &Window, cx: &Context<Self>) -> LookWall {
        let look = &self.known.look.shown;
        let worn = PRESETS.iter().position(|preset| look.wears(preset));
        let mut shown: Vec<_> = PRESETS.iter().enumerate().take(most).collect();
        if let Some(at) = worn.filter(|at| *at >= most) && let Some(last) = shown.last_mut() {
            *last = (at, &PRESETS[at]);
        }
        let cards = shown.into_iter().map(|(at, preset)| {
            let colors = Colors { base: preset.base.unwrap_or(USUAL.base), accent: preset.accent.unwrap_or(USUAL.accent) };
            Self::dressing(LookCard::new(preset.id, say(preset.name, theme.lang), colors).picked(worn == Some(at)), Dress::Colors(preset), cx)
        });
        LookWall::new("theme-cards", Word::Themes.shared(theme.lang), columns(window)).cards(cards)
    }

    pub(super) fn themes(&self, theme: &Theme, window: &Window, cx: &Context<Self>) -> AnyElement {
        let lang = theme.lang;
        let look = &self.known.look.shown;
        let is_worn = PRESETS.iter().any(|preset| look.wears(preset));
        let is_faded = FadePreset::ALL.into_iter().any(|preset| look.fades_like(preset));
        let parts = [
            (pages::MATERIAL, Word::Materials, self.material_tip(lang)),
            (pages::COLORS, Word::Themes, if is_worn { Word::ThemesTip } else { Word::ThemesOwn }.shared(lang)),
            (pages::FADE, Word::TabFade, if is_faded { say(FADE_TIP, lang) } else { Word::ThemesOwn.shared(lang) }),
        ];
        let is_deep = pages::is_deep(&self.at);
        let most = if is_deep { PRESETS.len() } else { columns(window).into() };
        let parts = parts.into_iter().filter(|(page, ..)| !is_deep || self.at == *page).map(|(page, title, tip)| {
            let wall = match page {
                pages::MATERIAL => self.materials(theme, window, cx),
                pages::COLORS => self.colors(most, theme, window, cx).into_any_element(),
                _ => self.fades(theme, window, cx).into_any_element(),
            };
            let title = title.shared(lang);
            let head = if is_deep { self.deep_head(title, tip, theme, cx) } else {
                let more = self.more(page, &title, lang, cx);
                head(page, title, tip, more, theme).into_any_element()
            };
            div().w_full().flex().flex_col().gap(theme.space(Size::Xs)).child(head).child(wall)
        });
        div().w_full().flex().flex_col().gap(theme.space(Size::L)).children(parts).into_any_element()
    }

    fn dressing(card: LookCard, dress: Dress, cx: &Context<Self>) -> LookCard {
        let (this, tried) = (cx.weak_entity(), cx.weak_entity());
        card.on_hover(move |over, _, cx| {
            let _ = tried.update(cx, |this, cx| this.try_on(dress, over, cx));
        }).on_press(move |window, cx| {
            let _ = this.update(cx, |this, cx| this.put_on(dress, window, cx));
        })
    }

    fn fades(&self, theme: &Theme, window: &Window, cx: &Context<Self>) -> LookWall {
        let look = &self.known.look.shown;
        let colors = island_colors(&self.known.look.shown, theme);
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
        LookWall::new("fade-cards", Word::TabFade.shared(theme.lang), if columns(window) >= 4 { 4 } else { 2 }).cards(cards)
    }

    fn materials(&self, theme: &Theme, window: &Window, cx: &Context<Self>) -> AnyElement {
        let colors = island_colors(&self.known.look.shown, theme);
        let lang = theme.lang;
        let side = self.stage.side;
        let look = &self.known.look.shown;
        let own = side.own(look);
        let now = own.unwrap_or_else(|| look.material());
        let cards = Material::ALL.into_iter().map(|material| {
            let dress = side.dress(material);
            let card = LookCard::new(material.id(), dress.name(lang), colors).picked(material == now).pane(Pane {
                wall: self.stage.wall_picture(),
                behind: self.stage.mist(material),
                opacity: material.usual_opacity() as f32,
                rim: material == Material::Liquid,
                fade: Vec::new(),
            });
            Self::dressing(card, dress, cx)
        });
        let columns = columns(window);
        let wall = LookWall::new("material-cards", Word::Materials.shared(lang), if columns >= 6 { 5 } else { columns.min(3) }).cards(cards);
        wall.into_any_element()
    }

    fn material_tip(&self, lang: Lang) -> SharedString {
        let side = self.stage.side;
        let has_own = side.own(&self.known.look.shown).is_some();
        say(match (side, has_own) {
            (Side::Open, _) => LEAD,
            (Side::Peek, false) => PEEK_FOLLOWS,
            (Side::Peek, true) => PEEK_OWN,
            (Side::Closed, false) => CLOSED_FOLLOWS,
            (Side::Closed, true) => CLOSED_OWN,
        }, lang)
    }

    pub(super) fn side_pill(&self, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let lang = theme.lang;
        let this = cx.weak_entity();
        let side = self.stage.side;
        let mut pill = TabPill::new("material-side", Word::Materials.shared(lang)).icons(false).small();
        for (one, id, name) in Side::ALL {
            pill = pill.tab(id, say(name, lang), "circle");
            if one == side {
                pill = pill.picked(id);
            }
        }
        let pill = pill.on_pick(move |picked, window, cx| {
            let found = Side::ALL.into_iter().find(|(_, id, _)| picked.as_ref() == *id);
            if let Some((side, ..)) = found {
                let _ = this.update(cx, |this, cx| this.change_side(side, window, cx));
            }
        });
        div().flex().items_center().gap(theme.space(Size::S)).pl(theme.space(Size::M))
            .child(Text::plain("side-label", Word::Materials.shared(lang)).size(Size::S).paint(Tone::Dim))
            .child(pill)
            .into_any_element()
    }
}

pub(super) fn island_colors(look: &LookSettings, theme: &Theme) -> Colors {
    let usual = if look.is_dark(theme.look == Look::Dark) { USUAL.base } else { LIGHT };
    Colors { base: look.base.unwrap_or(usual), accent: look.accent.unwrap_or(USUAL.accent) }
}

pub(super) fn head(id: &'static str, title: SharedString, tip: SharedString, more: Button, theme: &Theme) -> impl IntoElement {
    div().id(id).w_full().min_h(theme.control_height(Size::S)).flex().items_center().gap(theme.space(Size::M)).px(theme.space(Size::Xs))
        .child(Text::plain("title", title).size(Size::S).bold(true))
        .child(div().flex_1().min_w_0().child(Text::plain("tip", tip).size(Size::S).paint(Tone::Dim).lines(1)))
        .child(div().flex_none().child(more))
}
