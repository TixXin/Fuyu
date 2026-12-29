mod act;
mod board;
mod edit;
mod idle;
mod link;
mod panel;
mod pull;
mod samples;
mod save;
mod tabs;
mod tuck;

pub(super) use panel::{Layouts, load_layouts};

use std::{cell::Cell, rc::Rc, sync::Arc, time::Duration};

use app_kit::{
    Lang, Size, Spec, Theme,
    button::{Button, ButtonStyle},
    desk_card::{DeskCard, Wall},
    look_card::Playing,
    empty::{Empty, EmptyKind},
    group_order::{GroupOrder, OrderSpec},
    side_shell::SideShell,
    strip::Strip,
    tab_pill::TabPill,
    unit,
};
use app_shell_native::wallpaper::{self, Picture};
use app_shell_core::{bar::items::Placement, motion::curve::Curve, settings::{IslandSettings, LookSettings, Material, Side}, open::collapse::Trigger};
use app_shell_ui::{Backing, BarFrame, Island};
use gpui::{
    AnyElement, App, AppContext, Bounds, Context, Entity, ImageFrame, InteractiveElement, IntoElement,
    ParentElement, Pixels, Point, RenderImage, SharedString, StatefulInteractiveElement, Styled, Task, Window,
    canvas, prelude::FluentBuilder, div, px,
};

use super::{FreshSettings, pages, recent::Recent, undo::KEYS as UNDO_KEYS};
use self::{board::Board, edit::Drag, save::{Feedback, Undo}};
use crate::Word;

const TALLEST: f32 = 300.0;
const SHORTEST: f32 = 176.0;
const BARE: f32 = 128.0;
const SHARE: f32 = 0.38;
const LOW: f32 = 450.0;
const WIDEST: f32 = super::body::FORM_WIDTH;
const LONGEST: u32 = 2048;

pub(super) use act::{Act, Does, Poke};
pub(super) use pull::is_size_field;
pub(super) use save::Pending;

pub(super) struct Stage {
    real: Option<gpui::WeakEntity<Island>>,
    island: Option<Entity<Island>>,
    wall: Wall,
    mists: Vec<(Material, Arc<RenderImage>)>,
    pattern: Option<Arc<RenderImage>>,
    pattern_mists: Vec<(Material, Arc<RenderImage>)>,
    _reading: Task<()>,
    processing: Option<((bool, Material), Task<()>)>,
    pub(super) original: Option<LookSettings>,
    pub(super) compare: bool,
    pub(super) dimmed: bool,
    pub(super) backdrop: usize,
    pub(super) opacity: Option<(&'static str, f64)>,
    order: Entity<GroupOrder>,
    tabs: tabs::Tabs,
    board: Board,
    measured: Option<BarFrame>,
    drag: Option<Drag>,
    pending: Option<save::Pending>,
    busy: bool,
    unreadable: bool,
    committed: Option<Vec<Placement>>,
    last_live: Vec<Placement>,
    undo: Vec<Undo>,
    feedback: Option<Feedback>,
    detail: Option<SharedString>,
    revision: u64,
    aim: Option<SharedString>,
    desk_at: Rc<Cell<Bounds<Pixels>>>,
    acting: Option<act::Acting>,
    pub(super) exact: bool,
    layout_slot: usize,
    saved_layouts: [Option<Vec<Placement>>; 3],
    pub(super) pending_edits: usize,
    pub(super) rate: f64,
    pub(super) tour_off: bool,
    pulling: Option<pull::Pulling>,
    size_typed: std::collections::HashMap<SharedString, app_kit::form::Value>,
    pub(super) stays: bool,
    pub(super) side: Side,
    drawn_open: bool,
    idle: Vec<String>,
    pub(super) dressed: Recent<Spec, Rc<Theme>>,
    pub(super) traced: Recent<Curve, Rc<[f64]>>,
}

fn effective_material(look: &LookSettings, side: Side) -> Material {
    let seen = look.see_through();
    match side {
        Side::Closed => seen.closed.map_or(seen.material, |worn| worn.material),
        Side::Peek => seen.peek.map_or(seen.material, |worn| worn.material),
        Side::Open => seen.material,
    }
}

fn drawn_pattern() -> Option<Picture> {
    let (width, height) = (440u32, 120u32);
    let deep = [22.0_f32, 40.0, 84.0];
    let pale = [206.0_f32, 224.0, 246.0];
    let dark = [8.0_f32, 14.0, 30.0];
    let chance = |at: i32, layer: u32| -> f32 {
        let mut mixed = (at as u32).wrapping_mul(0x9e37_79b9) ^ layer.wrapping_mul(0x85eb_ca6b);
        mixed = (mixed ^ (mixed >> 15)).wrapping_mul(0x2c1b_3c6d);
        mixed = (mixed ^ (mixed >> 12)).wrapping_mul(0x297a_2d39);
        (mixed ^ (mixed >> 15)) as f32 / u32::MAX as f32
    };
    let wave = |at: f32, layer: u32| -> f32 {
        let (whole, part) = (at.floor(), at.fract());
        let part = part * part * (3.0 - 2.0 * part);
        let (left, right) = (chance(whole as i32, layer), chance(whole as i32 + 1, layer));
        left + (right - left) * part
    };
    let mix = |from: f32, to: f32, part: f32| from + (to - from) * part;
    let mut row = Vec::with_capacity(width as usize * 3);
    for x in 0..width {
        let at = x as f32 * 2.0;
        let light: f32 = [(0.045, 0.45), (0.11, 0.3), (0.31, 0.17), (0.72, 0.08)]
            .iter()
            .zip(1..)
            .map(|((often, share), layer)| share * wave(at * often, layer))
            .sum();
        let light = ((light - 0.28) * 2.1).clamp(0.0, 1.0);
        let gap = (at % 159.0 - 79.5).abs();
        let shade = (1.0 - gap / 5.0).clamp(0.0, 1.0) * 0.85;
        for channel in [2, 1, 0] {
            let lit = mix(deep[channel], pale[channel], light);
            row.push(mix(lit, dark[channel], shade));
        }
    }
    let mut bgra = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        let t = y as f32 / (height - 1) as f32;
        let night = ((t - 0.35) / 0.65).clamp(0.0, 1.0) * 0.55;
        for chunk in row.chunks_exact(3) {
            for &c in chunk {
                bgra.push((c * (1.0 - night)).round().clamp(0.0, 255.0) as u8);
            }
            bgra.push(u8::MAX);
        }
    }
    Some(Picture { width, height, bgra })
}

fn image(picture: Picture) -> Option<Arc<RenderImage>> {
    let Picture { width, height, bgra } = picture;
    let frame = ImageFrame::from_bgra(width, height, bgra, Duration::ZERO).ok()?;
    Some(Arc::new(RenderImage::from_frames([frame])))
}

impl Stage {
    pub(super) fn is_open(&self, cx: &App) -> bool {
        self.island.as_ref().is_some_and(|island| island.read(cx).is_open())
    }

    pub(super) fn try_corner(&self, corners: Option<&IslandSettings>, cx: &mut App) {
        if let Some(island) = &self.island {
            island.update(cx, |island, cx| island.try_picture_corner(corners, cx));
        }
    }

    pub(in crate::fresh) fn can_play(&self, cx: &App) -> bool {
        self.island.as_ref().is_some_and(|picture| !picture.read(cx).picture_is_vertical())
    }

    pub(super) fn is_vertical(&self) -> bool {
        self.measured.as_ref().is_some_and(|frame| frame.vertical)
    }

    pub(super) const fn is_busy(&self) -> bool {
        self.busy
    }

    pub(super) fn playing(&self, act: Act) -> Option<Playing> {
        self.acting.as_ref().and_then(|acting| acting.playing(act))
    }

    pub(super) const fn is_acting(&self) -> bool {
        self.acting.is_some()
    }

    pub(super) const fn has_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub(super) const fn has_tabs_undo(&self) -> bool {
        self.tabs.has_undo()
    }

    pub(super) fn new(real: Option<&Entity<Island>>, hidden: bool, window: &mut Window, cx: &mut Context<FreshSettings>) -> Self {
        let island = real.map(|real| Island::picture_of(real, cx));
        if let Some(picture) = &island {
            cx.observe_in(picture, window, |this, _, window, cx| {
                this.picture_changed(window, cx);
                let is_open = this.stage.is_open(cx);
                if std::mem::replace(&mut this.stage.drawn_open, is_open) != is_open {
                    cx.notify();
                }
            }).detach();
        }
        let order = cx.new(|cx| GroupOrder::new(OrderSpec::default(), window, cx));
        cx.subscribe_in(&order, window, FreshSettings::ordered).detach();
        cx.subscribe_in(&order, window, FreshSettings::hinted).detach();
        let (wall, reading) = if hidden {
            (Wall::Drawn, Task::ready(()))
        } else {
            (Wall::Coming, Self::wallpaper(cx))
        };
        Self {
            real: real.map(Entity::downgrade),
            island, wall, mists: Vec::new(), pattern: None, pattern_mists: Vec::new(), order, tabs: tabs::Tabs::new(window, cx), _reading: reading,
            board: Board::default(),
            processing: None,
            original: None,
            compare: false,
            dimmed: false,
            backdrop: 0,
            opacity: None,
            measured: None,
            drag: None,
            pending: None,
            busy: false,
            unreadable: false,
            committed: None,
            last_live: Vec::new(),
            undo: Vec::new(),
            feedback: None,
            detail: None,
            revision: 0,
            aim: None,
            desk_at: Rc::default(),
            acting: None,
            exact: false,
            layout_slot: 0,
            saved_layouts: [None, None, None],
            pending_edits: 0,
            rate: 1.0,
            tour_off: false,
            pulling: None,
            size_typed: std::collections::HashMap::new(),
            stays: false,
            side: Side::default(),
            drawn_open: false,
            idle: Vec::new(),
            dressed: Recent::default(),
            traced: Recent::default(),
        }
    }

    fn wallpaper(cx: &mut Context<FreshSettings>) -> Task<()> {
        let file = wallpaper::file();
        cx.spawn(async move |this, cx| {
            let wall = cx.background_spawn(async move { image(wallpaper::read(&file?, LONGEST)?) }).await;
            let _ = this.update(cx, |this: &mut FreshSettings, cx| {
                this.stage.wall = wall.map_or(Wall::Drawn, Wall::Picture);
                cx.notify();
            });
        })
    }

    pub(super) fn backdrop_picture(&self) -> Option<Arc<RenderImage>> {
        match self.backdrop {
            3 => self.pattern.clone(),
            0 => self.wall_picture().or_else(|| self.pattern.clone()),
            _ => None,
        }
    }

    pub(super) fn backdrop_mist(&self, material: Material) -> Option<Arc<RenderImage>> {
        let list = match self.backdrop {
            3 => &self.pattern_mists,
            0 if self.wall_picture().is_none() => &self.pattern_mists,
            0 => &self.mists,
            _ => return None,
        };
        list.iter().find(|(one, _)| *one == material).map(|(_, image)| Arc::clone(image))
    }

    pub(super) fn touring(&self) -> Option<Act> {
        self.acting.as_ref().and_then(act::Acting::touring)
    }

    pub(super) fn wall_picture(&self) -> Option<Arc<RenderImage>> {
        if let Wall::Picture(image) = &self.wall { Some(Arc::clone(image)) } else { None }
    }

    pub(super) fn mist(&self, material: Material) -> Option<Arc<RenderImage>> {
        self.mists.iter().find(|(one, _)| *one == material).map(|(_, image)| Arc::clone(image))
    }

    pub(super) fn take_pending(&mut self) -> Option<save::Pending> {
        self.pending.take()
    }

    pub(super) fn let_go(&mut self, cx: &mut App) -> Option<save::Pending> {
        let pending = self.pending.take();
        self.acting = None;
        self.preview(None, cx);
        for (_, image) in std::mem::take(&mut self.mists) {
            cx.drop_image(image, None);
        }
        for (_, image) in std::mem::take(&mut self.pattern_mists) {
            cx.drop_image(image, None);
        }
        if let Some(image) = self.pattern.take() {
            cx.drop_image(image, None);
        }
        if let Wall::Picture(image) = std::mem::take(&mut self.wall) {
            cx.drop_image(image, None);
        }
        pending
    }
}

impl FreshSettings {
    fn prepare_mist(&mut self, cx: &mut Context<Self>) {
        if matches!(self.stage.backdrop, 1 | 2) {
            return;
        }
        let is_pattern = self.stage.backdrop == 3 || self.stage.wall_picture().is_none();
        let wall = (!is_pattern).then(|| self.stage.wall_picture()).flatten();
        if !is_pattern && wall.is_none() {
            return;
        }
        let selected = effective_material(&self.picture_look(), self.side_shown());
        let show_all = matches!(self.at.as_ref(), pages::MATERIAL | pages::FADE | crate::pages::LOOK);
        let already = |one| {
            if is_pattern {
                self.stage.pattern_mists.iter().any(|(m, _)| *m == one)
            } else {
                self.stage.mist(one).is_some()
            }
        };
        let Some(material) = std::iter::once(selected).chain(Material::ALL).find(|one| {
            (*one == selected || show_all) && !matches!(one, Material::Clear | Material::Solid) && !already(*one)
        }) else { return };
        if self.stage.processing.as_ref().is_some_and(|(key, _)| *key == (is_pattern, material)) {
            return;
        }
        let need_pattern = is_pattern && self.stage.pattern.is_none();
        let task = cx.spawn(async move |this, cx| {
            let made = cx.background_spawn(async move {
                let (pattern, raw) = if is_pattern {
                    let pattern = need_pattern.then(drawn_pattern).flatten().and_then(image);
                    (pattern, drawn_pattern()?)
                } else {
                    let wall = wall?;
                    let size = wall.size(0);
                    (None, Picture { width: size.width.into(), height: size.height.into(), bgra: wall.as_bytes(0)?.to_vec() })
                };
                let small = |edge: u32| raw.enlarged(edge.min(raw.width.max(raw.height)));
                let mist = image(match material {
                    Material::Matte => small(320_u32).misted(12, 1.2).enlarged(1280),
                    Material::Frosted => small(480).misted(6, 1.5),
                    Material::Liquid => small(1600).misted(1, 1.2),
                    _ => return None,
                })?;
                Some((pattern, mist))
            }).await;
            if let Some((pattern, mist)) = made {
                let _ = this.update(cx, |this, cx| {
                    if is_pattern {
                        if let Some(pattern) = pattern {
                            if this.stage.pattern.is_none() {
                                this.stage.pattern = Some(pattern);
                            } else {
                                cx.drop_image(pattern, None);
                            }
                        }
                        if !this.stage.pattern_mists.iter().any(|(one, _)| *one == material) {
                            this.stage.pattern_mists.push((material, mist));
                        } else {
                            cx.drop_image(mist, None);
                        }
                    } else if !this.stage.mists.iter().any(|(one, _)| *one == material) {
                        this.stage.mists.push((material, mist));
                    } else {
                        cx.drop_image(mist, None);
                    }
                    this.stage.processing = None;
                    cx.notify();
                });
            } else {
                let _ = this.update(cx, |this, _| {
                    if this.stage.processing.as_ref().is_some_and(|(key, _)| *key == (is_pattern, material)) {
                        this.stage.processing = None;
                    }
                });
            }
        });
        self.stage.processing = Some(((is_pattern, material), task));
    }

    fn bare_desk(&self, tall: f32, cx: &App) -> DeskCard {
        let wall = match self.stage.backdrop {
            1 => Wall::Light,
            2 => Wall::Dark,
            3 => Wall::Drawn,
            _ => self.stage.wall.clone(),
        };
        DeskCard::new("desk", Word::StageName.shared(Theme::of(cx).lang), tall).wall(wall)
    }

    fn desk(&self, theme: &Rc<Theme>, tall: f32, window: &Window, cx: &Context<Self>) -> DeskCard {
        let lang = theme.lang;
        let mut card = self.bare_desk(tall, cx).foot(self.tab_row(theme, cx));
        if pages::is_deep(&self.at) {
            let this = cx.weak_entity();
            let to = pages::tab_of(&self.at).to_owned();
            let above = pages::title(&to, &[], lang, &self.panels.layout);
            let name = format!("{} · {above}", Word::StepBack.text(lang));
            card = card.back(above, name, move |window, cx| {
                let _ = this.update(cx, |this, cx| this.slide_to(to.clone().into(), window, cx));
            });
        }
        let Some(island) = &self.stage.island else { return card };
        let drawn = island.clone();
        let look = self.picture_look();
        let mut seen = look.see_through();
        let dragging_dim = self.stage.opacity.is_some_and(|(key, _)| key == super::appearance::TARGET);
        seen.island = seen.opacity(self.stage.dimmed && (self.side_shown() == Side::Closed || dragging_dim));
        seen.idle = None;
        let mist = self.stage.backdrop_mist(effective_material(&look, self.side_shown()));
        let has_sides = self.has_sides();
        if has_sides {
            card = card.above(if let Some(value) = self.stage.reading(&self.at) {
                app_kit::text::Text::plain("drag-value", value).bold(true).into_any_element()
            } else if let Some(words) = self.stage.acting.as_ref().and_then(|acting| acting.caption(theme.lang)) {
                div().id("act-caption").role(gpui::Role::Status).aria_label(words.clone()).max_w_full()
                    .child(app_kit::text::Text::plain("act-says", words).size(Size::S).bold(true).lines(1))
                    .into_any_element()
            } else {
                self.side_pill(theme, cx)
            });
        }
        let under = DeskCard::FOOT + if has_sides { DeskCard::ABOVE } else { 0.0 };
        let foot = under * f32::from(window.rem_size()) / 16.0;
        let tucks = self.stage.acting.as_ref().and_then(|acting| acting.tucks(&self.known.island.tuck));
        let quiet = self.quiet_preview(cx);
        let (closed_theme, peek_theme) = self.picture_side_themes(cx);
        card = card.picture(self.picture_theme(cx), move |size, window, cx| {
            let room = (f32::from(size.width), (f32::from(size.height) - foot).max(0.0));
            let backing = mist.clone().map(|image| Backing { image, whole: Bounds::new(Point::default(), size) });
            drawn.update(cx, |island, cx| {
                island.set_side_themes(closed_theme.clone(), peek_theme.clone(), cx);
                island.wear_picture(seen, backing, cx);
                island.draw_picture_in(room, cx);
            });
            let inside = match &tucks {
                Some((tuck, is_out)) => tuck::tucked(&drawn, tuck, gpui::size(size.width, px(room.1)), *is_out, quiet, window, cx),
                None => drawn.clone().into_any_element(),
            };
            div().relative().w_full().h(px(room.1)).child(inside).into_any_element()
        });
        let Some(at) = island.read(cx).outline_drawn() else { return card };
        let card = self.link_desk(card, theme, window, cx);
        let is_sizing = pages::is_size(&self.at);
        let is_middle = (at.center().x - self.stage.desk_at.get().size.width * 0.5).abs() < px(3.0);
        if !is_sizing || !self.stage.can_play(cx) || !is_middle {
            return card;
        }
        let no_bottom = self.at == pages::BAR && island.read(cx).picture_has_notch();
        let pulled = cx.weak_entity();
        card.pulls(at, move |pull, window, cx| {
            let _ = pulled.update(cx, |this, cx| this.pull(pull, window, cx));
        }).pull_bottom(!no_bottom)
    }

    pub(super) fn side_shown(&self) -> Side {
        match (self.at.as_ref(), self.stage.side) {
            (pages::BAR, _) => Side::Closed,
            (pages::OPEN_PANEL, _) => Side::Open,
            (pages::GLANCE_SIZE, _) if self.has_peek() => Side::Peek,
            (_, Side::Peek) if !self.has_peek() => Side::Open,
            (_, side) => side,
        }
    }

    pub(super) fn has_peek(&self) -> bool {
        self.known.island.trigger == Trigger::Preview
    }

    pub(super) fn has_sides(&self) -> bool {
        pages::is_tab(&self.at) && pages::tab_of(&self.at) != pages::DEMO
    }

    pub(super) fn turn_stage(&self, window: &mut Window, cx: &mut Context<Self>) {
        if pages::tab_of(&self.at) == pages::DEMO {
            self.stage_to(false, window, cx);
        } else if pages::is_tab(&self.at) {
            let side = self.side_shown();
            self.stage_to(side == Side::Open, window, cx);
            if side == Side::Peek {
                self.show_stage_peek(window, cx);
            }
        }
    }

    pub(super) fn show_stage_peek(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(island) = &self.stage.island {
            island.update(cx, |island, cx| island.show_picture_peek(true, window, cx));
        }
    }

    pub(super) fn show_stage(&mut self, open: bool, window: &mut Window, cx: &mut Context<Self>) {
        let was_peek = self.side_shown() == Side::Peek;
        self.stage.side = if open { Side::Open } else { Side::Closed };
        self.stage_to(open, window, cx);
        if was_peek && self.at == pages::HOME {
            self.fill(window, cx);
        }
    }

    pub(super) fn stage_to(&self, open: bool, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(island) = &self.stage.island {
            island.update(cx, |island, cx| {
                island.show_picture_peek(false, window, cx);
                island.show_picture_open(open, window, cx);
            });
        }
    }

    fn tab_row(&self, theme: &Theme, cx: &Context<Self>) -> impl FnOnce(f32, &mut Window, &mut App) -> AnyElement + 'static {
        let lang = theme.lang;
        let this = cx.weak_entity();
        let side = self.side_shown();
        let picked: SharedString = match self.turning.as_ref().unwrap_or(&self.at).as_ref() {
            page if pages::is_size(page) => pages::BAR.into(),
            page => pages::tab_of(page).to_owned().into(),
        };
        let (with_icons, with_words) = if lang == Lang::Zh { (600.0, 470.0) } else { (820.0, 620.0) };
        let grown = theme.font_scale.max(1.0);
        move |room, _, _| {
            let choices = [
                (crate::pages::LOOK, Word::TabLook, "palette"),
                (pages::BEHAVIOR, Word::TabBehavior, "mouse-pointer-click"),
                (pages::MOTION, Word::TabMotion, "sparkles"),
                (pages::HOME, Word::TabItems, "layout-grid"),
                (pages::BAR, Word::TabSize, "scaling"),
                (pages::PLACE, Word::TabPlace, "move"),
                (pages::TEXT, Word::TabText, "type"),
                (pages::DEMO, Word::TabDemo, "play"),
            ];
            let pick = move |id: SharedString, window: &mut Window, cx: &mut App| {
                let to = if id == pages::BAR { pages::size_of(side).into() } else { id };
                let _ = this.update(cx, |this, cx| this.slide_to(to, window, cx));
            };
            if room < 330.0 * grown {
                let options = choices.map(|(id, title, icon)| app_kit::Opt::new(id, title.shared(lang)).icon(icon.into()));
                let menu = app_kit::select::Select::new("home-compact", Word::TabGroup.shared(lang), options)
                    .value(picked).on_pick(pick);
                return div().w(unit(room.clamp(110.0, 200.0))).child(menu).into_any_element();
            }
            let pill = TabPill::new("home-tabs", Word::TabGroup.shared(lang)).bare()
                .icons(room >= with_icons * grown).words(room >= with_words * grown);
            choices.into_iter().fold(pill, |pill, (id, title, icon)| pill.tab(id, title.shared(lang), icon))
                .picked(picked).on_pick(pick).into_any_element()
        }
    }

    fn tab_undo(&self, theme: &Theme, cx: &Context<Self>) -> Option<AnyElement> {
        if self.tab_undoable() {
            let this = cx.weak_entity();
            return Some(Button::new("undo-tab", Word::UndoSetting.shared(theme.lang))
                .icon("undo-2")
                .style(ButtonStyle::Ghost)
                .size(Size::S)
                .shortcut_hint(super::keys::drawn(UNDO_KEYS))
                .on_press(move |window, cx| {
                    let _ = this.update(cx, |this, cx| this.undo_tab(window, cx));
                })
                .into_any_element());
        }
        self.topic_failed().then(|| div().px(theme.space(Size::S))
            .child(app_kit::text::Text::plain("undo-failed", Word::UndoFailed.shared(theme.lang)).size(Size::S).paint(app_kit::Tone::Danger))
            .into_any_element())
    }

    fn tab_undo_idle(&self, theme: &Theme, cx: &Context<Self>) -> Option<AnyElement> {
        if !self.tab_undoable() {
            return None;
        }
        let this = cx.weak_entity();
        let keys = super::keys::drawn(UNDO_KEYS);
        let name = format!("{} ({keys})", Word::UndoSetting.text(theme.lang));
        Some(Button::icon_only("undo-tab-idle", "undo-2", name)
            .size(Size::S)
            .on_press(move |window, cx| {
                let _ = this.update(cx, |this, cx| this.undo_tab(window, cx));
            })
            .into_any_element())
    }

    fn tab_body(&self, theme: &Rc<Theme>, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if self.at == pages::HOME {
            return match self.side_shown() {
                Side::Peek => div().w_full().flex().flex_col().gap(theme.space(Size::M))
                    .child(app_kit::text::Text::plain("glance-source", crate::row::say((
                        "浮笺显示插件提供的预览卡。没有内容时，桌面预览会用摘要示意。",
                        "Glances use cards from plugins. The preview shows a sample summary when empty.",
                    ), theme.lang)).size(Size::S).paint(app_kit::Tone::Dim))
                    .child(self.form.clone()).into_any_element(),
                Side::Open => self.tabs_panel(theme),
                Side::Closed => self.items_panel(theme, cx),
            };
        }
        if !self.loaded {
            return Empty::new("loading", EmptyKind::Loading, "").rows(3).carded().into_any_element();
        }
        if self.at == pages::DEMO {
            return self.filled.dress(window, cx)(div()).w_full().child(self.demo(theme, cx)).into_any_element();
        }
        let head = pages::is_linked(&self.at).then(|| self.deep_head(pages::title(&self.at, &[], theme.lang, &self.panels.layout), theme));
        if let Some(beside) = self.beside_colors(theme, window, cx) {
            return self.filled.dress(window, cx)(div()).w_full().flex().flex_col().gap(theme.space(Size::L))
                .children(self.sample(theme, window, cx)).child(beside).into_any_element();
        }
        let motion = (self.at == pages::MOTION).then(|| self.topic_sections(theme.lang));
        let narrow = super::themes::room(window) < 600.0 * theme.font_scale.max(1.0);
        let sample = self.sample(theme, window, cx);
        self.filled.dress(window, cx)(div()).w_full().flex().flex_col().gap(theme.space(Size::L))
            .children(head)
            .children(sample)
            .children((pages::is_look(&self.at) && self.at != pages::TEXT).then(|| self.themes(theme, window, cx)))
            .children(pages::has_ways(&self.at).then(|| self.ways(theme, window, cx)))
            .children(motion.as_deref().and_then(|fields| self.openings(fields, narrow, theme, cx)))
            .children(motion.as_deref().and_then(|fields| self.sides(fields, narrow, theme, cx)))
            .children(self.topic_links(theme, cx))
            .children((!self.bare).then(|| self.form.clone()))
            .children(motion.as_deref().and_then(|fields| self.switching(fields, theme, cx))).into_any_element()
    }

    fn tab_trouble(&self, theme: &Theme, cx: &Context<Self>) -> Option<AnyElement> {
        if !pages::is_look(&self.at) || !self.appearance.has_trouble() {
            return None;
        }
        let told = self.appearance.feedback(&self.known.look, "", theme, cx);
        Some(super::body::docked(div().w_full().flex().flex_col().gap(theme.space(Size::S)).children(told).into_any_element()))
    }

    pub(super) fn home(&mut self, theme: &Rc<Theme>, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let one = f32::from(window.rem_size()) / 16.0;
        let sheet = f32::from(window.viewport_size().height) / one - Strip::HEIGHT;
        let tall = if self.stage.island.is_none() {
            BARE
        } else {
            (sheet * SHARE).clamp(SHORTEST, TALLEST)
        };
        if self.loaded {
            self.prepare_mist(cx);
        }
        let stamp = self.undo_stamp * 2 + u64::from(self.topic_failed());
        let card = self.desk(theme, tall, window, cx)
            .corner(stamp, self.tab_undo(theme, cx))
            .corner_rest(self.tab_undo_idle(theme, cx));
        let scroll = self.scroll.clone();
        let wheel = div().absolute().inset_0()
            .on_scroll(move |event, window, cx| {
                let before = scroll.offset();
                let mut offset = before;
                offset.y = (offset.y + event.delta.pixel_delta(window.line_height()).y)
                    .clamp(-scroll.max_offset().y.abs(), px(0.0));
                if offset.y != before.y {
                    scroll.set_offset(offset);
                    window.refresh();
                    cx.stop_propagation();
                }
            });
        let wake = cx.weak_entity();
        let desk = div().id("preview-desktop").relative().flex_none().px(unit(SideShell::INSET))
            .when(self.stage.dimmed, |made| made.on_hover(move |over, _, cx| {
                if *over {
                    let _ = wake.update(cx, |this, cx| {
                        this.stage.dimmed = false;
                        cx.notify();
                    });
                }
            }))
            .pt(unit(if sheet < LOW { 12.0 } else { 24.0 }))
            .child(div().relative().w_full().max_w(unit(WIDEST)).mx_auto().child(card).child(self.landing_watch(window, cx)).children(self.stage.acting.as_ref().map(|acting| acting.drawn(theme.lang, !self.has_sides())))).child(wheel);
        let bottom = if sheet < LOW { theme.space(Size::M) } else { unit(SideShell::INSET) };
        let (above, along) = if sheet < LOW { (None, Some(desk)) } else { (Some(desk), None) };
        let editor = div().id("home-items").when(along.is_none(), |made| made.mt(theme.space(Size::S))).flex_1().min_h_0().w_full()
            .overflow_y_scroll().track_scroll(&self.scroll)
            .children(along)
            .child(div().px(unit(SideShell::INSET)).pt(theme.space(Size::M)).pb(bottom).child(div().w_full().max_w(unit(WIDEST)).mx_auto()
                .child(self.turn.dress(window, cx)(div()).w_full().child(self.tab_body(theme, window, cx)))));
        let this = cx.weak_entity();
        let measured = canvas(|_, _, _| (), move |_, (), window, cx| {
            let changed = this.read_with(cx, |view, cx| {
                if view.at != pages::HOME || view.side_shown() != Side::Closed || view.stage.drag.is_some() || view.stage.busy {
                    return false;
                }
                let frame = view.stage.island.as_ref().and_then(|island| island.read(cx).bar_layout().measured);
                frame != view.stage.measured
            });
            if matches!(changed, Ok(true)) {
                window.defer(cx, move |window, cx| {
                    let _ = this.update(cx, |view, cx| view.picture_changed(window, cx));
                });
            }
        }).absolute().inset_0();
        div().relative().size_full().flex().flex_col().children(above).child(editor)
            .children(self.tab_trouble(theme, cx)).child(measured).into_any_element()
    }
}

impl Stage {
    pub(super) fn load_layouts(&mut self, kept: &app_kernel::Preferences) {
        self.saved_layouts = load_layouts(kept);
    }

    pub(super) fn set_layouts(&mut self, layouts: [Option<Vec<Placement>>; 3]) {
        self.saved_layouts = layouts;
    }
}
