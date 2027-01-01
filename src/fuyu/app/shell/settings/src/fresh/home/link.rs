use std::rc::Rc;

use app_kit::{
    Size, Theme,
    desk_card::{DeskCard, Glow},
    group_order::{GroupOrder, Landing, OrderHint},
};
use app_shell_ui::PictureSpots;
use gpui::{App, Bounds, Context, Entity, IntoElement, Pixels, Point, SharedString, Styled, Window, canvas, point, px, size};

use super::{FreshSettings, pages};
use crate::Word;

const THICK: f32 = 3.0;
const INSIDE: f32 = 3.0;
const ZONES: [&str; 3] = ["left", "center", "right"];

fn thirds(at: Bounds<Pixels>, vertical: bool) -> [(&'static str, Bounds<Pixels>); 3] {
    [0, 1, 2].map(|part| {
        let share = part as f32;
        let third = if vertical {
            let tall = at.size.height / 3.0;
            Bounds::new(point(at.left(), at.top() + tall * share), size(at.size.width, tall))
        } else {
            let wide = at.size.width / 3.0;
            Bounds::new(point(at.left() + wide * share, at.top()), size(wide, at.size.height))
        };
        (ZONES[part], third)
    })
}

fn mark(third: Bounds<Pixels>, vertical: bool, desk: Pixels, gap: Pixels) -> Bounds<Pixels> {
    let (thick, inside) = (px(THICK), px(INSIDE));
    if !vertical {
        return Bounds::new(point(third.left() + gap, third.top() + inside), size((third.size.width - gap * 2.0).max(thick), thick));
    }
    let left = if third.center().x < desk * 0.5 { third.left() + inside } else { third.right() - inside - thick };
    Bounds::new(point(left, third.top() + gap), size(thick, (third.size.height - gap * 2.0).max(thick)))
}

struct Picture {
    outline: Bounds<Pixels>,
    spots: PictureSpots,
    vertical: bool,
}

impl FreshSettings {
    fn linked(&self, cx: &App) -> Option<Picture> {
        if self.at != pages::HOME || !self.loaded || self.stage.busy || self.stage.unreadable || self.stage.board.invalid {
            return None;
        }
        let island = self.stage.island.as_ref()?.read(cx);
        if island.is_open() || self.side_shown() != app_shell_core::settings::Side::Closed {
            return None;
        }
        let outline = island.outline_drawn()?;
        let vertical = self.stage.measured.as_ref().is_some_and(|frame| frame.vertical);
        Some(Picture { outline, spots: island.picture_spots(), vertical })
    }

    pub(super) fn hinted(&mut self, _: &Entity<GroupOrder>, hint: &OrderHint, _: &mut Window, cx: &mut Context<Self>) {
        let OrderHint::Aim(aim) = hint;
        let aim = aim.clone().filter(|_| self.at == pages::HOME);
        if aim != self.stage.aim {
            self.stage.aim = aim;
            cx.notify();
        }
    }

    fn glow(&self, picture: &Picture, window: &Window, theme: &Theme) -> Option<(Bounds<Pixels>, Glow)> {
        let gap = theme.space(Size::S).to_pixels(window.rem_size());
        let aim = self.stage.aim.as_ref()?;
        let third = thirds(picture.outline, picture.vertical).into_iter().find(|(zone, _)| aim.as_ref() == *zone)?.1;
        Some((mark(third, picture.vertical, self.stage.desk_at.get().size.width, gap), Glow::Aim))
    }

    pub(super) fn link_desk(&self, mut card: DeskCard, theme: &Theme, window: &Window, cx: &App) -> DeskCard {
        let Some(picture) = self.linked(cx) else { return card };
        let glow = self.glow(&picture, window, theme);
        let order = &self.stage.order;
        if order.read(cx).is_dragging() {
            return card.glow(glow);
        }
        let lang = theme.lang;
        let board = &self.stage.board;
        for (id, at) in &picture.spots.items {
            if !board.items.iter().any(|item| item.id == id.as_ref()) {
                continue;
            }
            let name = format!("{} · {}", board.title(id, lang), Word::StagePickItem.text(lang));
            let (picked, hovered, one, two) = (order.clone(), order.clone(), id.clone(), id.clone());
            card = card.mark(id.clone(), *at, name, move |window, cx| {
                picked.update(cx, |order, cx| order.pick(&one, window, cx));
            }, move |over, _, cx| {
                if over && !hovered.read(cx).is_dragging() {
                    hovered.update(cx, |order, cx| order.flash_row(&two, cx));
                }
            });
        }
        card.glow(glow)
    }

    fn landing_zones(&self, window: &Window, cx: &App) -> Vec<(SharedString, Bounds<Pixels>)> {
        let Some(picture) = self.linked(cx) else { return Vec::new() };
        let reach = Theme::of(cx).space(Size::Xl).to_pixels(window.rem_size());
        let wide = picture.outline.dilate(reach);
        thirds(wide, picture.vertical).map(|(zone, at)| (zone.into(), at)).into()
    }

    pub(super) fn landing_watch(&self, window: &Window, cx: &App) -> impl IntoElement + use<> {
        let landings = self.stage.order.read(cx).landings();
        let zones = self.landing_zones(window, cx);
        let desk = Rc::clone(&self.stage.desk_at);
        canvas(move |bounds, _, _| {
            desk.set(bounds);
            landings.set(zones.iter().map(|(group, at)| Landing { at: Bounds::new(at.origin + bounds.origin, at.size), group: group.clone() }).collect());
        }, |_, (), _, _| {}).absolute().inset_0()
    }

    pub fn set_stage_glance(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.stage.side = app_shell_core::settings::Side::Peek;
        self.stage_to(false, window, cx);
        self.show_stage_peek(window, cx);
        self.fill(window, cx);
    }

    pub fn set_stage_open(&mut self, open: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.show_stage(open, window, cx);
    }

    pub fn open_drawer(&self, cx: &mut Context<Self>) {
        self.sides.update(cx, |sides, cx| sides.toggle(cx));
    }

    pub fn stage_point(&self, what: &str, cx: &App) -> Option<Point<Pixels>> {
        if let Some(id) = what.strip_prefix("pill:") {
            return Some(self.stage.order.read(cx).drawn_at(&id.to_owned().into())?.center());
        }
        let origin = self.stage.desk_at.get().origin;
        if what == "edge" {
            let at = self.stage.island.as_ref()?.read(cx).outline_drawn()?;
            return Some(point(at.right(), at.center().y) + origin);
        }
        let picture = self.linked(cx)?;
        let at = match what {
            "left" | "center" | "right" => thirds(picture.outline, picture.vertical).into_iter().find(|(zone, _)| *zone == what)?.1,
            _ => picture.spots.items.iter().find(|(key, _)| key == what)?.1,
        };
        Some(at.center() + origin)
    }
}
