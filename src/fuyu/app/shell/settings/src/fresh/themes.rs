use std::rc::Rc;

use app_kit::{
    Lang, Look, Size, Spec, Theme,
    button::Button,
    look_card::{Colors, LookCard, LookWall, Pane},
    side_shell::SideShell,
    text::Text,
    tab_pill::TabPill,
    unit,
};
use app_shell_core::settings::{FadePreset, LookSettings, Material, PRESETS, Preset, Side};
use app_kit::form::{Section, Value};
use gpui::{AnyElement, App, Context, Hsla, InteractiveElement, IntoElement, ParentElement, SharedString, Styled, Window, div, relative, rgb};

use super::{FreshSettings, pages, undo::UndoOf};
use crate::{Word, look::{FADES, MATERIALS}, row::{Say, say}};

const ROOMY: f32 = 600.0;
const LIGHT: u32 = 0xf2_f2f5;
const USUAL: Colors = Colors { base: 0x03_0303, accent: 0x74_d6ff };
const FIRST_COLORS: [&str; 5] = ["obsidian", "pixel", "frost", "vinyl", "aurora"];

pub(super) struct Worn(LookSettings, LookSettings);

const SIDES: [(Side, &str, Say); 3] = [
    (Side::Open, "open", ("展开", "Open")),
    (Side::Peek, "peek", ("浮笺", "Glance")),
    (Side::Closed, "closed", ("收起", "Closed")),
];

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

fn walled(room: f32) -> u16 {
    match columns(room) {
        6 => 5,
        other => other.min(3),
    }
}

pub(super) const fn fewer(columns: u16, is_narrow: bool) -> u16 {
    if is_narrow { 2 } else { columns }
}

fn within(wide: f32, sides: f32, font_scale: f32) -> f32 {
    (wide - sides - SideShell::INSET * 2.0).min(super::body::FORM_WIDTH) / font_scale.max(1.0)
}

fn split(room: f32) -> Option<u16> {
    match room {
        wide if wide >= 640.0 => Some(3),
        wide if wide >= 560.0 => Some(2),
        _ => None,
    }
}

fn columns(room: f32) -> u16 {
    match room {
        wide if wide >= 660.0 => 6,
        wide if wide >= 460.0 => 4,
        wide if wide >= 340.0 => 3,
        _ => 2,
    }
}

impl FreshSettings {
    fn room(&self, window: &Window, cx: &App) -> f32 {
        let (one, wide) = (f32::from(window.rem_size()) / 16.0, window.viewport_size().width);
        let (_, left, right) = SideShell::still(self.sides.read(cx), wide, window, cx);
        within(f32::from(wide) / one, f32::from(left + right) / one, Theme::of(cx).font_scale)
    }

    pub(super) fn is_narrow(&self, window: &Window, cx: &App) -> bool {
        self.room(window, cx) < ROOMY
    }

    fn save_dress(&mut self, before: LookSettings, after: LookSettings, clear_defaults: Vec<String>, window: &mut Window, cx: &mut Context<Self>) {
        self.stage.pending_edits += 1;
        self.stage.compare = false;
        self.save(move |source| {
            if before != after {
                source.change_look(&before, &after)?;
            }
            if !clear_defaults.is_empty() {
                let mut latest = source.read_look().map_err(|error| format!("{error:?}"))?;
                for key in &clear_defaults {
                    let receipt = source.reset_look(&latest, key);
                    receipt.result.map_err(|error| format!("{error:?}"))?;
                    if let Ok(next_snapshot) = receipt.latest {
                        latest = next_snapshot;
                    }
                }
            }
            Ok::<(), String>(())
        }, |this, result, _, cx| {
            this.stage.pending_edits -= 1;
            if let Err(why) = result {
                this.worn.clear();
                this.cannot_undo(UndoOf::Theme);
                this.say_problem(Word::NotSaved, &why, cx);
                this.reload(cx);
            }
            cx.notify();
        }, window, cx);
    }

    fn dress_change(&mut self, next: LookSettings, window: &mut Window, cx: &mut Context<Self>) {
        self.commit_dress(next, Vec::new(), window, cx);
    }

    fn commit_dress(&mut self, next: LookSettings, clear_defaults: Vec<String>, window: &mut Window, cx: &mut Context<Self>) {
        if next == self.known.look.shown && clear_defaults.is_empty() {
            return;
        }
        let changed = next != self.known.look.shown;
        let before = std::mem::replace(&mut self.known.look.shown, next.clone());
        if changed {
            self.known.look.preview(&before, &next);
        }
        self.known.look.preview_clear(&clear_defaults);
        if changed {
            self.worn.push(Worn(before.clone(), next.clone()));
            let extra = self.worn.len().saturating_sub(super::undo::MOST);
            self.worn.drain(..extra);
            self.can_undo(UndoOf::Theme);
        }
        self.changes += 1;
        self.problem = None;
        self.save_dress(before, next, clear_defaults, window, cx);
        self.fill(window, cx);
        self.reload(cx);
        cx.notify();
    }

    pub(super) fn reset_dress(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        const STYLE_KEYS: [&str; 18] = [
            "look/shade", "look/accent_from_system", "look/accent", "look/base", "look/ink",
            "look/material", "look/opacity", "look/island_opacity",
            "look/fade", "look/fade_start", "look/fade_end", "look/fade_floor",
            "look/fade_curve", "look/fade_toward", "look/fade_color",
            "look/idle_dim", "look/idle_dim_seconds", "look/idle_dim_opacity",
        ];
        let mut next = LookSettings::default();
        let current = &self.known.look.shown;
        next.face = current.face;
        next.font.clone_from(&current.font);
        next.custom_font.clone_from(&current.custom_font);
        next.font_scale = current.font_scale;
        for (saved, target) in [(&current.when_closed, &mut next.when_closed), (&current.when_peek, &mut next.when_peek)] {
            for (key, value) in saved {
                if !app_shell_core::settings::APART.contains(&key.as_str()) {
                    target.insert(key.clone(), value.clone());
                }
            }
        }
        let clear_defaults = self.known.look.explicit_defaults(&STYLE_KEYS);
        self.appearance.set_all_aside();
        self.commit_dress(next, clear_defaults, window, cx);
    }

    fn put_on(&mut self, dress: Dress, window: &mut Window, cx: &mut Context<Self>) {
        let side = self.side_shown();
        let mut next = self.known.look.shown.clone();
        if dress.is_on(&next.on(side)) {
            return;
        }
        next.change(side, |look| dress.put_on(look));
        self.appearance.set_all_aside();
        self.dress_change(next, window, cx);
    }

    fn reject_side(&mut self, error: crate::LookError, window: &mut Window, cx: &mut Context<Self>) {
        let word = match error {
            crate::LookError::InvalidColor => Word::LookBadColor,
            crate::LookError::NonFinite | crate::LookError::OutOfRange => Word::LookRange,
            _ => Word::LookInput,
        };
        let lang = Theme::of(cx).lang;
        self.say_problem(Word::NotSaved, word.text(lang), cx);
        self.fill(window, cx);
        cx.notify();
    }

    pub(super) fn apply_side(&mut self, side: Side, key: &str, name: String, value: Option<Value>, window: &mut Window, cx: &mut Context<Self>) {
        let mut next = self.known.look.shown.clone();
        match value {
            Some(value) => {
                let mut current = next.on(side);
                if let Err(error) = crate::look::validate(&current, key, &value) {
                    self.reject_side(error, window, cx);
                    return;
                }
                if !crate::look::store(&mut current, key, &value) {
                    self.reject_side(crate::LookError::InvalidInput, window, cx);
                    return;
                }
                next.change(side, |own| {
                    *own = current;
                });
            }
            None => next.follow(side, &name),
        }
        self.dress_change(next, window, cx);
    }

    fn change_side(&mut self, side: Side, window: &mut Window, cx: &mut Context<Self>) {
        self.stop_replay();
        self.end_act(window, cx);
        self.stage.opacity = None;
        self.stage.dimmed = false;
        self.stage.side = side;
        self.scroll.set_offset(Default::default());
        if pages::is_size(&self.at) && self.at != pages::size_of(side) {
            self.go(pages::size_of(side).into(), window, cx);
        } else {
            self.turn_stage(window, cx);
            self.fill(window, cx);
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
        if self.stage.compare && let Some(look) = &self.stage.original {
            return look.clone();
        }
        let mut look = self.known.look.shown.clone();
        if let Some((key, amount)) = self.stage.opacity {
            if key == "look/opacity" {
                look.change(self.side_shown(), |own| { crate::look::store(own, key, &Value::Number(amount)); });
            } else {
                crate::look::store(&mut look, key, &Value::Number(amount));
            }
        }
        if let Some(tried) = self.tried {
            look.change(self.side_shown(), |own| tried.put_on(own));
        }
        look
    }

    pub(super) fn picture_theme(&self, cx: &App) -> Rc<Theme> {
        self.themed(self.picture_look().on(Side::Open), cx)
    }

    pub(super) fn picture_side_themes(&self, cx: &App) -> (Option<Rc<Theme>>, Option<Rc<Theme>>) {
        let look = self.picture_look();
        let themed = |side| look.colored_apart(side).map(|own| self.themed(own, cx));
        (themed(Side::Closed), themed(Side::Peek))
    }

    pub(super) fn themed(&self, look: LookSettings, cx: &App) -> Rc<Theme> {
        let around = Theme::installed(cx);
        let face = look.face.family(self.appearance.fonts().unwrap_or_default()).map(str::to_owned);
        Rc::new(Theme::new(&Spec {
            look: if look.is_dark(around.look == Look::Dark) { Look::Dark } else { Look::Light },
            lang: around.lang,
            base: look.base,
            ink: look.ink,
            accent: self.appearance.system_accent().filter(|_| look.accent_from_system).or(look.accent),
            font: look.font.or(face).map(Into::into),
            font_scale: look.font_scale as f32,
            zone: around.zone.clone(),
            contrast: around.contrast,
            ..Spec::default()
        }))
    }

    pub(super) fn beside_colors(&self, theme: &Theme, window: &Window, cx: &Context<Self>) -> Option<AnyElement> {
        split(self.room(window, cx)).filter(|_| self.at == pages::COLORS)?;
        let wall = div().w_full().mt(unit(-LookCard::INSET)).child(self.colors(PRESETS.len(), theme, window, cx));
        Some(div().w_full().flex().items_start().gap(theme.space(Size::L))
            .child(div().flex_none().w(relative(0.45)).child(super::body::headed(Word::Themes.shared(theme.lang), wall, theme)))
            .child(div().flex_1().min_w_0().children((!self.bare).then(|| self.form.clone())))
            .into_any_element())
    }

    pub(super) fn show_worn_colors(&self, sections: &mut [Section], cx: &App) {
        let look = self.known.look.shown.on(self.side_shown());
        let worn = self.themed(look, cx);
        for field in sections.iter_mut().flat_map(|section| &mut section.fields) {
            field.inherited = match field.key.as_ref() {
                "look/accent" => Some(worn.colors.accent),
                "look/base" => Some(worn.colors.base),
                "look/ink" => Some(worn.colors.text),
                _ => continue,
            };
        }
    }

    pub(super) fn take_off(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Worn(before, after)) = self.worn.pop() else { return };
        if self.known.look.shown == after {
            self.known.look.shown.clone_from(&before);
            self.known.look.preview(&after, &before);
        }
        self.changes += 1;
        self.save_dress(after, before, Vec::new(), window, cx);
        self.fill(window, cx);
        self.reload(cx);
        cx.notify();
    }

    fn colors(&self, most: usize, theme: &Theme, window: &Window, cx: &Context<Self>) -> LookWall {
        let look = &self.known.look.shown.on(self.side_shown());
        let worn = PRESETS.iter().position(|preset| look.wears(preset));
        let shown = pick_colors(worn, most);
        let cards = shown.into_iter().map(|(at, preset)| {
            let colors = Colors { base: preset.base.unwrap_or(USUAL.base), accent: preset.accent.unwrap_or(USUAL.accent) };
            Self::dressing(LookCard::new(preset.id, say(preset.name, theme.lang), colors).picked(worn == Some(at)), Dress::Colors(preset), cx)
        });
        let columns = split(self.room(window, cx)).filter(|_| self.at == pages::COLORS).unwrap_or_else(|| walled(self.room(window, cx)));
        LookWall::new("theme-cards", Word::Themes.shared(theme.lang), columns).cards(cards)
    }

    pub(super) fn themes(&self, theme: &Theme, window: &Window, cx: &Context<Self>) -> AnyElement {
        let lang = theme.lang;
        let parts = [
            (pages::MATERIAL, Word::Materials),
            (pages::COLORS, Word::Themes),
            (pages::FADE, Word::TabFade),
        ];
        let is_deep = pages::is_deep(&self.at);
        let most = if is_deep { PRESETS.len() } else { walled(self.room(window, cx)).into() };
        let parts = parts.into_iter().filter(|(page, ..)| !is_deep || self.at == *page).map(|(page, title)| {
            let wall = match page {
                pages::MATERIAL => self.highlight_card(crate::look::MATERIAL, self.materials(theme, window, cx), theme),
                pages::COLORS => self.colors(most, theme, window, cx).into_any_element(),
                _ => self.highlight_card(crate::look::FADE, self.fades(theme, window, cx), theme),
            };
            let title = title.shared(lang);
            let head = if is_deep { self.deep_head(title, theme) } else {
                let more = self.more(page, &title, lang, cx);
                head(page, title, more, theme).into_any_element()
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
        let look = &self.known.look.shown.on(self.side_shown());
        let colors = island_colors(look, theme);
        let cards = FadePreset::ALL.into_iter().map(|preset| {
            let dress = Dress::Fade(preset);
            let mut tried = look.clone();
            tried.fade_like(preset);
            let seen = tried.see_through();
            let base: Hsla = rgb(colors.base).into();
            let fade = seen.fade.map_or_else(|| vec![(0.0, base.opacity(seen.ground as f32)), (1.0, base.opacity(seen.ground as f32))], |fade| {
                fade.stops().into_iter().map(|(at, faded)| (at as f32, base.opacity(fade.opacity(faded) as f32))).collect()
            });
            let pane = Pane { wall: self.stage.backdrop_picture(), behind: self.stage.backdrop_mist(seen.material), opacity: 1.0, rim: false, fade };
            let id = format!("fade-{}", preset.id());
            Self::dressing(LookCard::new(id, dress.name(theme.lang), colors).picked(dress.is_on(look)).pane(pane), dress, cx)
        });
        LookWall::new("fade-cards", Word::TabFade.shared(theme.lang), walled(self.room(window, cx))).cards(cards)
    }

    fn materials(&self, theme: &Theme, window: &Window, cx: &Context<Self>) -> AnyElement {
        let lang = theme.lang;
        let look = self.known.look.shown.on(self.side_shown());
        let now = look.material();
        let colors = island_colors(&look, theme);
        let cards = Material::ALL.into_iter().map(|material| {
            let dress = Dress::Material(material);
            let card = LookCard::new(material.id(), dress.name(lang), colors).picked(material == now).pane(Pane {
                wall: self.stage.backdrop_picture(),
                behind: self.stage.backdrop_mist(material),
                opacity: material.usual_opacity() as f32,
                rim: material == Material::Liquid,
                fade: Vec::new(),
            });
            Self::dressing(card, dress, cx)
        });
        let wall = LookWall::new("material-cards", Word::Materials.shared(lang), walled(self.room(window, cx))).cards(cards);
        wall.into_any_element()
    }

    pub(super) fn side_pill(&self, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let lang = theme.lang;
        let this = cx.weak_entity();
        let side = self.side_shown();
        let mut pill = TabPill::new("material-side", Word::Materials.shared(lang)).icons(false).small().bare();
        for (one, id, name) in SIDES {
            if one == Side::Peek && !self.has_peek() {
                continue;
            }
            pill = pill.tab(id, say(name, lang), "circle");
            if one == side {
                pill = pill.picked(id);
            }
        }
        pill.on_pick(move |picked, window, cx| {
            let found = SIDES.into_iter().find(|(_, id, _)| picked.as_ref() == *id);
            if let Some((side, ..)) = found {
                let _ = this.update(cx, |this, cx| this.change_side(side, window, cx));
            }
        }).into_any_element()
    }
}

pub(super) fn island_colors(look: &LookSettings, theme: &Theme) -> Colors {
    let usual = if look.is_dark(theme.look == Look::Dark) { USUAL.base } else { LIGHT };
    Colors { base: look.base.unwrap_or(usual), accent: look.accent.unwrap_or(USUAL.accent) }
}

pub(super) fn head(id: &'static str, title: SharedString, more: Button, theme: &Theme) -> impl IntoElement {
    div().id(id).w_full().min_h(theme.control_height(Size::S)).flex().items_center().gap(theme.space(Size::M)).px(theme.space(Size::Xs))
        .child(Text::plain("title", title).size(Size::S).bold(true))
        .child(div().flex_1())
        .child(div().flex_none().child(more))
}

fn pick_colors(worn: Option<usize>, most: usize) -> Vec<(usize, &'static Preset)> {
    let mut shown: Vec<_> = PRESETS.iter().enumerate().collect();
    if most < PRESETS.len() {
        shown.sort_by_key(|(_, preset)| FIRST_COLORS.iter().position(|id| *id == preset.id).unwrap_or(FIRST_COLORS.len()));
        shown.truncate(most);
    }
    if let Some(at) = worn.filter(|at| !shown.iter().any(|(i, _)| *i == *at)) && let Some(last) = shown.last_mut() {
        *last = (at, &PRESETS[at]);
    }
    shown
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn pick_colors_never_duplicates_or_hides_selected_preset() {
        for most in [2, 3, 4, 5, PRESETS.len()] {
            for at in 0..PRESETS.len() {
                let shown = pick_colors(Some(at), most);
                assert_eq!(shown.len(), most.min(PRESETS.len()));
                let unique: HashSet<_> = shown.iter().map(|(_, preset)| preset.id).collect();
                assert_eq!(unique.len(), shown.len(), "duplicate for {} with most={most}", PRESETS[at].id);
                assert!(shown.iter().any(|(i, _)| *i == at), "missing {} with most={most}", PRESETS[at].id);
            }
        }
    }

    #[test]
    fn a_narrow_or_enlarged_page_gets_fewer_columns() {
        assert_eq!((fewer(4, false), fewer(4, true), fewer(3, true)), (4, 2, 2));
        let free = |wide: f32, scale: f32| within(wide, 220.0, scale);
        assert!(free(1120.0, 1.0) > ROOMY);
        assert!(free(600.0, 1.0) < ROOMY);
        assert!(free(1120.0, 1.25) < free(1120.0, 1.0));
    }
}
