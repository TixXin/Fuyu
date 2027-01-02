use std::{cell::{Cell, RefCell}, collections::BTreeMap, rc::Rc, time::Duration};

use app_kit::{Size, Theme, Tone, button::Button, icon::{Icon, IconSource}, lively, unit};
use app_shell_core::arbiter::notices::Mode;
use app_shell_native::{Kind, Panel, Pixels as Area, Point as Spot, Screen, left_button_down, nearest, window_at};
use gpui::{
    AppContext, Bounds, Context, InteractiveElement, IntoElement, ParentElement, Render, Role, SharedString,
    StatefulInteractiveElement, Styled, Task, WeakEntity, Window, WindowBackgroundAppearance, WindowBounds,
    WindowHandle, WindowKind, WindowOptions, div, point, prelude::FluentBuilder, px, size,
};

use super::{Island, banners::waits_for_answer, now, pointed::measured, tags::{Key, key_of}};
use crate::{letters::lettered, words::{Word, named}};

pub const WIDE: f32 = 280.0;
pub const TALL: f32 = 32.0;
const FROM_RIGHT: f32 = 16.0;
const BELOW_THE_TITLE: f32 = 44.0;
const PAD: f32 = 2.0;
const RESTS_MS: f64 = 100.0;
const DRAGGED_MS: f64 = 16.0;
const MOVES_MS: f64 = 8.0;
const SETTLES_MS: f64 = 400.0;

type Slot = Rc<RefCell<Option<Panel>>>;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Said {
    pub title: SharedString,
    pub label: SharedString,
    pub icon: Option<IconSource>,
    pub others: usize,
}

struct Label {
    window: u64,
    keys: Vec<Key>,
    said: Said,
    seen: Option<bool>,
    at: Option<Area>,
    moved: f64,
    view: Option<WindowHandle<Sign>>,
    panel: Slot,
    opening: Option<Task<()>>,
    _follow: Task<()>,
}

#[derive(Default)]
pub(super) struct Stuck(Vec<Label>);

impl Stuck {
    pub(super) fn holds(&self, key: &Key) -> bool {
        self.0.iter().any(|label| label.seen != Some(false) && label.keys.contains(key))
    }
}

fn berth(window: Area, screen: &Screen) -> Area {
    let real = |length: f32| (length * screen.scale).round() as i32;
    let (wide, tall) = (real(WIDE), real(TALL));
    let work = screen.work;
    let left = (window.right - real(FROM_RIGHT) - wide).max(window.left).min(work.right - wide).max(work.left);
    let top = if window.top - tall >= work.top { window.top - tall } else { window.top + real(BELOW_THE_TITLE) };
    Area::new(left, top, wide, tall)
}

pub struct Sign {
    window: u64,
    said: Said,
    island: WeakEntity<Island>,
    panel: Slot,
    cut: Rc<Cell<Option<Bounds<gpui::Pixels>>>>,
}

impl Sign {
    pub fn picture(said: Said) -> Self {
        Self { window: 0, said, island: WeakEntity::new_invalid(), panel: Rc::default(), cut: Rc::default() }
    }

    fn pressed(&self, away: bool, cx: &mut Context<Self>) {
        let (island, id) = (self.island.clone(), self.window);
        cx.defer(move |cx| drop(island.update(cx, |island, cx| island.label_pressed(id, away, cx))));
    }
}

fn accessible_sign(
    sign: WeakEntity<Sign>,
) -> impl Fn(Option<&gpui::accesskit::ActionData>, &mut Window, &mut gpui::App) {
    move |_, _, cx| {
        drop(sign.update(cx, |sign, cx| sign.pressed(false, cx)));
    }
}

impl Render for Sign {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::of(cx);
        let colors = &theme.colors;
        let (focus, over) = (colors.focus, colors.edge_over);
        let more: SharedString = if self.said.others > 0 { format!("+{}", self.said.others).into() } else { SharedString::default() };
        let icon = self.said.icon.clone().unwrap_or_else(|| IconSource::Name("message-circle-question-mark".into()));
        let put_off = {
            let sign = cx.weak_entity();
            Button::icon_only("put-off", "x", Word::PutOff.shared(theme.lang))
                .size(Size::Xs)
                .on_press(move |_, cx| {
                    drop(sign.update(cx, |sign, cx| sign.pressed(true, cx)));
                })
        };
        let pill = lettered(&theme)
            .id("sign")
            .role(Role::Button)
            .aria_label(self.said.label.clone())
            .aria_description(Word::GoToWindow.shared(theme.lang))
            .tab_index(0)
            .tab_stop(lively(cx))
            .relative().max_w_full().h(px(TALL - 2.0 * PAD))
            .flex().items_center().gap(unit(6.0)).pl(unit(10.0)).pr(unit(4.0))
            .rounded(px(TALL / 2.0 - PAD))
            .bg(colors.base).border_1().border_color(theme.tone(Tone::Warn))
            .text_size(theme.text_size(Size::S)).text_color(colors.text)
            .cursor_pointer()
            .hover(move |style| style.border_color(over))
            .focus_visible(move |style| style.border_color(focus))
            .child(div().flex_none().child(Icon::new(icon).size(Size::S).paint(Tone::Warn)))
            .child(div().flex_1().min_w_0().truncate().child(self.said.title.clone()))
            .when(!more.is_empty(), |made| made.child(div().flex_none().text_color(colors.dim).child(more)))
            .child(put_off)
            .on_click(cx.listener(|sign, _, _, cx| sign.pressed(false, cx)))
            .on_a11y_action(gpui::accesskit::Action::Click, accessible_sign(cx.weak_entity()))
            .child(measured(Rc::clone(&self.panel), Rc::clone(&self.cut)));
        let placed = div().size_full().py(px(PAD)).flex().justify_end().child(pill);
        app_kit::stage(theme, placed)
    }
}

impl Island {
    fn labels_wanted(&self) -> BTreeMap<u64, Vec<Key>> {
        let mut wanted: BTreeMap<u64, Vec<Key>> = BTreeMap::new();
        if self.put.ground().is_none() || self.picture.is_some() || self.is_hidden() {
            return wanted;
        }
        for banner in self.desk.banners().parked().filter(|banner| self.mode_of(banner) == Mode::Window) {
            let key = key_of(banner);
            if let Some(window) = banner.window.filter(|_| !self.put_off(&key)) {
                wanted.entry(window).or_default().push(key);
            }
        }
        wanted
    }

    pub(super) fn sync_labels(&mut self, cx: &mut Context<Self>) {
        let mut wanted = self.labels_wanted();
        let (kept, gone): (Vec<_>, Vec<_>) = std::mem::take(&mut self.stuck.0).into_iter().partition(|label| wanted.contains_key(&label.window));
        self.stuck.0 = kept;
        for view in gone.into_iter().filter_map(|label| label.view) {
            cx.defer(move |cx| drop(view.update(cx, |_, window, _| window.remove_window())));
        }
        for at in 0..self.stuck.0.len() {
            let keys = wanted.remove(&self.stuck.0[at].window).unwrap_or_default();
            let said = self.label_words(&keys, cx);
            let label = &mut self.stuck.0[at];
            label.keys = keys;
            if label.said != said {
                label.said = said.clone();
                if let Some(view) = label.view {
                    cx.defer(move |cx| drop(view.update(cx, |sign, _, cx| {
                        sign.said = said;
                        cx.notify();
                    })));
                }
            }
        }
        for (window, keys) in wanted {
            let said = self.label_words(&keys, cx);
            self.stuck.0.push(Label {
                window, keys, said, seen: None, at: None, moved: 0.0, view: None, panel: Rc::default(), opening: None,
                _follow: Self::follow_window(window, cx),
            });
        }
    }

    fn label_words(&self, keys: &[Key], cx: &Context<Self>) -> Said {
        let first = keys.first().and_then(|key| self.notices.iter().find(|one| one.banner.is(&key.0, &key.1)));
        let Some(notice) = first else { return Said::default() };
        let banner = &notice.banner;
        let title: SharedString = if banner.title.is_empty() { &banner.body } else { &banner.title }.clone().into();
        let label = named(&title, if banner.title.is_empty() { "" } else { &banner.body }, Self::theme(cx).lang);
        Said { title, label, icon: notice.icon.clone(), others: keys.len() - 1 }
    }

    fn follow_window(id: u64, cx: &Context<Self>) -> Task<()> {
        cx.spawn(async move |island, cx| {
            loop {
                let area = cx.background_executor().spawn(async move { window_at(id) }).await;
                let Ok(wait) = island.update(cx, |island, cx| island.window_seen(id, area, cx)) else { return };
                cx.background_executor().timer(Duration::from_secs_f64(wait / 1_000.0)).await;
            }
        })
    }

    fn window_seen(&mut self, id: u64, area: Option<Area>, cx: &mut Context<Self>) -> f64 {
        let at = now(cx);
        let berth = area.and_then(|area| self.label_berth(area));
        let Some(label) = self.stuck.0.iter_mut().find(|label| label.window == id) else { return RESTS_MS };
        let turned = label.seen.replace(berth.is_some()) != Some(berth.is_some());
        let moved = label.at != berth;
        if moved {
            (label.at, label.moved) = (berth, at);
        }
        if let Some(panel) = label.panel.borrow().as_ref() {
            panel.soon(move |panel| match berth {
                None if turned => panel.show(false),
                None => {}
                Some(berth) => {
                    if moved {
                        panel.fit(berth);
                    }
                    if turned {
                        panel.show(true);
                    }
                    if turned || !moved {
                        panel.sit_over(id);
                    }
                }
            });
        } else if berth.is_some() && label.opening.is_none() {
            label.opening = Some(Self::open_sign(id, label.said.clone(), cx));
        }
        let since = at - label.moved;
        if turned {
            self.sync_hover_entries(cx);
            cx.notify();
        }
        match () {
            () if berth.is_none() => RESTS_MS,
            () if since < SETTLES_MS => MOVES_MS,
            () if left_button_down() => DRAGGED_MS,
            () => RESTS_MS,
        }
    }

    fn label_berth(&self, window: Area) -> Option<Area> {
        let screens = (self.put.ground()?.screens)();
        let middle = Spot { x: window.left + window.width() / 2, y: window.top + window.height() / 2 };
        Some(berth(window, nearest(&screens, app_shell_native::Spot::At(middle))?))
    }

    fn open_sign(id: u64, said: Said, cx: &Context<Self>) -> Task<()> {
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
        cx.spawn(async move |owner, cx| {
            let slot: Slot = Rc::default();
            let kept = Rc::clone(&slot);
            let opening = cx.update(|cx| cx.open_window(options, move |window: &mut Window, cx| {
                *kept.borrow_mut() = Panel::adopt(window, Kind::Label, Rc::new(|_| {})).ok();
                cx.new(|_| Sign { window: id, said, island, panel: kept, cut: Rc::default() })
            }));
            let Ok(view) = opening.await else { return };
            let taken = owner.update(cx, |island, _| {
                let label = island.stuck.0.iter_mut().find(|label| label.window == id)?;
                (label.view, label.panel, label.seen, label.at) = (Some(view), slot, None, None);
                Some(())
            });
            if !matches!(taken, Ok(Some(()))) {
                drop(view.update(cx, |_, window, _| window.remove_window()));
            }
        })
    }

    fn label_pressed(&mut self, id: u64, away: bool, cx: &mut Context<Self>) {
        let Some(keys) = self.stuck.0.iter().find(|label| label.window == id).map(|label| label.keys.clone()) else { return };
        let Some(home) = self.window.get() else { return };
        if !away {
            self.host.go_to_window(id, cx);
        }
        let island = cx.weak_entity();
        cx.defer(move |cx| {
            drop(home.update(cx, |_, window, cx| {
                drop(island.update(cx, |island, cx| {
                    if away {
                        keys.into_iter().for_each(|key| island.put_off_tag(key, window, cx));
                    } else if let Some(key) = keys.into_iter().next() {
                        island.go_from_label(key, window, cx);
                    }
                }));
            }));
        });
    }

    fn go_from_label(&mut self, key: Key, window: &mut Window, cx: &mut Context<Self>) {
        let Some(notice) = self.notices.iter().find(|one| one.banner.is(&key.0, &key.1)) else { return };
        let waits = waits_for_answer(&notice.banner);
        if waits || !notice.on.is_empty() {
            self.pull_tag(key.clone(), window, cx);
        }
        if !waits {
            self.open_banner(&key.0, &key.1, window, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen() -> Screen {
        Screen { id: String::new(), notch: None, area: Area::new(0, 0, 2000, 1200), work: Area::new(0, 50, 2000, 1100), scale: 2.0, primary: true }
    }

    #[test]
    fn a_label_sits_on_top_of_its_window_or_inside_when_there_is_no_room() {
        let window = Area::new(300, 400, 1200, 600);
        let on_top = berth(window, &screen());
        assert_eq!((on_top.bottom, on_top.right), (window.top, window.right - 32));
        let whole = Area::new(0, 50, 2000, 1100);
        let inside = berth(whole, &screen());
        assert!(inside.top > whole.top && inside.right < whole.right);
        let half_out = berth(Area::new(1700, 400, 1200, 600), &screen());
        assert!(half_out.right <= 2000 && half_out.left >= 1700 - 560);
    }

    #[gpui::test]
    fn sign_and_put_off_traverse_with_tab_and_activate_independently(cx: &mut gpui::TestAppContext) {
        let mut sign_host = cx.clone();
        let mut bench = crate::tests::bench(cx);
        let key: Key = ("b".into(), "job".into());
        let hung = |key: Key| Label {
            window: 7,
            keys: vec![key],
            said: Said::default(),
            seen: Some(true),
            at: None,
            moved: 0.0,
            view: None,
            panel: Rc::default(),
            opening: None,
            _follow: Task::ready(()),
        };
        let parked = key.clone();
        bench.ask(|island, window, cx| {
            let route = app_shell_core::arbiter::notices::Route {
                mode: Some(Mode::Tag),
                ..Default::default()
            };
            island.configure_notices(
                app_shell_core::arbiter::notices::Notices {
                    routes: [("b#job".to_owned(), route)].into(),
                    ..Default::default()
                },
                Default::default(),
                window,
                cx,
            );
            island.notify_user(crate::tests::question_like("b", "job"), window, cx);
            island.stuck.0.push(hung(parked));
        });
        let island = bench.island.downgrade();
        let (sign, view) = sign_host.add_window_view(move |_, _| Sign {
            window: 7,
            said: Said {
                title: SharedString::default(),
                label: "Build done".into(),
                icon: None,
                others: 0,
            },
            island,
            panel: Rc::default(),
            cut: Rc::default(),
        });
        view.update(|_, cx| {
            app_kit::install(
                Theme::new(&app_kit::Spec {
                    font_scale: 1.5,
                    ..app_kit::Spec::default()
                }),
                cx,
            );
        });
        view.simulate_resize(size(px(WIDE), px(TALL)));
        view.simulate_accessibility_activation();
        view.update(|window, _| window.refresh());
        view.run_until_parked();
        let focused_label = |view: &mut gpui::VisualTestContext| {
            view.update(|window, _| {
                let tree = window.last_a11y_tree_update().unwrap();
                tree.nodes
                    .iter()
                    .find(|(id, _)| *id == tree.focus)
                    .and_then(|(_, node)| node.label().map(str::to_owned))
            })
        };
        view.simulate_keystrokes("tab");
        view.run_until_parked();
        assert_eq!(focused_label(view).as_deref(), Some("Build done"));
        view.simulate_keystrokes("tab");
        view.run_until_parked();
        let put_off = view.update(|_, cx| Word::PutOff.text(Theme::of(cx).lang));
        assert_eq!(focused_label(view).as_deref(), Some(put_off));
        view.simulate_keystrokes("space");
        view.simulate_event(gpui::KeyUpEvent {
            keystroke: gpui::Keystroke::parse("space").unwrap(),
        });
        view.run_until_parked();
        bench.wait(500);
        assert!(bench.ask(|island, _, _| island.put_off(&key)));
        assert_eq!(bench.face(), crate::Face::Bar);

        let again = key.clone();
        bench.ask(|island, _, _| island.stuck.0.push(hung(again)));
        let reader_click = accessible_sign(sign.downgrade());
        view.update(|window, cx| reader_click(None, window, cx));
        view.run_until_parked();
        bench.wait(500);
        assert!(!bench.ask(|island, _, _| island.put_off(&key)));
        assert_eq!(bench.face(), crate::Face::Card);
    }
}
