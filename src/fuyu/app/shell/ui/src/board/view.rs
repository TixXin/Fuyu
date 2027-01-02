use app_kit::{
    Radius, Theme,
    button::{Button, ButtonStyle},
    empty::{Empty, EmptyKind},
    input::MenuSample,
    preview::Preview,
    unit,
};
use app_shell_core::board::{layout::Layout, plan::Plan};
use gpui::{
    Animation, AnimationExt, AnyElement, Bounds, Context, DispatchPhase, InteractiveElement,
    IntoElement, MouseButton, MouseMoveEvent, MouseUpEvent, ParentElement, Render, Role,
    StatefulInteractiveElement, Styled, Window, canvas, div, point, prelude::FluentBuilder, px,
    size,
};

use super::{
    Board, Spot,
    words::{Word, keys},
};
use crate::{island::now, letters::lettered};

pub(super) struct Drawn {
    pub id: String,
    pub index: usize,
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
}

pub(super) struct Scene {
    pub layout: Layout,
    pub files: super::files::Cards,
    pub cells: Vec<Drawn>,
    pub slot: Option<Drawn>,
    pub float: Option<Drawn>,
    pub pages: usize,
    pub free: Vec<(f64, f64)>,
}

impl Board {
    pub(super) fn scene(&mut self, cx: &gpui::App) -> Scene {
        let (length, time) = (self.length(cx), now(cx));
        let (grid, margin) = (self.grid(), self.margin());
        let scale = grid.scale;
        if self.drawn_at != (scale, margin) {
            self.drawn_at = (scale, margin);
            self.spots.clear();
            self.glides.stop();
        }
        let target = self.target();
        let carry = self.hand.carry.as_ref();
        let layout = match (target, carry) {
            (Some(target), _) => target.layout,
            (None, Some(carry)) => carry.lifted.rest.clone(),
            (None, None) => self.layout.clone(),
        };
        let plan = Plan::of(&layout, grid);
        let tools_top = self.is_editing.then(|| self.down + self.view_height());
        let above_tools = |top: f64, height: f64| match tools_top {
            Some(bottom) => top.min((bottom - height).max(self.down)),
            None => top,
        };
        let (mut cells, mut slot) = (Vec::new(), None);
        let mut free: Vec<_> = grid.slots().collect();
        let mut spots = std::collections::BTreeMap::new();
        for index in plan.on_page(self.page) {
            let id = layout.items[index].id.clone();
            let frame = plan.frame(index);
            free.retain(|(left, top)| {
                let across = (frame.left..frame.left + frame.width).contains(left);
                !(across && (frame.top..frame.top + frame.height).contains(top))
            });
            let spot = Spot {
                page: self.page,
                left: margin + frame.left * scale,
                top: frame.top * scale,
            };
            let mut drawn = Drawn {
                id: id.clone(),
                index,
                left: spot.left,
                top: spot.top - self.down,
                width: frame.width * scale,
                height: frame.height * scale,
            };
            if self.hand.carried() == Some(&id) {
                slot = Some(drawn);
                continue;
            }
            let before = self
                .spots
                .get(&id)
                .filter(|before| before.page == self.page);
            if let Some(before) = before.filter(|before| **before != spot) {
                let (x, y) = self.glides.offset(&id, length, time);
                let start = if self.at.as_ref() == Some(&id) {
                    above_tools(before.top + y, drawn.height)
                } else {
                    before.top + y
                };
                let away = (before.left + x - spot.left, start - spot.top);
                self.glides.start(&id, away.0, away.1, time);
            }
            let (x, y) = self.glides.offset(&id, length, time);
            drawn.left += x;
            drawn.top += y;
            spots.insert(id, spot);
            cells.push(drawn);
        }
        self.spots = spots;
        let float = self
            .float()
            .zip(self.hand.carry.as_ref())
            .map(|(spot, carry)| {
                let cells = carry.lifted.item.size;
                let height = app_shell_core::board::size::length(cells.rows()) * scale;
                Drawn {
                    id: carry.id.clone(),
                    index: layout.index(&carry.id).unwrap_or(layout.items.len()),
                    left: spot.left,
                    top: above_tools(spot.top, height) - self.down,
                    width: app_shell_core::board::size::length(cells.columns()) * scale,
                    height,
                }
            });
        Scene {
            files: super::files::Cards::default(),
            pages: plan.pages().max(self.page + 1),
            layout,
            cells,
            slot,
            float,
            free,
        }
    }

    fn eyes(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let board = cx.entity().downgrade();
        let measured = board.clone();
        canvas(
            move |bounds: Bounds<gpui::Pixels>, _, cx| {
                drop(measured.update(cx, |board, cx| board.set_origin(bounds.origin, cx)));
            },
            move |_, (), window, _| {
                let pressing = board.clone();
                window.on_mouse_event(move |event: &gpui::MouseDownEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture && event.button == MouseButton::Left {
                        let menu = MenuSample::take(window, cx);
                        drop(pressing.update(cx, |board, _| board.hand.begin_press(menu)));
                    }
                });
                let moving = board.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                    if phase == DispatchPhase::Capture {
                        drop(moving.update(cx, |board, cx| board.pointer_moved(event, cx)));
                    }
                });
                window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture && event.button == MouseButton::Left {
                        drop(board.update(cx, |board, cx| board.let_go(window, cx)));
                    }
                });
            },
        )
        .absolute()
        .size_full()
    }

    fn empty(&self, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let can_add = !self.kinds.is_empty();
        let hint = if can_add {
            if self.is_glance { Word::GlanceHint } else { Word::EmptyHint }
        } else {
            Word::NoneHint
        };
        let cleared = self.arrival.as_ref().is_some_and(|here| here.chosen);
        let title = if cleared { Word::Cleared } else { Word::Empty }.text(theme.lang);
        let mut empty = Empty::new("empty", EmptyKind::Nothing, title).hint(hint.text(theme.lang));
        if can_add && !self.is_editing {
            let board = cx.entity().downgrade();
            let add = Button::new("add-first", Word::Add.text(theme.lang))
                .style(ButtonStyle::Primary)
                .icon("plus")
                .on_press(move |window, cx| {
                    drop(board.update(cx, |board, cx| {
                        let room = board.board_room();
                        let (wide, tall) = (room.width as f32, room.height as f32);
                        let middle = board.origin + point(px(wide / 2.0), px(tall / 2.0));
                        let place = Bounds::new(middle, size(px(1.0), px(1.0)));
                        board.open_adding(place, window, cx);
                    }));
                });
            empty = empty.action(add);
        }
        div()
            .w_full()
            .h(px(self.view_height() as f32))
            .flex()
            .items_center()
            .justify_center()
            .overflow_hidden()
            .child(empty)
            .into_any_element()
    }

    fn slots(&self, free: &[(f64, f64)], theme: &Theme) -> Vec<AnyElement> {
        let (grid, margin) = (self.grid(), self.margin());
        let side = (app_shell_core::board::size::CELL * grid.scale) as f32;
        let slot = |&(left, top): &(f64, f64)| {
            div()
                .absolute()
                .left(px((margin + left * grid.scale) as f32))
                .top(px((top * grid.scale - self.down) as f32))
                .size(px(side))
                .rounded(theme.radius(Radius::Large))
                .border_1()
                .border_dashed()
                .border_color(theme.colors.line)
                .into_any_element()
        };
        free.iter().map(slot).collect()
    }
}

impl Board {
    fn draw(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        self.bind_window(window, cx);
        self.track_cards(window, cx);
        let theme = Theme::of(cx);
        let lang = theme.lang;
        self.sync_above(&theme, window, cx);
        let scene = self.scene(cx);
        let moving = self.glides.settle(self.length(cx), now(cx));
        if moving {
            window.request_animation_frame();
        }
        let is_empty = self.layout.items.is_empty();
        let interactive = !self.is_picture();
        let is_walked = interactive && self.focus.is_focused(window) && window.last_input_was_keyboard();
        let slots = if self.is_editing && !is_empty {
            self.slots(&scene.free, &theme)
        } else {
            Vec::new()
        };
        let slot = scene.slot.as_ref().map(|slot| {
            super::cell::placed(slot)
                .rounded(theme.radius(Radius::Large))
                .border_2()
                .border_dashed()
                .border_color(theme.colors.accent)
                .bg(theme.wash(app_kit::Tone::Accent))
        });
        let watch = self.watch_cards(&scene, &theme, window, cx);
        let cells: Vec<_> = scene
            .cells
            .iter()
            .map(|drawn| self.cell(drawn, &scene, is_walked, &theme, window, cx))
            .collect();
        let float = scene
            .float
            .as_ref()
            .map(|drawn| self.cell(drawn, &scene, is_walked, &theme, window, cx));
        let still = self.is_picture() || self.home_reduced() || cx.reduce_motion();
        self.check_painted_menu(window, cx);
        let files = scene.files.clone();
        let is_cut = self.is_editing || self.deepest() > 0.0 || (moving && self.below() > 0.0);
        let page = div()
            .when_some(watch.as_ref(), |page, watch| watch.measure(page))
            .id("widgets")
            .role(Role::List)
            .aria_label(self.title().text(lang))
            .when(is_cut, |page| {
                page.a11y_synthetic_children(|tree| tree.parent_node().set_clips_children())
            })
            .absolute()
            .size_full()
            .children(cells);
        let page = if still {
            files.show(!moving);
            page.when_some(watch.as_ref(), |page, watch| page.child(watch.finish(1.0)))
                .into_any_element()
        } else {
            let fade = Animation::new(theme.motion.base).with_easing(gpui::ease_out_quint());
            page.with_animation(("page", self.turned), fade, move |page, share| {
                files.show(!moving && share >= 1.0);
                page.opacity(share).when_some(watch.as_ref(), |page, watch| {
                    page.child(watch.finish(share))
                })
            })
            .into_any_element()
        };
        let window_on_page = div()
            .absolute()
            .w_full()
            .h(px(self.view_height() as f32))
            .when(is_cut, |made| made.overflow_hidden())
            .children(slots)
            .children(slot)
            .map(|made| {
                if is_empty {
                    made.child(self.empty(&theme, cx))
                } else {
                    made.child(page)
                }
            })
            .children(float);
        let bar = self.bar(&scene, &theme, cx).map(|bar| {
            let (role, label) = if self.is_editing {
                (Role::Toolbar, Word::Edit)
            } else {
                (Role::Group, self.title())
            };
            div()
                .id("board-bar")
                .role(role)
                .aria_label(label.text(lang))
                .absolute()
                .bottom_0()
                .w_full()
                .h(px(self.below() as f32))
                .child(bar)
        });
        let is_plain = is_walked && (!self.is_editing || self.at.is_none());
        let board = lettered(&theme)
            .id("board")
            .role(Role::Group)
            .aria_label(self.title().text(lang))
            .when(self.is_editing, |made| {
                made.aria_description(keys(lang))
            })
            .relative()
            .w(px(self.room.width as f32))
            .h(px(self.board_room().height as f32))
            .when(interactive, |made| {
                if self.stands_still() {
                    return made.track_focus(&self.focus).child(self.eyes(cx));
                }
                made.track_focus(&self.focus)
                    .tab_index(0)
                    .on_key_down(cx.listener(Self::key_down))
                    .on_scroll(cx.listener(Self::scrolled))
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(|board, event: &gpui::MouseDownEvent, window, cx| {
                            cx.stop_propagation();
                            let place = Bounds::new(event.position, size(px(1.0), px(1.0)));
                            board.open_menu(None, place, window, cx);
                        }),
                    )
                    .child(self.eyes(cx))
            })
            .child(window_on_page)
            .children(bar)
            .when(is_plain, |made| {
                let ring = div()
                    .absolute()
                    .size_full()
                    .rounded(theme.radius(Radius::Large));
                made.child(ring.border_2().border_color(theme.colors.focus))
            })
            .children(self.menu().cloned());
        let body = self.greeted(board.into_any_element(), &theme, window, cx);
        if !interactive {
            return body;
        }
        self.receive_files(body, scene, window, cx)
    }
}

impl Render for Board {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.is_picture() {
            return self.draw(window, cx);
        }
        let board = cx.entity();
        let name = self.title().text(Theme::of(cx).lang);
        let (width, height) = (self.room.width as f32, self.room.height as f32);
        let scale = f32::from(unit(1.0).to_pixels(window.rem_size()));
        let preview = Preview::new("board-preview", name, (width / scale, height / scale), move |window, cx| {
            board.update(cx, |board, cx| board.draw(window, cx))
        });
        div()
            .w(px(width))
            .h(px(height))
            .on_drop(|_: &gpui::ExternalPaths, _, _| {})
            .child(preview)
            .into_any_element()
    }
}
