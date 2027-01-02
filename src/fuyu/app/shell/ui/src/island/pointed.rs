use std::{cell::{Cell, RefCell}, rc::Rc};

use app_kit::{Reached, Size, Theme, icon::Icon, lively, unit};
use app_shell_core::arbiter::{
    attention::Cause,
    banner::Closed,
    desk::Reply,
    form::{POINTER_MOST_MS, POINTER_MS, just_acted},
    notices::Mode,
};
use app_shell_native::{Kind, Outline, Panel, Pixels as Area, Point as Spot, Screen};
use gpui::{
    Animation, AnimationExt, AppContext, Bounds, Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    Render, Role, StatefulInteractiveElement, Styled, Task, WeakEntity, Window, WindowBackgroundAppearance,
    WindowBounds, WindowHandle, WindowKind, WindowOptions, canvas, div, point, prelude::FluentBuilder, px, size,
};

use super::{Island, now};
use crate::{drag::Ground, host::{Deed, Notice}, letters::lettered};

pub const WIDE: f32 = 340.0;
pub const TALL: f32 = 120.0;
const AWAY: (f32, f32) = (14.0, 18.0);
const EDGE: f32 = 4.0;

struct Said {
    plugin: String,
    id: String,
    cause: Cause,
    until: f64,
    window: Option<WindowHandle<Bubble>>,
    _opening: Task<()>,
}

#[derive(Default)]
pub(super) struct Pointed(Option<Said>);

impl Pointed {
    pub(super) fn due_at(&self) -> Option<f64> {
        self.0.as_ref().map(|said| said.until)
    }

    fn is(&self, plugin: &str, id: &str) -> bool {
        self.0.as_ref().is_some_and(|said| said.plugin == plugin && said.id == id)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Berth {
    area: Area,
    from_right: bool,
    from_bottom: bool,
}

fn berth(at: Spot, screen: &Screen) -> Berth {
    let real = |length: f32| (length * screen.scale).round() as i32;
    let (wide, tall) = (real(WIDE), real(TALL));
    let (x, y) = (real(AWAY.0), real(AWAY.1));
    let work = screen.work;
    let from_right = at.x + x + wide > work.right;
    let from_bottom = at.y + y + tall > work.bottom;
    let left = if from_right { at.x - x - wide } else { at.x + x };
    let top = if from_bottom { at.y - y - tall } else { at.y + y };
    let left = left.clamp(work.left, (work.right - wide).max(work.left));
    let top = top.clamp(work.top, (work.bottom - tall).max(work.top));
    Berth { area: Area::new(left, top, wide, tall), from_right, from_bottom }
}

pub struct Bubble {
    notice: Notice,
    berth: Berth,
    opens: bool,
    island: WeakEntity<Island>,
    panel: Rc<RefCell<Option<Panel>>>,
    cut: Rc<Cell<Option<Bounds<gpui::Pixels>>>>,
}

impl Bubble {
    pub fn picture(notice: Notice, at_the_corner: bool) -> Self {
        let berth = Berth { area: Area::default(), from_right: at_the_corner, from_bottom: at_the_corner };
        Self { notice, berth, opens: true, island: WeakEntity::new_invalid(), panel: Rc::default(), cut: Rc::default() }
    }

    fn measured(&self) -> impl IntoElement + use<> {
        measured(Rc::clone(&self.panel), Rc::clone(&self.cut))
    }
}

pub(super) fn measured(panel: Rc<RefCell<Option<Panel>>>, cut: Rc<Cell<Option<Bounds<gpui::Pixels>>>>) -> impl IntoElement {
    canvas(|_, _, _| (), move |bounds, (), _, _| {
        if cut.replace(Some(bounds)) == Some(bounds) {
            return;
        }
        let area = Outline {
            left: bounds.left().into(),
            top: bounds.top().into(),
            width: bounds.size.width.into(),
            height: bounds.size.height.into(),
            ..Outline::default()
        };
        if let Some(panel) = panel.borrow().as_ref() {
            panel.soon(move |panel| panel.outline(&[area]));
        }
    }).absolute().top_0().left_0().size_full()
}

impl Render for Bubble {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::of(cx);
        let banner = &self.notice.banner;
        let still = cx.reduce_motion();
        let words = [&banner.title, &banner.body].into_iter().filter(|text| !text.is_empty()).cloned().collect::<Vec<_>>().join(" ");
        let pill = lettered(&theme)
            .id("pointed")
            .role(if self.opens { Role::Button } else { Role::Status })
            .aria_label(words)
            .relative()
            .max_w(px(WIDE - 2.0 * EDGE)).max_h(px(TALL - 2.0 * EDGE)).overflow_hidden()
            .flex().items_start().gap(unit(7.0)).px(unit(11.0)).py(unit(7.0))
            .rounded(theme.radius(app_kit::Radius::Large))
            .bg(theme.colors.base).border_1().border_color(theme.colors.edge_over)
            .text_size(theme.text_size(Size::S)).line_height(theme.line_height(Size::S)).text_color(theme.colors.text)
            .children(self.notice.icon.clone().map(|icon| {
                div().flex_none().h(theme.line_height(Size::S)).flex().items_center().child(Icon::new(icon).size(Size::S).paint(self.notice.tone))
            }))
            .child(div().min_w_0().flex().flex_col()
                .when(!banner.title.is_empty(), |made| made.child(div().font_weight(FontWeight::MEDIUM).line_clamp(4).child(banner.title.clone())))
                .when(!banner.body.is_empty(), |made| made.child(div().text_color(theme.colors.dim).line_clamp(2).child(banner.body.clone()))))
            .child(self.measured())
            .when(self.opens, |made| {
                let focus = theme.colors.focus;
                made.tab_index(0)
                    .tab_stop(lively(cx))
                    .focus_visible(move |style| style.border_color(focus))
                    .cursor_pointer()
                    .on_activate(cx.listener(|bubble, _, _, cx| {
                        let island = bubble.island.clone();
                        cx.defer(move |cx| drop(island.update(cx, Island::press_pointed)));
                    }))
            });
        let fade = Animation::new(theme.motion.fast).with_easing(gpui::ease_out_quint());
        let pill = if still { pill.into_any_element() } else {
            pill.with_animation("pointed-in", fade, |pill, share| pill.opacity(share)).into_any_element()
        };
        let placed = div().size_full().p(px(EDGE)).flex()
            .map(|made| if self.berth.from_right { made.justify_end() } else { made.justify_start() })
            .map(|made| if self.berth.from_bottom { made.items_end() } else { made.items_start() })
            .child(pill);
        app_kit::stage(theme, placed)
    }
}

impl Island {
    pub(super) fn just_acted(&self) -> bool {
        just_acted(self.host.input_idle_ms())
    }

    pub(super) fn say_at_pointer(&mut self, notice: &Notice, cx: &mut Context<Self>) -> Option<Reply> {
        let banner = &notice.banner;
        if self.picture.is_some() || self.is_hidden() || self.desk.is_quiet()
            || self.desk.forbids(banner)
            || self.desk.banners().position(&banner.plugin, &banner.id).is_some()
            || self.mode_of(banner) != Mode::Pointer
        {
            return None;
        }
        let ground = self.put.ground().cloned()?;
        let berth = Self::pointer_berth(&ground)?;
        if !self.pointed.is(&banner.plugin, &banner.id) {
            self.end_pointed(Closed::Expired, cx);
        }
        self.close_bubble(cx);
        let (plugin, id) = (banner.plugin.clone(), banner.id.clone());
        let until = now(cx) + banner.lasts_ms.map_or(POINTER_MS, |lasts| lasts.clamp(1_000.0, POINTER_MOST_MS));
        self.pointed.0 = Some(Said {
            plugin: plugin.clone(),
            id: id.clone(),
            cause: banner.cause.clone(),
            until,
            window: None,
            _opening: Self::open_bubble(notice.clone(), berth, cx),
        });
        self.tell(Deed::BannerShown { plugin, id }, cx);
        self.refresh_waits(cx);
        Some(Reply::Shown)
    }

    fn pointer_berth(ground: &Ground) -> Option<Berth> {
        let at = (ground.cursor)()?;
        let screens = (ground.screens)();
        let screen = app_shell_native::nearest(&screens, app_shell_native::Spot::At(at))?;
        Some(berth(at, screen))
    }

    fn open_bubble(notice: Notice, berth: Berth, cx: &mut Context<Self>) -> Task<()> {
        let bounds = Bounds::new(point(px(0.0), px(0.0)), size(px(WIDE), px(TALL)));
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: None,
            focus: false,
            show: false,
            kind: WindowKind::PopUp,
            is_movable: false,
            is_resizable: false,
            is_minimizable: false,
            window_background: WindowBackgroundAppearance::Transparent,
            ..WindowOptions::default()
        };
        let island = cx.weak_entity();
        let opens = !notice.on.is_empty() || notice.page.is_some();
        cx.spawn(async move |owner, cx| {
            let slot = Rc::new(RefCell::new(None));
            let kept = Rc::clone(&slot);
            let opening = cx.update(|cx| cx.open_window(options, move |window: &mut Window, cx| {
                *kept.borrow_mut() = Panel::adopt(window, Kind::Popup, Rc::new(|_| {})).ok();
                cx.new(|_| Bubble { notice, berth, opens, island, panel: kept, cut: Rc::default() })
            }));
            let Ok(window) = opening.await else { return };
            let wanted = owner.update(cx, |island, _| {
                island.pointed.0.as_mut().map(|said| said.window = Some(window)).is_some()
            }).unwrap_or(false);
            if !wanted {
                drop(window.update(cx, |_, window, _| window.remove_window()));
                return;
            }
            if let Some(panel) = slot.borrow().as_ref() {
                panel.soon(move |panel| {
                    panel.pass_through(!opens);
                    panel.fit(berth.area);
                    panel.show(true);
                });
            }
        })
    }

    fn close_bubble(&mut self, cx: &mut Context<Self>) {
        let Some(window) = self.pointed.0.as_mut().and_then(|said| said.window.take()) else { return };
        cx.defer(move |cx| drop(window.update(cx, |_, window, _| window.remove_window())));
    }

    pub(super) fn end_pointed(&mut self, why: Closed, cx: &mut Context<Self>) {
        self.close_bubble(cx);
        if let Some(said) = self.pointed.0.take() {
            self.tell_gone(&said.plugin, &said.id, why, cx);
        }
    }

    pub(super) fn end_pointed_in_time(&mut self, at: f64, cx: &mut Context<Self>) {
        if self.pointed.due_at().is_some_and(|due| at >= due) {
            self.end_pointed(Closed::Expired, cx);
        }
    }

    pub(super) fn prune_pointed(&mut self, cx: &mut Context<Self>) {
        if self.pointed.0.as_ref().is_some_and(|said| {
            self.desk.forbids_source(&said.plugin, &said.id, &said.cause)
        }) {
            self.end_pointed(Closed::Withdrawn, cx);
        }
    }

    pub(super) fn take_pointed(&mut self, plugin: &str, id: &str, cx: &mut Context<Self>) -> bool {
        let there = self.pointed.is(plugin, id);
        if there {
            self.end_pointed(Closed::Withdrawn, cx);
        }
        there
    }

    pub(super) fn drop_pointed(&mut self, plugin: &str, cx: &mut Context<Self>) {
        if self.pointed.0.as_ref().is_some_and(|said| said.plugin == plugin) {
            self.close_bubble(cx);
            self.pointed.0 = None;
        }
    }

    fn press_pointed(&mut self, cx: &mut Context<Self>) {
        let Some(bubble) = self.pointed.0.as_ref().and_then(|said| said.window) else { return };
        let Some(home) = self.window.get() else { return };
        let island = cx.weak_entity();
        cx.defer(move |cx| {
            let Ok((on, page)) = bubble.read_with(cx, |bubble, _| (bubble.notice.on.clone(), bubble.notice.page.clone())) else { return };
            drop(home.update(cx, |_, window, cx| {
                drop(island.update(cx, |island, cx| island.open_pointed(on, page, window, cx)));
            }));
        });
    }

    fn open_pointed(&mut self, on: String, page: Option<gpui::SharedString>, window: &mut Window, cx: &mut Context<Self>) {
        let Some((plugin, id)) = self.pointed.0.as_ref().map(|said| (said.plugin.clone(), said.id.clone())) else { return };
        if on.is_empty() {
            self.end_pointed(Closed::Acted, cx);
            if let Some(page) = page {
                self.open_at(Some(&page), app_shell_core::open::session::OpenedBy::Click, window, cx);
            }
            return;
        }
        self.tell(Deed::BannerPressed { plugin, id, action: on }, cx);
        self.end_pointed(Closed::Acted, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen() -> Screen {
        Screen { id: String::new(), notch: None, area: Area::new(0, 0, 2000, 1200), work: Area::new(0, 50, 2000, 1100), scale: 2.0, primary: true }
    }

    #[test]
    fn it_comes_up_below_and_right_of_the_pointer_and_turns_round_at_the_edges() {
        let screen = screen();
        let usual = berth(Spot { x: 400, y: 300 }, &screen);
        assert_eq!((usual.area.left, usual.area.top), (428, 336));
        assert!(!usual.from_right && !usual.from_bottom);
        let corner = berth(Spot { x: 1950, y: 1100 }, &screen);
        assert!(corner.from_right && corner.from_bottom);
        assert!(corner.area.right <= 1950 && corner.area.bottom <= 1100);
        let top = berth(Spot { x: 0, y: 0 }, &screen);
        assert!(top.area.top >= screen.work.top && top.area.left >= 0);
    }

    #[gpui::test]
    fn clickable_bubble_focuses_with_tab_and_activates_from_the_keyboard(cx: &mut gpui::TestAppContext) {
        let mut bench = crate::tests::bench(cx);
        let screen = screen();
        let ground = Ground {
            screens: Rc::new(move || vec![screen.clone()]),
            cursor: Rc::new(|| Some(Spot { x: 200, y: 200 })),
        };
        bench.host.idle_ms.set(Some(100.0));
        bench.ask(|island, window, cx| {
            island.set_ground(ground, cx);
            island.configure_notices(
                app_shell_core::arbiter::notices::Notices {
                    mode: Mode::Pointer,
                    ..Default::default()
                },
                Default::default(),
                window,
                cx,
            );
            let mut notice = crate::tests::notice("b", "mail");
            notice.banner.buttons.clear();
            notice.banner.title = "Mail arrived".into();
            notice.banner.body.clear();
            notice.banner.near_pointer = true;
            notice.page = Some("b".into());
            assert_eq!(island.notify_user(notice, window, cx), Reply::Shown);
        });
        let bubble = bench
            .ask(|island, _, _| island.pointed.0.as_ref().and_then(|said| said.window))
            .expect("bubble window");
        let mut view = gpui::VisualTestContext::from_window(bubble.into(), bench.cx);
        view.simulate_resize(size(px(WIDE), px(TALL)));
        view.simulate_accessibility_activation();
        view.update(|window, _| window.refresh());
        view.run_until_parked();
        view.simulate_keystrokes("tab");
        view.run_until_parked();
        view.update(|window, _| {
            let tree = window.last_a11y_tree_update().unwrap();
            let (id, node) = tree
                .nodes
                .iter()
                .find(|(_, node)| node.role() == Role::Button && node.label() == Some("Mail arrived"))
                .expect("bubble button");
            assert_eq!(tree.focus, *id);
            assert!(node.supports_action(gpui::accesskit::Action::Focus));
            assert!(node.supports_action(gpui::accesskit::Action::Click));
        });
        view.simulate_keystrokes("space");
        view.simulate_event(gpui::KeyUpEvent {
            keystroke: gpui::Keystroke::parse("space").unwrap(),
        });
        view.run_until_parked();
        bench.wait(500);
        assert_eq!(bench.face(), crate::Face::Panel);
        assert_eq!(bench.active().as_deref(), Some("b"));
    }
}
