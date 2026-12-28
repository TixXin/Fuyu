mod board;
mod edit;
mod idle;
mod link;
mod panel;
mod pull;
mod save;
mod tabs;
mod tuck;

use std::{cell::Cell, rc::Rc, sync::Arc, time::Duration};

use app_kit::{
    Size, Theme, Tone,
    button::Button,
    desk_card::{DeskCard, Wall},
    empty::{Empty, EmptyKind},
    group_order::{GroupOrder, OrderSpec},
    side_shell::SideShell,
    strip::Strip,
    tab_pill::TabPill,
    text::Text,
    unit,
};
use app_shell_native::wallpaper::{self, Picture};
use app_shell_core::bar::items::Placement;
use app_shell_ui::{BarFrame, Island};
use gpui::{
    AnyElement, App, AppContext, Bounds, Context, Entity, ImageFrame, InteractiveElement, IntoElement,
    ParentElement, Pixels, RenderImage, Role, SharedString, StatefulInteractiveElement, Styled, Task, Window,
    canvas, prelude::FluentBuilder, div, px,
};

use super::{FreshSettings, pages, undo::KEYS as UNDO_KEYS};
use self::{board::Board, edit::Drag, save::{Feedback, Undo}};
use crate::Word;

const TALLEST: f32 = 360.0;
const SHORTEST: f32 = 128.0;
const SHARE: f32 = 0.42;
const LOW: f32 = 450.0;
const PANEL_ZOOM: f32 = 0.65;
const ROOMY: f32 = 720.0;
const CAPTION: f32 = 46.0;
const WIDEST: f32 = super::body::FORM_WIDTH;
const LONGEST: u32 = 2048;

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
    pulling: Option<pull::Pulling>,
    pub(super) stays: bool,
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

    pub(super) const fn is_busy(&self) -> bool {
        self.busy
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
            pulling: None,
            stays: false,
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

    fn desk(&self, theme: &Rc<Theme>, tall: f32, window: &Window, cx: &Context<Self>) -> DeskCard {
        let lang = theme.lang;
        let mut card = self.bare_desk(tall, cx);
        let Some(island) = &self.stage.island else { return card };
        let is_open = island.read(cx).is_open();
        let drawn = island.clone();
        card = card.picture(self.picture_theme(cx), move |size, _, cx| {
            let room = (f32::from(size.width), f32::from(size.height));
            drawn.update(cx, |island, cx| island.draw_picture_in(room, cx));
            drawn.clone().into_any_element()
        });
        let Some(at) = island.read(cx).outline_drawn() else { return card };
        let card = self.link_desk(card, theme, window, cx);
        let word = if is_open { Word::StagePressToClose } else { Word::StagePressToOpen };
        let is_sizing = matches!(self.at.as_ref(), pages::BAR | pages::OPEN_PANEL);
        let caption = if let Some(tried) = self.tried {
            crate::row::say(tried.name, lang)
        } else if is_sizing {
            format!("{} · {} · {}", self.size_said(is_open, at, cx), Word::StagePull.text(lang), word.text(lang)).into()
        } else {
            word.shared(lang)
        };
        let (pressed, pulled) = (cx.weak_entity(), cx.weak_entity());
        let one = f32::from(window.rem_size()) / 16.0;
        let has_room = f32::from(at.bottom()) / one + CAPTION <= tall;
        let card = if has_room { card.caption(caption) } else { card };
        let card = card.spot(at, word.shared(lang), move |window, cx| {
            let _ = pressed.update(cx, |this, cx| this.turn_island(!is_open, window, cx));
        });
        let is_middle = (at.center().x - self.stage.desk_at.get().size.width * 0.5).abs() < px(3.0);
        if !is_sizing || self.stage.is_vertical() || !is_middle {
            return card;
        }
        card.pulls(at, move |pull, window, cx| {
            let _ = pulled.update(cx, |this, cx| this.pull(pull, window, cx));
        })
    }

    fn size_said(&self, is_open: bool, at: Bounds<Pixels>, cx: &App) -> String {
        match &self.stage.island {
            Some(island) if is_open => {
                let size = island.read(cx).picture_size();
                format!("{:.0} × {:.0}", size.width, size.height)
            }
            _ => format!("{:.0} × {:.0}", f32::from(at.size.width), f32::from(at.size.height)),
        }
    }

    fn turn_island(&mut self, open: bool, window: &mut Window, cx: &mut Context<Self>) {
        match self.at.as_ref() {
            pages::BAR if open => self.go(pages::OPEN_PANEL.into(), window, cx),
            pages::OPEN_PANEL if !open => self.go(pages::BAR.into(), window, cx),
            _ => self.show_stage(open, window, cx),
        }
    }

    pub(super) fn turn_stage(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(island) = &self.stage.island {
            let zoom = if self.at == "tuck" { PANEL_ZOOM } else { 1.0 };
            island.update(cx, |island, cx| island.zoom_picture(zoom, cx));
        }
        let open = match self.at.as_ref() {
            pages::OPEN_PANEL => true,
            pages::BAR | "tuck" => false,
            page if pages::is_tab(page) && !self.stage.stays => true,
            _ => return,
        };
        self.show_stage(open, window, cx);
    }

    pub(super) fn show_stage(&self, open: bool, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(island) = &self.stage.island {
            island.update(cx, |island, cx| island.show_picture_open(open, window, cx));
        }
    }

    fn tab_row(&self, theme: &Theme, window: &Window, cx: &Context<Self>) -> AnyElement {
        let lang = theme.lang;
        let one = f32::from(window.rem_size()) / 16.0;
        let is_wide = f32::from(window.viewport_size().width) / one >= ROOMY;
        let this = cx.weak_entity();
        let (at, is_open) = (self.at.as_ref(), self.stage.is_open(cx));
        let picked = if at == pages::OPEN_PANEL { pages::BAR } else { at };
        let tabs = TabPill::new("home-tabs", Word::TabGroup.shared(lang)).icons(is_wide)
            .tab(pages::HOME, Word::TabItems.shared(lang), "layout-grid")
            .tab(pages::THEMES, Word::Themes.shared(lang), "palette")
            .tab(crate::pages::LOOK, Word::TabPaint.shared(lang), "type")
            .tab(pages::BAR, Word::TabSize.shared(lang), "scaling")
            .tab(pages::MOTION, Word::TabMotion.shared(lang), "sparkles")
            .tab(pages::BEHAVIOR, Word::TabBehavior.shared(lang), "mouse-pointer-click")
            .picked(picked.to_owned())
            .on_pick(move |id, window, cx| {
                let to = if id == pages::BAR && is_open { pages::OPEN_PANEL.into() } else { id };
                let _ = this.update(cx, |this, cx| this.go(to, window, cx));
            });
        let news = self.tab_news(lang).map(|(message, can_undo)| {
            let this = cx.weak_entity();
            let undo = can_undo.then(|| Button::undo("undo-tab", Word::UndoSetting.shared(lang), UNDO_KEYS).on_press(move |window, cx| {
                let _ = this.update(cx, |this, cx| this.undo_tab(window, cx));
            }));
            div().id("tab-news").role(Role::Status).aria_label(message.clone()).min_w_0().flex().items_center().gap(theme.space(Size::S))
                .children(is_wide.then(|| div().min_w_0().child(Text::plain("message", message).size(Size::S).paint(Tone::Dim).lines(1))))
                .children(undo.map(|undo| div().flex_none().child(undo)))
        });
        div().w_full().flex().flex_wrap().items_center().justify_between().gap(theme.space(Size::S)).child(tabs).children(news).into_any_element()
    }

    fn tab_body(&self, theme: &Rc<Theme>, window: &Window, cx: &Context<Self>) -> AnyElement {
        if self.at == pages::HOME {
            return if self.stage.is_open(cx) { self.tabs_panel(theme) } else { self.items_panel(theme, cx) };
        }
        if !self.loaded {
            return Empty::new("loading", EmptyKind::Loading, "").rows(3).into_any_element();
        }
        if self.at == pages::THEMES {
            return self.themes(theme, window, cx);
        }
        div().w_full().flex().flex_col().gap(theme.space(Size::L)).children(self.topic_links(theme, cx))
            .children((!self.bare).then(|| self.form.clone())).into_any_element()
    }

    fn tab_trouble(&self, theme: &Theme, cx: &Context<Self>) -> Option<AnyElement> {
        if self.at == pages::BEHAVIOR {
            return self.gesture_news(theme).map(super::body::docked);
        }
        if self.at != crate::pages::LOOK || !self.appearance.has_trouble() {
            return None;
        }
        let told = self.appearance.feedback(&self.known.look, "", theme, cx);
        Some(super::body::docked(div().w_full().flex().flex_col().gap(theme.space(Size::S)).children(told).into_any_element()))
    }

    pub(super) fn home(&self, theme: &Rc<Theme>, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let one = f32::from(window.rem_size()) / 16.0;
        let sheet = f32::from(window.viewport_size().height) / one - Strip::HEIGHT;
        let tall = if self.stage.island.is_none() {
            SHORTEST
        } else {
            (sheet * SHARE).clamp(SHORTEST, TALLEST)
        };
        let card = self.desk(theme, tall, window, cx);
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
        let row = div().flex_none().px(unit(SideShell::INSET)).pt(unit(14.0))
            .child(div().w_full().max_w(unit(WIDEST)).mx_auto().child(self.tab_row(theme, window, cx)));
        let bottom = if sheet < LOW { theme.space(Size::M) } else { unit(SideShell::INSET) };
        let (above, along) = if sheet < LOW { (None, Some([desk, row])) } else { (Some([desk, row]), None) };
        let editor = div().id("home-items").when(along.is_none(), |made| made.mt(theme.space(Size::Xs))).flex_1().min_h_0().w_full()
            .overflow_y_scroll().track_scroll(&self.scroll)
            .children(along.into_iter().flatten())
            .child(div().px(unit(SideShell::INSET)).pt(theme.space(Size::M)).pb(bottom).child(div().w_full().max_w(unit(WIDEST)).mx_auto()
                .child(self.tab_body(theme, window, cx))));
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
        div().relative().size_full().flex().flex_col().children(above.into_iter().flatten()).child(editor)
            .children(self.tab_trouble(theme, cx)).child(measured).into_any_element()
    }
}
