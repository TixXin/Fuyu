mod banner;
mod bar;
mod carry;
mod covers;
mod dim;
mod drag;
mod escape;
mod files;
mod forms;
mod glance;
mod gestures;
mod header;
mod hover;
mod layer;
mod line;
mod longs;
#[cfg(target_os = "macos")]
mod mac;
mod notch;
mod notices;
mod open;
mod pages;
mod peek;
mod peek_urgent;
mod popup;
mod reach;
mod said;
mod size_menu;
mod stage;
mod sung;
mod timing;
mod toasts;
mod trail_press;
mod tuck;
mod walk;

use std::ops::ControlFlow;
use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    rc::Rc,
    time::Duration,
};

use app_kit::{
    Spec, Theme, Tone,
    icon::IconSource,
    input::{Input, InputSpec, SendWhen},
    install,
    list::List,
};
use app_shell_core::{
    bar::{peek::WhenEmpty, room::WidthMode},
    motion::preset::Preset,
    open::collapse::Trigger,
    arbiter::{
        banner::{Banner, Button},
        desk::{Desk, Wishes},
        lane::Lane,
    },
    bar::{gestures::Gesture, lanes::Side},
    place::Position,
    settings::IslandSettings,
};
use gpui::{
    AnyElement, App, AppContext, Context, Entity, InteractiveElement, IntoElement, Modifiers,
    ParentElement, Pixels, Point, Role, ScrollDelta, ScrollEvent, SharedString,
    StatefulInteractiveElement, Styled, TestAppContext, VisualTestContext, Window, accesskit, div,
    point, px, size,
};

use crate::{
    CenterEntry, Deed, Face, HeaderEntry, Host, Island, Notice, PageEntry, Room, Standing,
    TrailEntry,
};

pub const ROOM: Room = Room {
    width: 1000.0,
    height: 700.0,
};
pub const BAR: Point<Pixels> = point(px(500.0), px(10.0));
pub const AWAY: Point<Pixels> = point(px(20.0), px(680.0));

#[derive(Default)]
pub struct Told {
    deeds: RefCell<Vec<Deed>>,
    pub read: RefCell<Vec<(String, bool)>>,
    pub keys: RefCell<Vec<Vec<String>>>,
    pub gestures: RefCell<Vec<Gesture>>,
    pub headers: RefCell<Vec<Vec<SharedString>>>,
    pub centers: RefCell<Vec<Option<SharedString>>>,
    pub settings: Cell<usize>,
    pub line_seen: RefCell<Vec<Option<SharedString>>>,
    pub line_pressed: RefCell<Vec<SharedString>>,
    pub line_over: RefCell<Vec<(SharedString, u64)>>,
    pub files: RefCell<Vec<(SharedString, Vec<PathBuf>)>>,
    pub takers: RefCell<Vec<&'static str>>,
    pub pulled: carry::Pulled,
    pub takes_escape: Cell<bool>,
    pub idle_ms: Cell<Option<f64>>,
    pub locked: Cell<bool>,
    pub glances: RefCell<Vec<Option<usize>>>,
    pub refused_trail: Cell<Option<bool>>,
    pub escapes: RefCell<Vec<SharedString>>,
    pub kept: Cell<Option<Position>>,
    pub visits_ended: Cell<u32>,
    pub positions: RefCell<Vec<Option<Position>>>,
    pub sizes: RefCell<Vec<crate::SizeChange>>,
    pub menus: RefCell<Vec<Vec<app_shell_native::Row>>>,
    pub board: RefCell<Option<Entity<crate::board::Board>>>,
    pub drawn_pages: RefCell<std::collections::HashSet<SharedString>>,
    pub missing_body: RefCell<std::collections::HashSet<SharedString>>,
    search: RefCell<Option<Entity<Input>>>,
    answer: RefCell<Option<Entity<Input>>>,
    shelf: RefCell<Option<Entity<List>>>,
    banner_list: RefCell<Option<Entity<List>>>,
}

impl Host for Told {
    fn input_idle_ms(&self) -> Option<f64> {
        self.idle_ms.get()
    }

    fn is_screen_locked(&self) -> bool {
        self.locked.get()
    }

    fn glance_page(&self, page: usize, _: gpui::Size<f32>, _: &mut Window, _: &mut App) -> AnyElement {
        let name = SharedString::from(format!("own page {page}"));
        div().id("own-page").role(Role::Group).aria_label(name).size_full().into_any_element()
    }

    fn glance_seen(&self, page: Option<usize>, _: &mut App) {
        self.glances.borrow_mut().push(page);
    }

    fn utc_offset_minutes(&self) -> i32 {
        480
    }

    fn page_foot(&self, page: &PageEntry, _: &mut Window, _: &mut App) -> Option<AnyElement> {
        let wide = || div().id("foot").role(Role::Group).aria_label("foot of the page").w(px(2_000.0)).h(px(20.0));
        (page.key == "foot").then(|| wide().into_any_element())
    }

    fn page(
        &self,
        page: &PageEntry,
        _: gpui::Size<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        if !self.missing_body.borrow().contains(&page.key) {
            self.drawn_pages.borrow_mut().insert(page.key.clone());
        }
        if page.key == "board"
            && let Some(board) = self.board.borrow().clone()
        {
            return board.into_any_element();
        }
        if page.key == "box" {
            let made = || {
                let spec = InputSpec {
                    name: "search box".into(),
                    autofocus: true,
                    send: SendWhen::Every,
                    ..InputSpec::default()
                };
                cx.new(|cx| Input::new(spec, window, cx))
            };
            let mut search = self.search.borrow_mut();
            return search.get_or_insert_with(made).clone().into_any_element();
        }
        if page.key == "shelf" {
            let mut shelf = self.shelf.borrow_mut();
            return shelf
                .get_or_insert_with(|| carry::shelf(cx))
                .clone()
                .into_any_element();
        }
        if page.key == "pull" {
            return carry::pulled(&self.pulled);
        }
        if page.key == "menu" {
            return carry::low_menu();
        }
        let height = if page.title == "tall" { 2_000.0 } else { 100.0 };
        div()
            .h(px(height))
            .child(words(format!("inside {}", page.key)))
            .into_any_element()
    }

    fn page_has_body(&self, page: &PageEntry) -> bool {
        page.standing == Standing::Ready
            && self.drawn_pages.borrow().contains(&page.key)
            && !self.missing_body.borrow().contains(&page.key)
    }

    fn banner(&self, plugin: &str, id: &str, window: &mut Window, cx: &mut App) -> AnyElement {
        if id == "form" {
            let made = || {
                let spec = InputSpec {
                    name: "other answer".into(),
                    ..InputSpec::default()
                };
                cx.new(|cx| Input::new(spec, window, cx))
            };
            let mut answer = self.answer.borrow_mut();
            let field = answer.get_or_insert_with(made).clone();
            let above = div().h(px(1_500.0));
            return div().child(above).child(field).into_any_element();
        }
        if id == "controls" {
            let mut list = self.banner_list.borrow_mut();
            let list = list
                .get_or_insert_with(|| {
                    cx.new(|cx| {
                        let spec = app_kit::list::ListSpec {
                            name: "items".into(),
                            total: 1,
                            tallest: Some(60.0),
                            ..Default::default()
                        };
                        let mut list = app_kit::list::List::new(spec, cx);
                        let mut row = app_kit::list::Row::new("one", "row one");
                        row.presses = true;
                        list.put_rows(0, vec![row], cx);
                        list
                    })
                })
                .clone();
            let slider = app_kit::slider::Slider::new("volume", "volume", 0.0, 100.0, 50.0);
            return div()
                .flex()
                .flex_col()
                .child(slider)
                .child(list)
                .into_any_element();
        }
        let view = words(format!("view {plugin} {id}"));
        let height = if id == "long" { 1_500.0 } else { 40.0 };
        div().h(px(height)).child(view).into_any_element()
    }

    fn settings_wanted(&self, _: &mut App) {
        self.settings.set(self.settings.get() + 1);
    }

    fn header(&self, entry: &HeaderEntry, _: &mut Window, _: &mut App) -> AnyElement {
        let view = words(format!("header {}", entry.key));
        div().w(px(20.0)).h(px(20.0)).child(view).into_any_element()
    }

    fn headers_seen(&self, keys: &[SharedString], _: &mut App) {
        self.headers.borrow_mut().push(keys.to_vec());
    }

    fn center(&self, entry: &CenterEntry, _: &mut Window, _: &mut App) -> Option<AnyElement> {
        let view = words(format!("center {}", entry.key));
        Some(div().w(px(60.0)).h(px(20.0)).child(view).into_any_element())
    }

    fn center_seen(&self, key: Option<&SharedString>, _: &mut App) {
        self.centers.borrow_mut().push(key.cloned());
    }

    fn line(&self, key: &SharedString, _: bool, _: &mut Window, _: &mut App) -> Option<AnyElement> {
        let drawn_here = key.starts_with("song");
        drawn_here.then(|| words(format!("sung {key}")))
    }

    fn line_seen(&self, key: Option<&SharedString>, _: &mut App) {
        self.line_seen.borrow_mut().push(key.cloned());
    }

    fn line_pressed(&self, key: &SharedString, _: &mut App) {
        self.line_pressed.borrow_mut().push(key.clone());
    }

    fn line_over(&self, key: &SharedString, revision: u64, _: &mut App) {
        self.line_over.borrow_mut().push((key.clone(), revision));
    }

    fn submit_trail(&self, _: &crate::TrailTarget, _: &mut App) -> crate::TrailSubmission {
        let refused = crate::AnswerOutcome::NotQueued;
        match self.refused_trail.get() {
            Some(true) => ControlFlow::Continue(Ok(Box::pin(std::future::ready(refused)))),
            Some(false) => ControlFlow::Continue(Err(refused)),
            None => ControlFlow::Break(crate::TrailReply::Rejected),
        }
    }

    fn told(&self, deed: Deed, _: &mut App) {
        self.deeds.borrow_mut().push(deed);
    }

    fn banner_read(&self, _: &str, id: &str, read: bool, _: &mut App) {
        self.read.borrow_mut().push((id.to_owned(), read));
    }

    fn card_keys(&self, keys: &[String], _: &mut App) {
        self.keys.borrow_mut().push(keys.to_vec());
    }

    fn bar_gesture(&self, gesture: &Gesture, _: &mut App) {
        self.gestures.borrow_mut().push(gesture.clone());
    }

    fn escape(&self, page: &SharedString, _: &mut App) -> bool {
        self.escapes.borrow_mut().push(page.clone());
        self.takes_escape.get()
    }

    fn position_kept(&self, _: &App) -> Option<Position> {
        self.kept.get()
    }

    fn visit_ended(&self) {
        self.visits_ended.set(self.visits_ended.get() + 1);
    }

    fn show_menu(&self, rows: Vec<app_shell_native::Row>, _: &mut Window, _: &mut App) {
        self.menus.borrow_mut().push(rows);
    }

    fn resized(&self, change: crate::SizeChange, _: &mut App) {
        self.sizes.borrow_mut().push(change);
    }

    fn position_changed(&self, position: Option<&Position>, _: &mut App) {
        self.positions.borrow_mut().push(position.copied());
    }

    fn takes_files(&self, page: &SharedString, _: &App) -> bool {
        self.takers.borrow().contains(&page.as_ref())
    }

    fn files_dropped(&self, page: &SharedString, paths: Vec<PathBuf>, _: &mut App) {
        self.files.borrow_mut().push((page.clone(), paths));
    }
}

fn words(text: String) -> AnyElement {
    div()
        .id("words")
        .role(Role::Label)
        .aria_label(text.clone())
        .size_full()
        .child(text)
        .into_any_element()
}

pub fn page(key: &'static str) -> PageEntry {
    PageEntry {
        key: key.into(),
        plugin: key.into(),
        title: format!("page {key}").into(),
        icon: IconSource::Name("timer".into()),
        rank: None,
        height: None,
        takes_files: false,
        standing: Standing::Ready,
    }
}

pub fn trail(key: &'static str, page: Option<&'static str>) -> TrailEntry {
    TrailEntry {
        key: key.into(),
        plugin: key.into(),
        name: format!("trail {key}").into(),
        icon: Some(IconSource::Name("timer".into())),
        text: "some words".into(),
        sung: None,
        time: None,
        progress: None,
        tone: Tone::Plain,
        lane: Lane::Ongoing,
        side: Side::Right,
        center: false,
        rank: 0,
        page: page.map(Into::into),
    }
}

pub fn notice(plugin: &str, id: &str) -> Notice {
    Notice {
        banner: Banner {
            plugin: plugin.to_owned(),
            id: id.to_owned(),
            title: format!("title {id}"),
            buttons: vec![Button {
                action: "go".to_owned(),
                label: format!("go {id}"),
                ..Button::default()
            }],
            ..Banner::default()
        },
        ..Notice::default()
    }
}

pub fn question_like(plugin: &str, id: &str) -> Notice {
    let mut made = notice(plugin, id);
    made.banner.lane = Lane::NeedsYou;
    made.banner.cause = app_shell_core::arbiter::attention::Cause::NeedsAnswer;
    made
}

pub struct Bench<'a> {
    pub island: Entity<Island>,
    pub host: Rc<Told>,
    pub cx: &'a mut VisualTestContext,
}

pub fn plain() -> IslandSettings {
    let mut settings = IslandSettings {
        trigger: Trigger::Hover,
        bar_mode: WidthMode::Auto,
        bar_fixed_width: 480.0,
        bar_height: 38.0,
        ..IslandSettings::default()
    };
    settings.peek.empty = WhenEmpty::Summary;
    settings.motion.preset = Preset::Spring;
    settings
}

pub fn bench(cx: &mut TestAppContext) -> Bench<'_> {
    bench_with(cx, crate::tests::plain())
}

pub fn bench_with(cx: &mut TestAppContext, settings: IslandSettings) -> Bench<'_> {
    cx.update(|cx| install(Theme::new(&Spec::default()), cx));
    let host = Rc::new(Told::default());
    let given = Rc::clone(&host);
    let (island, cx) = cx.add_window_view(move |window, cx| {
        let mut island = Island::new(given, settings, Desk::new(Wishes::default(), []), ROOM);
        island.watch_carrying(window, cx);
        island.set_pages(vec![page("a"), page("b"), page("c")], cx);
        island
    });
    cx.simulate_resize(size(px(1000.0), px(700.0)));
    cx.simulate_accessibility_activation();
    cx.run_until_parked();
    let mut bench = Bench { island, host, cx };
    bench.move_to(AWAY);
    bench
}

impl Bench<'_> {
    pub fn ask<R>(
        &mut self,
        work: impl FnOnce(&mut Island, &mut Window, &mut Context<Island>) -> R,
    ) -> R {
        let island = self.island.clone();
        let made = self
            .cx
            .update(|window, cx| island.update(cx, |island, cx| work(island, window, cx)));
        self.cx.run_until_parked();
        made
    }

    pub fn wait(&mut self, millis: u64) {
        self.cx
            .executor()
            .advance_clock(Duration::from_millis(millis));
        self.cx.run_until_parked();
        self.redraw();
    }

    pub fn redraw(&mut self) {
        self.cx.update(|window, _| window.refresh());
        self.cx.run_until_parked();
    }

    pub fn move_to(&mut self, at: Point<Pixels>) {
        self.cx.simulate_mouse_move(at, None, Modifiers::default());
        self.wait(1);
    }

    pub fn wheel(&mut self, at: Point<Pixels>, down: f32) {
        self.cx.simulate_event(ScrollEvent {
            position: at,
            delta: ScrollDelta::Pixels(point(px(0.0), px(down))),
            ..ScrollEvent::default()
        });
        self.redraw();
    }

    pub fn label_left(&mut self, label: &str) -> Option<f64> {
        let nodes = self.nodes();
        let node = nodes.iter().find(|node| node.label() == Some(label))?;
        node.bounds().map(|bounds| bounds.x0)
    }

    pub fn sides(&mut self, label: &str) -> Option<(f64, f64, f64, f64)> {
        let scale = self.cx.update(|window, _| f64::from(window.scale_factor()));
        let nodes = self.nodes();
        let node = nodes.iter().find(|node| node.label() == Some(label))?;
        let bounds = node.bounds()?;
        let [left, top] = [bounds.x0, bounds.y0].map(|side| side / scale);
        let [right, bottom] = [bounds.x1, bounds.y1].map(|side| side / scale);
        Some((left, top, right, bottom))
    }

    pub fn click(&mut self, at: Point<Pixels>) {
        self.cx.simulate_click(at, Modifiers::default());
        self.redraw();
    }

    pub fn nodes(&mut self) -> Vec<accesskit::Node> {
        self.redraw();
        self.cx.update(|window, _| {
            window
                .last_a11y_tree_update()
                .map(|tree| tree.nodes.iter().map(|(_, node)| node.clone()).collect())
                .unwrap_or_default()
        })
    }

    pub fn shows(&mut self, label: &str) -> bool {
        self.nodes().iter().any(|node| node.label() == Some(label))
    }

    pub fn says(&mut self, part: &str) -> bool {
        self.nodes().iter().any(|node| node.label().is_some_and(|label| label.contains(part)))
    }

    pub fn press(&mut self, label: &str) {
        let nodes = self.nodes();
        let node = nodes
            .iter()
            .find(|node| node.label() == Some(label))
            .unwrap_or_else(|| {
                let there: Vec<_> = nodes.iter().filter_map(|node| node.label()).collect();
                panic!("no {label:?} in {there:?}")
            });
        let bounds = node.bounds().expect("a drawn node has bounds");
        let scale = self.cx.update(|window, _| f64::from(window.scale_factor()));
        let middle = |from: f64, to: f64| px(((from + to) / 2.0 / scale) as f32);
        self.click(point(
            middle(bounds.x0, bounds.x1),
            middle(bounds.y0, bounds.y1),
        ));
    }

    pub fn keys(&mut self, keys: &str) {
        self.cx.simulate_keystrokes(keys);
        self.redraw();
    }

    pub fn press_key(&mut self, key: &'static str) {
        self.keys(key);
        let keystroke = gpui::Keystroke::parse(key).expect("a key");
        self.cx.simulate_event(gpui::KeyUpEvent { keystroke });
        self.redraw();
    }

    pub fn face(&mut self) -> Face {
        self.ask(|island, _, _| island.face())
    }

    pub fn active(&mut self) -> Option<String> {
        self.ask(|island, _, _| island.active_page().map(ToString::to_string))
    }

    pub fn deeds(&self) -> Vec<Deed> {
        std::mem::take(&mut self.host.deeds.borrow_mut())
    }
}
