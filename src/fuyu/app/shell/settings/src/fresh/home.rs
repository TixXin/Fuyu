mod board;
mod edit;
mod idle;
mod link;
mod panel;
mod save;
mod tabs;
mod tuck;

use std::{cell::Cell, rc::Rc, sync::Arc, time::Duration};

use app_kit::{
    Lang, Opt, Size, Theme, Tween,
    choice::Choice,
    desk_card::{DeskCard, Wall},
    group_order::{GroupOrder, OrderSpec},
    side_shell::SideShell,
    strip::Strip,
    unit,
};
use app_shell_native::wallpaper::{self, Picture};
use app_shell_core::bar::items::Placement;
use app_shell_ui::{BarFrame, Island};
use gpui::{
    AnyElement, App, AppContext, Bounds, Context, Entity, ImageFrame, InteractiveElement, IntoElement,
    ParentElement, Pixels, RenderImage, SharedString, StatefulInteractiveElement, Styled, Task, Window,
    canvas, prelude::FluentBuilder, div, px,
};

use super::{FreshSettings, pages};
use self::{board::Board, edit::Drag, save::{Feedback, Undo}};
use crate::Word;

const TALLEST: f32 = 392.0;
const SHORTEST: f32 = 128.0;
const SHARE: f32 = 0.62;
const SHARE_CLOSED: f32 = 0.45;
const LOW: f32 = 450.0;
const PANEL_ZOOM: f32 = 0.65;
const RESERVE: f32 = 298.0;
const SHORT: f32 = 450.0;
const WIDEST: f32 = super::body::FORM_WIDTH;
const LONGEST: u32 = 2048;
const OPEN: &str = "open";
const CLOSED: &str = "closed";

pub(super) struct Stage {
    island: Option<Entity<Island>>,
    wall: Wall,
    _reading: Task<()>,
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
    is_out: bool,
    sliding: Task<()>,
    idle: Vec<String>,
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

    pub(super) fn try_corner(&self, corner: Option<f64>, cx: &mut App) {
        if let Some(island) = &self.island {
            island.update(cx, |island, cx| island.try_picture_corner(corner, cx));
        }
    }

    pub(super) fn is_vertical(&self) -> bool {
        self.measured.as_ref().is_some_and(|frame| frame.vertical)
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
            island, wall, order, tabs: tabs::Tabs::new(window, cx), _reading: reading,
            board: Board::default(),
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
            is_out: false,
            sliding: Task::ready(()),
            idle: Vec::new(),
        }
    }

    fn wallpaper(cx: &mut Context<FreshSettings>) -> Task<()> {
        let file = wallpaper::file();
        cx.spawn(async move |this, cx| {
            let read = move || image(wallpaper::read(&file?, LONGEST)?);
            let wall = cx.background_spawn(async move { read() }).await;
            let _ = this.update(cx, |this: &mut FreshSettings, cx| {
                this.stage.wall = wall.map_or(Wall::Drawn, Wall::Picture);
                cx.notify();
            });
        })
    }

    pub(super) fn let_go(&mut self, cx: &mut App) {
        self.pending = None;
        self.preview(None, cx);
        if let Wall::Picture(image) = std::mem::take(&mut self.wall) {
            cx.drop_image(image, None);
        }
    }
}

impl FreshSettings {
    fn bare_desk(&self, tall: f32, cx: &App) -> DeskCard {
        DeskCard::new("desk", Word::StageName.shared(Theme::of(cx).lang), tall).wall(self.stage.wall.clone())
    }

    fn desk(&self, theme: &Rc<Theme>, tall: f32, has_dock: bool, window: &Window, cx: &Context<Self>) -> DeskCard {
        let lang = theme.lang;
        let one = f32::from(window.rem_size()) / 16.0;
        let mut card = self.bare_desk(tall, cx);
        let Some(island) = &self.stage.island else { return card };
        let is_open = island.read(cx).is_open();
        let dock = if has_dock { DeskCard::DOCK } else { 0.0 };
        let (drawn, turned, pressed) = (island.clone(), island.clone(), island.clone());
        card = card.picture(self.picture_theme(cx), move |size, _, cx| {
            let room = (f32::from(size.width), f32::from(size.height) - dock * one);
            drawn.update(cx, |island, cx| island.draw_picture_in(room, cx));
            drawn.clone().into_any_element()
        });
        if !has_dock {
            return card;
        }
        card = card
            .option(CLOSED, Word::StageClosed.shared(lang))
            .option(OPEN, Word::StageOpen.shared(lang))
            .picked(if is_open { OPEN } else { CLOSED })
            .on_pick(move |id, window, cx| {
                turned.update(cx, |island, cx| island.show_picture_open(id == OPEN, window, cx));
            });
        let Some(at) = island.read(cx).outline_drawn() else { return card };
        let card = self.link_desk(card, theme, window, cx);
        let word = if is_open { Word::StagePressToClose } else { Word::StagePressToOpen };
        card.spot(at, word.shared(lang), move |window, cx| {
            pressed.update(cx, |island, cx| island.show_picture_open(!is_open, window, cx));
        })
    }

    fn is_short(window: &Window) -> bool {
        let one = f32::from(window.rem_size()) / 16.0;
        f32::from(window.viewport_size().height) / one - Strip::HEIGHT < SHORT
    }

    pub(super) fn stage_choice(&self, lang: Lang, window: &Window, cx: &Context<Self>) -> Option<AnyElement> {
        let island = self.stage.island.as_ref().filter(|_| Self::is_short(window))?.clone();
        let options = [(CLOSED, Word::StageClosed), (OPEN, Word::StageOpen)].map(|(id, word)| Opt::new(id, word.shared(lang)));
        let now = if island.read(cx).is_open() { OPEN } else { CLOSED };
        let choice = Choice::new("stage", Word::StageName.shared(lang), options).picked([now]).on_pick(move |picks, window, cx| {
            let open = picks.first().is_some_and(|id| id.as_ref() == OPEN);
            island.update(cx, |island, cx| island.show_picture_open(open, window, cx));
        });
        Some(div().flex_none().child(choice).into_any_element())
    }

    pub(super) fn turn_stage(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(island) = &self.stage.island {
            let zoom = if matches!(self.at.as_ref(), "panel" | "tuck") { PANEL_ZOOM } else { 1.0 };
            island.update(cx, |island, cx| island.zoom_picture(zoom, cx));
        }
        let open = match self.at.as_ref() {
            pages::HOME | "panel" => true,
            crate::pages::LOOK | "bar" | "tuck" => false,
            _ => return,
        };
        self.show_stage(open, window, cx);
    }

    pub(super) fn show_stage(&self, open: bool, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(island) = &self.stage.island {
            island.update(cx, |island, cx| island.show_picture_open(open, window, cx));
        }
    }

    pub(super) fn stage_strip(&self, theme: &Rc<Theme>, window: &Window, cx: &Context<Self>) -> Option<AnyElement> {
        self.stage.island.as_ref()?;
        if self.at == "tuck" {
            return self.tuck_strip(theme, window, cx);
        }
        let (tall, has_dock): (f32, bool) = match self.at.as_ref() {
            crate::pages::LOOK | "bar" => (104.0, false),
            "panel" => (268.0, false),
            "motion" => (268.0, true),
            _ => return None,
        };
        let one = f32::from(window.rem_size()) / 16.0;
        let sheet = f32::from(window.viewport_size().height) / one - Strip::HEIGHT;
        let tall = tall.min(sheet * 0.42);
        Some(div().flex_none().px(unit(SideShell::INSET)).pt(unit(if sheet < LOW { 12.0 } else { 20.0 }))
            .child(div().w_full().max_w(unit(super::body::FORM_WIDTH)).mx_auto().child(self.desk(theme, tall, has_dock, window, cx)))
            .into_any_element())
    }

    pub(super) fn home(&self, theme: &Rc<Theme>, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let one = f32::from(window.rem_size()) / 16.0;
        let sheet = f32::from(window.viewport_size().height) / one - Strip::HEIGHT;
        let is_open = self.stage.island.as_ref().is_some_and(|island| island.read(cx).is_open());
        let tall = if self.stage.island.is_none() {
            SHORTEST
        } else {
            let share = window.use_keyed_state("desk-share", cx, |_, _| Tween::new(if is_open { SHARE } else { SHARE_CLOSED }));
            let share = share.update(cx, |share, cx| {
                share.aim(if is_open { SHARE } else { SHARE_CLOSED }, cx);
                share.now(window, cx)
            });
            (sheet * share).min(sheet - RESERVE).clamp(SHORTEST, TALLEST)
        };
        let card = self.desk(theme, tall, self.stage.island.is_some() && !Self::is_short(window), window, cx);
        let scroll = self.scroll.clone();
        let wheel = div().absolute().inset_0()
            .on_scroll(move |event, window, cx| {
                let mut offset = scroll.offset();
                offset.y = (offset.y + event.delta.pixel_delta(window.line_height()).y)
                    .clamp(-scroll.max_offset().y.abs(), px(0.0));
                scroll.set_offset(offset);
                window.refresh();
                cx.stop_propagation();
            });
        let desk = div().relative().flex_none().px(unit(SideShell::INSET))
            .pt(unit(if sheet < LOW { 12.0 } else { 24.0 }))
            .child(div().relative().w_full().max_w(unit(WIDEST)).mx_auto().child(card).child(self.landing_watch(window, cx))).child(wheel);
        let bottom = if sheet < LOW { theme.space(Size::M) } else { unit(SideShell::INSET) };
        let (above, along) = if sheet < LOW { (None, Some(desk)) } else { (Some(desk), None) };
        let editor = div().id("home-items").when(along.is_none(), |made| made.mt(theme.space(Size::M))).flex_1().min_h_0().w_full()
            .overflow_y_scroll().track_scroll(&self.scroll)
            .children(along)
            .child(div().px(unit(SideShell::INSET)).pt(theme.space(Size::M)).pb(bottom).child(div().w_full().max_w(unit(WIDEST)).mx_auto()
                .child(if is_open { self.tabs_panel(theme, window, cx) } else { self.items_panel(theme, window, cx) })));
        let this = cx.weak_entity();
        let measured = canvas(|_, _, _| (), move |_, (), window, cx| {
            let changed = this.read_with(cx, |view, cx| {
                if view.stage.drag.is_some() || view.stage.busy {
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
            .children(self.topic_feedback(theme, cx).map(super::body::docked)).child(measured).into_any_element()
    }
}
