use std::rc::Rc;
use app_shell_core::{bar::line::LineSize, motion::shape::Frame, pages::{layout::Step, size::PanelSize}, place::Edge, settings::Material};
use app_kit::scope;
use app_shell_native::Outline;
use gpui::{
    AnyElement, Context, DragMoveEvent, ExternalPaths, InteractiveElement,
    IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, ParentElement, Render,
    Role, StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px,
    transparent_black,
};

use super::{Face, Island, files::ring, more::More, now};
use crate::{
    banner::{Card, WIDTH},
    bar::{Bar, measured_plan},
    drag::hand,
    host::{Notice, PageEntry},
    outline::{behind, ground, outline},
    panel::Panel,
    words::Word,
};

impl Island {
    fn notice(&self) -> Option<Notice> {
        if let Some(said) = self.said_as_a_card() {
            return Some(said);
        }
        let Some(banner) = self.desk.banners().shown() else {
            return self.leaving.clone();
        };
        if !self.draws_a_card() {
            return None;
        }
        self.notices.iter().find(|notice| {
            notice.banner.is(&banner.plugin, &banner.id) && notice.banner.revision == banner.revision
        }).cloned()
    }

    fn card<'a>(&'a self, notice: &'a Notice, width: f32, inside_panel: bool) -> Card<'a> {
        Card {
            notice,
            more: self.desk.banners().more(),
            width,
            inside_panel,
            notch: self.card_notch(inside_panel),
            scroll: &self.shown.scroll,
            has_more: self.shown.has_more,
            is_read: self.shown.is_read(),
            asking: self.shown.asking.as_ref(),
            can_open: self.can_open_notice(notice),
            answered: if self.picture.is_none() { self.sent.phase(&notice.banner) } else { None },
        }
    }

    fn panel(&self, size: PanelSize, window: &mut Window, cx: &mut Context<Self>) -> (AnyElement, bool) {
        let theme = Self::theme(cx);
        let notice = self
            .notice()
            .filter(|_| self.desk.banners().shown().is_some());
        let order = self.book().header();
        let mut panel = Panel {
            width: size.width as f32,
            height: size.height as f32,
            pages: order.iter().filter_map(|key| self.entry(key)).collect(),
            active: self.active_entry(),
            card: None,
            headers: self.draw_headers(window, cx),
            beside: self.beside(),
            near: self.near_arrow(),
            pulse: self.pulse,
            turned: self.turned,
            scroll: &self.scroll,
            notch: self.lines.notch(),
            share: self.picture_share(),
            scale: self.panel_scale() as f32,
            radius: {
                let [top_left, top_right, ..] = self.settings.panel_radii();
                (top_left.max(top_right) * self.panel_scale()) as f32
            },
            locked: self.is_locked(),
            update_cue: self.update_cue(),
            glass: self.panel_material() == Material::Liquid,
        };
        let rem = window.rem_size() * panel.scale;
        let room = panel.width - 2.0 * panel.inset(&theme, rem);
        panel.card = notice.as_ref().map(|notice| self.card(notice, room, true));
        let glass = panel.glass;
        let (drawn, body) = panel.draw(self.host.as_ref(), &theme, window, cx);
        (scope(theme, drawn).glass(glass).without_bars().into_any_element(), body)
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
        let moving = self.moving(now(cx), cx);
        if let Some(note) = self.pace.drawn(moving, now(cx)) {
            log::info!("{note}");
        }
        if moving {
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

    fn frame(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Frame, Option<AnyElement>, Option<More>) {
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
            let own = self.lines.measured(&theme, window, cx).filter(|_| !self.settings.closed.is_fixed());
            space_measured.or(own)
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
        self.measure_center(window, cx);
        self.measure_natural(room, line, &theme, window, cx);
        let plans = measured_plan(&self.trail, &self.settings, room, (line, self.center.width), &theme, window, cx);
        self.plan = plans.with_line;
        self.plan.width *= scale;
        self.plan.line *= scale;
        self.bare_width = plans.bare_width * scale;
        self.closed.widths = plans.widths;
        self.step_turning(cx);
        if self.flashing() {
            let notch = self.lines.notch().map_or(0.0, |notch| notch.width);
            let width = (notch + WIDTH * scale).min((self.room.width - 32.0).max(0.0));
            self.plan.width = self.plan.width.max(width);
        } else if self.shows_column() {
            self.plan_column();
        }
        let width = WIDTH.max(self.bare_width) as f32;
        let standalone = self.wanted_face() == Face::Card || self.big == Face::Card;
        let notice = standalone.then(|| self.notice()).flatten();
        self.settle_card_place(notice.as_ref());
        let more = notice.is_none().then(|| self.prepare_more(window, cx)).flatten();
        let (card, card_height) = if let Some(notice) = notice {
            let card = self.card(&notice, width, false);
            let placed = card.place(
                self.room.height as f32,
                0.0,
                self.host.as_ref(),
                &theme,
                window,
                cx,
            );
            (Some(placed.element), Some(f64::from(placed.height)))
        } else {
            (None, more.as_ref().map(More::height))
        };
        let lengths = Self::theme(cx).motion;
        let frame = self.aim(card_height, &lengths, cx.reduce_motion(), now(cx));
        (frame, card, more)
    }

    pub(crate) fn accessible_open(
        island: gpui::WeakEntity<Self>,
    ) -> impl Fn(Option<&gpui::accesskit::ActionData>, &mut Window, &mut gpui::App) {
        move |_, window, cx| {
            drop(island.update(cx, |island, cx| {
                island.open_from_reader(window, cx);
            }));
        }
    }

    pub(crate) fn open_from_reader(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.face, Face::Bar | Face::Strip | Face::Peek)
            && self.picture.is_none()
            && !self.popups.is_open()
            && !self.resize.menu
        {
            self.bar_clicked(window, cx);
        }
    }

    pub(super) fn place_outline(&mut self, frame: Frame, more: Option<&More>, window: &Window) -> Outline {
        if self.picture.is_none() {
            let stage = window.viewport_size();
            self.put.drawn_in(stage.width.into(), stage.height.into());
        }
        let mut corner = self.put.spot_of((frame.shape.width, frame.shape.height));
        if frame.expanded > 0.0 && let Some(more) = more {
            corner.1 = more.fit_top(corner.1, frame.shape.height);
        }
        let shape = outline(frame.shape, corner, self.put.hugs_the_top(), self.settings.corner_exponent());
        let shape = match self.lines.notch() {
            Some(notch) => behind(notch, shape),
            None => shape,
        };
        self.cut_window(shape);
        shape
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
        self.check_trail_layer(window, cx);
        self.popups.clear();
        self.window.set(Some(window.window_handle()));
        #[cfg(target_os = "macos")]
        if self.picture.is_none() {
            self.give_back_canvases_at_rest(cx);
        }
        if self.is_hidden() && self.picture.is_none() {
            self.panel_drawn(window, None);
            return self.draw_hidden(window, cx);
        }
        if self.picture.is_none() {
            self.check_file_window(window, cx);
            self.watch_window_edge(window, cx);
        }
        self.turn_to_card(window, cx);
        self.observe_card_input(window, cx);
        let theme = Self::theme(cx);
        let (frame, card, more) = self.frame(window, cx);
        self.report_glance(cx);
        let (_, opacity) = self.see_through(window, cx);
        let shape = self.place_outline(frame, more.as_ref(), window);
        let (seen, under) = self.glaze(shape, frame.expanded, opacity, window, cx);
        let (closed_theme, open_theme) = self.side_themes(&theme);
        let apart = closed_theme.colors != open_theme.colors || open_theme.colors != theme.colors;
        let blend = if apart { Rc::new(closed_theme.between(&open_theme, frame.expanded.clamp(0.0, 1.0) as f32)) } else { Rc::clone(&theme) };
        let dressed = |worn: &Rc<app_kit::Theme>, child: AnyElement| {
            if apart { app_kit::scope(Rc::clone(worn), child).into_any_element() } else { child }
        };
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
            let theme = Rc::clone(&closed_theme);
            if let Some(inside) = self.draw_flash(&theme, cx) {
                let inside = dressed(&theme, scaled(self.settings.collapsed_scale, inside));
                return layer(self.plan.width as f32, frame.collapsed, inside);
            }
            if let Some(inside) = self.draw_cover(&theme, cx) {
                let inside = dressed(&theme, scaled(self.settings.collapsed_scale, inside));
                return layer(self.plan.width as f32, frame.collapsed, inside);
            }
            if self.shows_column() {
                let column = self.draw_column(&theme, cx);
                let column = self.with_lock(column, &theme, cx);
                let column = self.with_mark(column, &theme);
                let inside = dressed(&theme, scaled(self.settings.collapsed_scale, column));
                return layer(self.bar_size().0 as f32, frame.collapsed, inside);
            }
            #[cfg(target_os = "macos")]
            let space_line = self.draw_mac_space_row(&theme);
            #[cfg(not(target_os = "macos"))]
            let space_line: Option<AnyElement> = None;
            let space_line = space_line.filter(|_| !self.desk.banners().shown().is_some_and(|banner| self.previews(banner)));
            let show_line = self.face != Face::Peek || self.lines.notch().is_none();
            let middle = self.plan.held.and_then(|_| self.draw_center(window, cx));
            let turn = self.turned_item(&theme, cx).into();
            let bar = Bar {
                middle,
                turn,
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
                routes: self.trail_routes(),
            };
            let drawn = bar.draw(&theme, cx);
            let drawn = self.with_mark(drawn, &theme);
            let drawn = self.with_update_badge(drawn, &theme, cx);
            let drawn = self.with_lock(drawn, &theme, cx);
            let inside = dressed(&theme, scaled(self.settings.collapsed_scale, drawn));
            layer(self.bar_size().0 as f32, frame.collapsed, inside)
        });
        let mut drawer = None;
        let mut drawn_panel = None;
        let expanded = (frame.expanded > 0.0)
            .then(|| match self.big {
                Face::Peek => {
                    let (inside, cards) = self.draw_peek(&open_theme, window, cx);
                    let width = cards.width;
                    drawer = Some(cards);
                    Some(layer(width, frame.expanded, dressed(&open_theme, inside)))
                }
                Face::Card => {
                    let width = WIDTH.max(self.bare_width) as f32;
                    let inside = card.or_else(|| self.more_card(width, more.as_ref(), window, cx));
                    inside.map(|inside| layer(width, frame.expanded, dressed(&open_theme, inside)))
                }
                Face::Panel => {
                    let size = self.panel_size();
                    let (panel, body) = self.panel(size, window, cx);
                    drawn_panel = Some((size, body));
                    let inside = scaled(self.panel_scale(), panel);
                    Some(layer(size.width as f32, frame.expanded, dressed(&open_theme, inside)))
                }
                _ => None,
            })
            .flatten();
        self.panel_drawn(window, drawn_panel);
        let card_serial = self.shown.scroll.serial;
        #[cfg(target_os = "macos")]
        let sweep = self.draw_mac_sweep(&theme, (shape.width, shape.height), cx);
        #[cfg(not(target_os = "macos"))]
        let sweep: Option<AnyElement> = None;
        let (color, lights) = self.draw_lights(&blend, shape, window, cx);
        self.check_trail_layer(window, cx);
        let island = div()
            .id("island")
            .role(Role::Group)
            .aria_label(Word::Island.shared(theme.lang))
            .relative()
            .size_full()
            .overflow_hidden()
            .on_scroll(cx.listener(Self::scrolled))
            .children(self.live_frame(frame, opacity, drawer))
            .children(expanded)
            .children({
                let presses = matches!(self.face, Face::Bar | Face::Strip | Face::Peek);
                (presses && self.picture.is_none()).then(|| {
                    let ring = theme.colors.focus;
                    let bar_only = self.face == Face::Peek
                        || (self.face == Face::Bar && self.big == Face::Peek && frame.expanded > 0.0);
                    let height = if bar_only {
                        px(self.bar_height() as f32)
                    } else {
                        px(shape.height)
                    };
                    let accessible = Self::accessible_open(cx.weak_entity());
                    div()
                        .id("open")
                        .role(Role::Button)
                        .aria_label(Word::Open.shared(theme.lang))
                        .aria_expanded(false)
                        .tab_index(0).tab_stop(app_kit::lively(cx))
                        .absolute()
                        .top_0()
                        .left_0()
                        .w_full()
                        .h(height)
                        .rounded_tl(px(shape.circled(shape.radii[0])))
                        .rounded_tr(px(shape.circled(shape.radii[1])))
                        .when(!bar_only, |made| made.rounded_br(px(shape.circled(shape.radii[2]))).rounded_bl(px(shape.circled(shape.radii[3]))))
                        .border_1()
                        .border_color(transparent_black())
                        .focus_visible(move |style| style.border_color(ring))
                        .cursor_pointer()
                        .on_mouse_down(MouseButton::Left, cx.listener(Self::hand_down))
                        .on_click(cx.listener(|island, click: &gpui::ClickEvent, window, cx| {
                            if click.is_keyboard() || !island.peek.item_spots.borrow().input.mouse {
                                island.island_clicked(click, window, cx);
                            }
                        }))
                        .on_a11y_action(gpui::accesskit::Action::Click, accessible)
                        .on_aux_click(cx.listener(Self::island_aux_clicked))
                })
            })
            .children(collapsed)
            .when(frame.collapsed == 0.0 && more.is_some(), |made| {
                made.child(div().id("more").absolute().size_0().invisible())
            })
            .children(sweep)
            .children(lights)
            .when(self.files.is_ringed(), |made| {
                made.child(ring(
                    &theme,
                    (shape.width, shape.height),
                    shape.radii.map(|radius| shape.circled(radius)),
                ))
            })
            .on_drop(cx.listener(move |island, paths: &ExternalPaths, window, cx| {
                if !island.is_hidden() {
                    island.files_dropped(paths, card_serial, drawn_panel, window, cx);
                }
            }))
            .children(self.said_over(&theme))
            .children(self.grips(&theme, shape, cx))
            .children(self.size_note(&theme, window, cx))
            .children(self.size_menu(&theme, cx));
        let color = seen.stops(color, self.put.stage().attached_edge == Some(Edge::Bottom));
        let drops = self.draw_drops(&closed_theme, shape, &color, window, cx);
        let tags = self.draw_tags(&closed_theme, shape, cx);
        let jelly = self.draw_jelly(&closed_theme, shape, cx);
        let ripple = self.draw_ripple(&closed_theme, shape, cx);
        let tide = self.draw_tide(&closed_theme, shape, cx);
        let guides = self.size_guides(&theme, shape).or_else(|| self.bar_guides(&theme, shape, window, cx));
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
                .children(self.picture_anchor())
                .children(under)
                .child(ground(shape, color))
                .child(island)
                .into_any_element();
        }
        let keys = self.frame_keys(drawn_panel, window, cx);
        let down = keys.clone();
        let up = keys.clone();
        div()
            .size_full()
            .when(opacity < 1.0, |made| made.opacity(opacity))
            .capture_key_down(cx.listener(move |island, event: &KeyDownEvent, window, cx| {
                if island.is_hidden()
                    || island.size_menu_holds(event, window, cx)
                    || down.blocks(island, event, window, cx)
                {
                    cx.stop_propagation();
                    return;
                }
                if !event.is_held {
                    island.cancel_trail();
                    island.cancel_line();
                }
                if event.keystroke.key != "escape" {
                    island.take_over_panel();
                }
                island.touched(cx);
                if event.keystroke.modifiers.alt || event.keystroke.key == "alt" {
                    island.set_alt_down(true, window, cx);
                }
            }))
            .capture_any_mouse_down(cx.listener(|island, event: &MouseDownEvent, window, cx| {
                if island.is_hidden() {
                    cx.stop_propagation();
                    return;
                }
                island.cancel_trail();
                island.cancel_line();
                island.peek.item_spots.borrow_mut().input.mouse = false;
                island.take_over_panel();
                if island.size_press(event, window, cx) {
                    cx.stop_propagation();
                    return;
                }
                island.presses.pressed(event.button == MouseButton::Left, island.popups.is_open(), now(cx));
                island.peek_mouse_down(event, window, cx);
                island.pressing(true, window, cx);
            }))
            .on_mouse_down(MouseButton::Left, cx.listener(|island, _, window, cx| {
                island.watch_trail_focus(window, cx);
                island.watch_line_focus(window, cx);
            }))
            .capture_any_mouse_up(cx.listener(|island, _, window, cx| {
                if island.is_hidden() {
                    cx.stop_propagation();
                    return;
                }
                if island.peek.item_spots.borrow().input.mouse {
                    cx.defer_in(window, |island, window, cx| {
                        island.peek.item_spots.borrow_mut().input.mouse = false;
                        island.cancel_trail();
                        island.cancel_line();
                        island.finish_peek_press(window, cx);
                    });
                }
                island.pressing(false, window, cx);
            }))
            .on_modifiers_changed(cx.listener(|island, event, window, cx| {
                if !island.is_hidden() {
                    island.modifiers_changed(event, window, cx);
                }
            }))
            .when_some(more.filter(|_| self.lists_more()), |made, more| {
                let up = more.clone();
                made.capture_key_down(cx.listener(move |island, event, window, cx| {
                    island.more_key_down(&more, event, window, cx);
                }))
                .capture_key_up(cx.listener(move |island, event, window, cx| {
                    island.more_key_up(&up, event, window, cx);
                }))
            })
            .capture_key_up(move |event, _, cx| up.release(&event.keystroke.key, cx))
            .on_key_down(cx.listener(move |island, event, window, cx| keys.dispatch(island, event, window, cx)))
            .on_drag_move(cx.listener(
                move |island, moved: &DragMoveEvent<ExternalPaths>, window, cx| {
                    let payload = std::ptr::from_ref(moved.drag(cx));
                    island.files_moved(spot(&moved.event), payload, card_serial, window, cx);
                },
            ))
            .on_mouse_move(cx.listener(|island, event: &MouseMoveEvent, window, cx| {
                if island.is_hidden() {
                    return;
                }
                island.trail_moved(event);
                island.line_moved(event);
                island.hears_alt(event.modifiers.alt, window, cx);
                if !island.files.take_seen() {
                    island.pointer_seen(Some(spot(event)), window, cx);
                }
            }))
            .child(Self::file_events(cx))
            .child(hand(cx))
            .children(jelly)
            .children(drops)
            .children(ripple)
            .children(under)
            .child(ground(shape, color))
            .children(tide)
            .child(island)
            .children(guides)
            .children(tags)
            .into_any_element()
    }
}
