use app_kit::badge::measuring;
use app_shell_core::{bar::line::LineSize, motion::shape::Frame, pages::layout::Step};
use gpui::{
    AnyElement, AvailableSpace, Context, DragMoveEvent, ExternalPaths, InteractiveElement,
    IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, ParentElement, Render,
    Role, StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px, size,
    transparent_black,
};

use super::{Face, Island, files::ring, now};
use crate::{
    banner::{Card, WIDTH},
    bar::{Bar, measured_plan},
    drag::hand,
    host::{Notice, PageEntry},
    outline::{behind, ground, outline},
    panel::{Panel, SIDE},
    words::Word,
};

const CARD_SHARE: f64 = 0.6;
const CARD_SHARE_IN_PANEL: f64 = 0.45;

impl Island {
    fn notice(&self) -> Option<Notice> {
        if let Some(said) = self.said_as_a_card() {
            return Some(said);
        }
        let shown = self.desk.banners().shown().filter(|_| self.draws_a_card());
        shown
            .and_then(|banner| {
                self.notices
                    .iter()
                    .find(|notice| notice.banner.is(&banner.plugin, &banner.id))
                    .cloned()
            })
            .or_else(|| self.leaving.clone())
    }

    fn card(
        &self,
        notice: &Notice,
        width: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = Self::theme(cx);
        let card = Card {
            notice,
            more: self.desk.banners().more(),
            width,
            inside_panel: false,
            notch: self.lines.notch(),
            tallest: (self.room.height * CARD_SHARE) as f32,
            scroll: &self.shown.scroll,
            has_more: self.shown.has_more,
            is_read: self.shown.is_read(),
            asking: self.shown.asking.as_ref(),
            can_open: self.can_open_notice(notice),
        };
        card.draw(self.host.as_ref(), &theme, window, cx)
    }

    fn card_or_list(
        &self,
        notice: Option<&Notice>,
        width: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        match notice {
            Some(notice) => self.card(notice, width, window, cx),
            None => self.more_card(width, cx),
        }
    }

    fn panel(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = Self::theme(cx);
        let size = self.panel_size();
        let notice = self
            .notice()
            .filter(|_| self.desk.banners().shown().is_some());
        let order = self.book().header();
        let panel = Panel {
            width: size.width as f32,
            height: size.height as f32,
            pages: order.iter().filter_map(|key| self.entry(key)).collect(),
            active: self.active_entry(),
            card: notice.as_ref().map(|notice| Card {
                notice,
                more: self.desk.banners().more(),
                width: size.width as f32 - 2.0 * SIDE,
                inside_panel: true,
                notch: None,
                tallest: (size.height * CARD_SHARE_IN_PANEL) as f32,
                scroll: &self.shown.scroll,
                has_more: self.shown.has_more,
                is_read: self.shown.is_read(),
                asking: self.shown.asking.as_ref(),
                can_open: self.can_open_notice(notice),
            }),
            headers: self.draw_headers(window, cx),
            shows_fold: self.collapse_rules().shows_button(),
            beside: self.beside(),
            hovered: self.session.is_hovering(),
            pulse: self.pulse,
            turned: self.turned,
            scroll: &self.scroll,
            notch: self.lines.notch(),
            share: self.picture_share(),
        };
        panel.draw(self.host.as_ref(), &theme, window, cx)
    }

    fn beside(&self) -> Option<[&PageEntry; 2]> {
        if !self.settings.arrows || self.pages.len() < 2 {
            return None;
        }
        let (book, active) = (self.book(), self.active.as_deref()?);
        let page = |step| self.entry(book.cycle(active, step)?);
        Some([page(Step::Back)?, page(Step::Forward)?])
    }

    fn keep_moving(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.moving(now(cx), cx) {
            cx.on_next_frame(window, |_, _, cx| cx.notify());
        } else {
            if self.face != Face::Card {
                self.leaving = None;
            }
            if self.needs_repaint && !self.is_open() {
                self.needs_repaint = false;
                let wait = Self::theme(cx).motion.echo / 2;
                self.repaint = Some(cx.spawn_in(window, async move |island, cx| {
                    cx.background_executor().timer(wait).await;
                    drop(island.update_in(cx, |island, window, cx| {
                        if !island.is_open() && !island.is_hidden() {
                            window.refresh();
                            cx.notify();
                        }
                    }));
                }));
            }
        }
    }

    fn watch_window_edge(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let inside = window.is_window_hovered();
        let turned = std::mem::replace(&mut self.pointer_was_in_window, inside) != inside;
        if turned && (!inside || cfg!(windows)) {
            cx.defer_in(window, move |island, window, cx| {
                let at = window.mouse_position();
                let at = inside.then(|| (f64::from(f32::from(at.x)), f64::from(f32::from(at.y))));
                island.pointer_seen(at, window, cx)
            });
        }
    }

    fn frame(&mut self, window: &mut Window, cx: &mut Context<Self>) -> (Frame, Option<Notice>) {
        let theme = Self::theme(cx);
        #[cfg(target_os = "macos")]
        self.step_mac(cx);
        self.step_line(cx);
        #[cfg(target_os = "macos")]
        let space_measured = self.mac_space_measured(&theme, window, cx);
        #[cfg(not(target_os = "macos"))]
        let space_measured: Option<(gpui::SharedString, f64)> = None;
        let measured = if self.desk.banners().shown().is_some_and(|banner| self.previews(banner)) {
            self.lines.measured(&theme, window, cx)
        } else {
            space_measured.or_else(|| self.lines.measured(&theme, window, cx))
        };
        let line = measured.as_ref().map(|(measure, natural)| LineSize {
            measure,
            natural: *natural,
        });
        let scale = self.settings.collapsed_scale;
        let notch = self.lines.notch().map(|notch| app_shell_core::place::Notch {
            width: notch.width / scale, ..notch
        });
        let room = (self.room.width / scale, notch);
        let plans = measured_plan(&self.trail, &self.settings, room, line, &theme, window, cx);
        self.plan = plans.with_line;
        self.plan.width *= scale;
        self.plan.line *= scale;
        self.bare_width = plans.bare_width * scale;
        if self.flashing() {
            let notch = self.lines.notch().map_or(0.0, |notch| notch.width);
            let width = (notch + WIDTH * scale).min((self.room.width - 32.0).max(0.0));
            self.plan.width = self.plan.width.max(width);
        } else if self.shows_column() {
            self.plan_column();
        }
        let notice = self.notice();
        let width = WIDTH.max(self.bare_width) as f32;
        let lists = notice.is_none() && self.lists_more();
        let card_height = (notice.is_some() || lists).then(|| {
            let room = size(
                AvailableSpace::Definite(px(width)),
                AvailableSpace::MaxContent,
            );
            let mut card = self.card_or_list(notice.as_ref(), width, window, cx);
            let drawn = measuring(window, cx, |window, cx| {
                card.layout_as_root(room, window, cx)
            });
            f64::from(f32::from(drawn.height))
        });
        let lengths = Self::theme(cx).motion;
        let frame = self.aim(card_height, &lengths, cx.reduce_motion(), now(cx));
        (frame, notice)
    }
}

fn spot(event: &MouseMoveEvent) -> (f64, f64) {
    let at = event.position;
    (f64::from(f32::from(at.x)), f64::from(f32::from(at.y)))
}

impl Render for Island {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.relay == Some(window.window_handle()) {
            return div().into_any_element();
        }
        #[cfg(test)]
        self.draws.set(self.draws.get() + 1);
        self.popups.clear();
        self.window.set(Some(window.window_handle()));
        if self.picture.is_none() {
            self.watch_window_edge(window, cx);
        }
        self.turn_to_card(window, cx);
        let theme = Self::theme(cx);
        let (frame, notice) = self.frame(window, cx);
        let (ground_opacity, opacity) = self.see_through(window, cx);
        if self.picture.is_none() {
            let stage = window.viewport_size();
            self.put.drawn_in(stage.width.into(), stage.height.into());
        }
        let corner = self.put.spot_of((frame.shape.width, frame.shape.height));
        let shape = outline(frame.shape, corner, self.put.hugs_the_top());
        let shape = match self.lines.notch() {
            Some(notch) => behind(notch, shape),
            None => shape,
        };
        self.cut_window(shape);
        self.put_down(window, cx);
        self.keep_moving(window, cx);
        let layer = |width: f32, opacity: f64, inside: AnyElement| {
            div()
                .absolute()
                .top_0()
                .left(px((shape.width - width) / 2.0))
                .opacity(opacity as f32)
                .child(inside)
        };
        let scaled = |scale: f64, child: AnyElement| app_kit::smaller(scale as f32, child).into_any_element();
        let collapsed = (frame.collapsed > 0.0).then(|| {
            if let Some(inside) = self.draw_flash(&theme, cx) {
                let inside = scaled(self.settings.collapsed_scale, inside);
                return layer(self.plan.width as f32, frame.collapsed, inside);
            }
            if self.shows_column() {
                let column = self.draw_column(&theme, cx);
                let inside = scaled(self.settings.collapsed_scale, column);
                return layer(self.bar_size().0 as f32, frame.collapsed, inside);
            }
            #[cfg(target_os = "macos")]
            let space_line = self.draw_mac_space_row(&theme);
            #[cfg(not(target_os = "macos"))]
            let space_line: Option<AnyElement> = None;
            let space_line = space_line.filter(|_| !self.desk.banners().shown().is_some_and(|banner| self.previews(banner)));
            let show_line = self.face != Face::Peek || self.lines.notch().is_none();
            let bar = Bar {
                trail: &self.trail,
                plan: &self.plan,
                settings: &self.settings,
                height: self.bar_height(),
                notch: self.lines.notch(),
                line: show_line
                    .then(|| space_line.or_else(|| self.draw_line(&theme, window, cx)))
                    .flatten(),
                buttons: &self.aiming.buttons,
                items: &self.peek.item_spots,
            };
            let inside = scaled(self.settings.collapsed_scale, bar.draw(&theme, cx));
            layer(self.plan.width as f32, frame.collapsed, inside)
        });
        let expanded = (frame.expanded > 0.0)
            .then(|| match self.big {
                Face::Peek => {
                    let (width, _) = self.peek_size();
                    let inside = self.draw_peek(&theme, cx);
                    Some(layer(width as f32, frame.expanded, inside))
                }
                Face::Card => {
                    let width = WIDTH.max(self.bare_width) as f32;
                    let inside = self.card_or_list(notice.as_ref(), width, window, cx);
                    Some(layer(width, frame.expanded, inside))
                }
                Face::Panel => {
                    let width = self.panel_size().width as f32;
                    let inside = scaled(self.panel_scale(), self.panel(window, cx));
                    Some(layer(width, frame.expanded, inside))
                }
                _ => None,
            })
            .flatten();
        #[cfg(target_os = "macos")]
        let sweep = self.draw_mac_sweep(&theme, (shape.width, shape.height), cx);
        #[cfg(not(target_os = "macos"))]
        let sweep: Option<AnyElement> = None;
        let (color, lights) = self.draw_lights(&theme, shape, window, cx);
        let island = div()
            .id("island")
            .role(Role::Group)
            .aria_label(Word::Island.shared(theme.lang))
            .relative()
            .size_full()
            .overflow_hidden()
            .on_scroll(cx.listener(Self::scrolled))
            .children(expanded)
            .children({
                let presses = matches!(self.face, Face::Bar | Face::Strip | Face::Peek);
                (presses && self.picture.is_none()).then(|| {
                    let ring = theme.colors.focus;
                    let bar_only = self.face == Face::Peek;
                    let height = if bar_only {
                        px(self.bar_height() as f32)
                    } else {
                        px(shape.height)
                    };
                    div()
                        .id("open")
                        .role(Role::Button)
                        .aria_label(Word::Open.shared(theme.lang))
                        .aria_expanded(false)
                        .tab_index(0)
                        .absolute()
                        .top_0()
                        .left_0()
                        .w_full()
                        .h(height)
                        .rounded_t(px(shape.top_radius))
                        .when(!bar_only, |made| made.rounded_b(px(shape.bottom_radius)))
                        .border_1()
                        .border_color(transparent_black())
                        .focus_visible(move |style| style.border_color(ring))
                        .cursor_pointer()
                        .on_mouse_down(MouseButton::Left, cx.listener(Self::hand_down))
                        .on_click(cx.listener(Self::island_clicked))
                        .on_aux_click(cx.listener(Self::island_aux_clicked))
                })
            })
            .children(collapsed)
            .children(sweep)
            .children(lights)
            .when(self.files.is_ringed(), |made| {
                made.child(ring(
                    &theme,
                    (shape.width, shape.height),
                    shape.bottom_radius,
                ))
            })
            .on_drop(cx.listener(|island, paths: &ExternalPaths, window, cx| {
                island.files_dropped(paths, window, cx)
            }))
            .children(self.said_over(&theme))
            .children(self.grips(&theme, shape))
            .children(self.size_menu(&theme, cx));
        let color = color.opacity(ground_opacity);
        let island = div()
            .absolute()
            .left(px(shape.left))
            .top(px(shape.top))
            .w(px(shape.width))
            .h(px(shape.height))
            .child(app_kit::stage(theme, island).track_popups(Some(self.popups.clone())));
        if self.picture.is_some() {
            return div()
                .size_full()
                .opacity(opacity)
                .child(ground(shape, color))
                .child(island)
                .into_any_element();
        }
        div()
            .size_full()
            .when(opacity < 1.0, |made| made.opacity(opacity))
            .capture_key_down(cx.listener(|island, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key != "escape" {
                    island.take_over_panel();
                }
                island.touched(cx);
                if event.keystroke.modifiers.alt || event.keystroke.key == "alt" {
                    island.set_alt_down(true, window, cx);
                }
            }))
            .capture_any_mouse_down(cx.listener(|island, event: &MouseDownEvent, window, cx| {
                island.take_over_panel();
                if island.size_press(event, window, cx) {
                    cx.stop_propagation();
                    return;
                }
                island.presses.pressed(event.button == MouseButton::Left, island.popups.is_open(), now(cx));
                island.peek_mouse_down(event.position, window, cx);
                island.pressing(true, window, cx);
            }))
            .capture_any_mouse_up(cx.listener(|island, _, window, cx| {
                island.files_let_go(window, cx);
                island.pressing(false, window, cx);
            }))
            .on_modifiers_changed(cx.listener(Self::modifiers_changed))
            .on_key_down(cx.listener(Self::key_down))
            .on_drag_move(cx.listener(
                |island, moved: &DragMoveEvent<ExternalPaths>, window, cx| {
                    island.files_moved(spot(&moved.event), window, cx);
                },
            ))
            .on_file_drop_exit(cx.listener(|island, _, window, cx| island.files_left(window, cx)))
            .on_mouse_move(cx.listener(|island, event: &MouseMoveEvent, window, cx| {
                if !island.files.take_seen() {
                    island.pointer_seen(Some(spot(event)), window, cx);
                }
            }))
            .child(hand(cx))
            .child(ground(shape, color))
            .child(island)
            .into_any_element()
    }
}
