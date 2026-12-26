use std::{rc::Rc, sync::Arc, time::Duration};

use app_kit::{
    Theme,
    desk_card::{DeskCard, Wall},
    side_shell::SideShell,
    strip::Strip,
    unit,
};
use app_shell_native::wallpaper::{self, Picture};
use app_shell_ui::Island;
use gpui::{
    AnyElement, App, AppContext, Context, Entity, ImageFrame, IntoElement, ParentElement,
    RenderImage, Styled, Task, Window, div,
};

use super::FreshSettings;
use crate::Word;

const TALLEST: f32 = 392.0;
const SHORTEST: f32 = 230.0;
const SHARE: f32 = 0.62;
const LONGEST: u32 = 2048;
const OPEN: &str = "open";
const CLOSED: &str = "closed";

pub(super) struct Stage {
    island: Option<Entity<Island>>,
    wall: Wall,
    _reading: Task<()>,
}

fn image(picture: Picture) -> Option<Arc<RenderImage>> {
    let Picture { width, height, bgra } = picture;
    let frame = ImageFrame::from_bgra(width, height, bgra, Duration::ZERO).ok()?;
    Some(Arc::new(RenderImage::from_frames([frame])))
}

impl Stage {
    pub(super) fn new(real: Option<&Entity<Island>>, cx: &mut Context<FreshSettings>) -> Self {
        let file = wallpaper::file();
        let reading = cx.spawn(async move |this, cx| {
            let read = move || image(wallpaper::read(&file?, LONGEST)?);
            let wall = cx.background_spawn(async move { read() }).await;
            let _ = this.update(cx, |this: &mut FreshSettings, cx| {
                this.stage.wall = wall.map_or(Wall::Drawn, Wall::Picture);
                cx.notify();
            });
        });
        Self {
            island: real.map(|real| Island::picture_of(real, cx)),
            wall: Wall::Coming,
            _reading: reading,
        }
    }

    pub(super) fn let_go(&mut self, cx: &mut App) {
        if let Wall::Picture(image) = std::mem::take(&mut self.wall) {
            cx.drop_image(image, None);
        }
    }
}

impl FreshSettings {
    pub(super) fn home(&self, theme: &Rc<Theme>, window: &Window, cx: &Context<Self>) -> AnyElement {
        let lang = theme.lang;
        let one = f32::from(window.rem_size()) / 16.0;
        let sheet = f32::from(window.viewport_size().height) / one - Strip::HEIGHT;
        let tall = (sheet * SHARE).clamp(SHORTEST, TALLEST);
        let is_open = self.stage.island.as_ref().is_some_and(|island| island.read(cx).is_open());
        let mut card = DeskCard::new("desk", Word::StageName.shared(lang), tall).wall(self.stage.wall.clone());
        if let Some(island) = &self.stage.island {
            let (drawn, turned, pressed) = (island.clone(), island.clone(), island.clone());
            card = card
                .picture(Rc::clone(theme), move |size, _, cx| {
                    let room = (f32::from(size.width), f32::from(size.height) - DeskCard::DOCK * one);
                    drawn.update(cx, |island, cx| island.draw_picture_in(room, cx));
                    drawn.clone().into_any_element()
                })
                .option(CLOSED, Word::StageClosed.shared(lang))
                .option(OPEN, Word::StageOpen.shared(lang))
                .picked(if is_open { OPEN } else { CLOSED })
                .on_pick(move |id, window, cx| {
                    turned.update(cx, |island, cx| island.show_picture_open(id == OPEN, window, cx));
                });
            if let Some(at) = island.read(cx).outline_drawn() {
                let word = if is_open { Word::StagePressToClose } else { Word::StagePressToOpen };
                card = card.spot(at, word.shared(lang), move |window, cx| {
                    pressed.update(cx, |island, cx| island.show_picture_open(!is_open, window, cx));
                });
            }
        }
        div().px(unit(SideShell::INSET)).pt(unit(24.0)).child(card).into_any_element()
    }
}
