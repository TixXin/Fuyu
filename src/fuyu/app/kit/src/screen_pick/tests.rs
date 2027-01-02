use std::rc::Rc;

use gpui::{
    AppContext, Bounds, Entity, Focusable, KeyDownEvent, KeyUpEvent, Keystroke, Modifiers, MouseButton, MouseDownEvent, ParentElement, Pixels, Point, Role, ScrollDelta, ScrollEvent, Styled, TestAppContext, VisualTestContext, div, point, px,
};

use super::{
    geometry::{self, Grip, Hit, PickWindow},
    *,
};
use crate::{
    image_annotate::{Cut, Dot, Kind, Letters, Level, Mask, Picture, Span, Style},
    testing::{Log, Seen, show},
};

struct Blocks;

impl Letters for Blocks {
    fn mask(&self, text: &str, size: f32) -> Option<Mask> {
        let (width, height) = ((text.chars().count().max(1) as f32 * size * 0.6) as u32, size.ceil() as u32);
        Some(Mask { width, height, cover: vec![255; (width * height) as usize] })
    }
}

fn cut(x: i32, y: i32, width: u32, height: u32) -> Cut {
    Cut { x, y, width, height }
}

const WHOLE: Cut = Cut { x: 0, y: 0, width: 300, height: 300 };

fn frozen() -> Picture {
    let rgba = (0..300u32)
        .flat_map(|y| (0..300u32).flat_map(move |x| if (40..240).contains(&x) && (40..190).contains(&y) { [200, 40, 40, 255] } else { [20, 60, 120, 255] }))
        .collect();
    Picture::new(300, 300, rgba).expect("a picture")
}

fn windows() -> Vec<PickWindow> {
    vec![PickWindow { id: 7, bounds: cut(40, 40, 200, 150), parts: vec![cut(60, 60, 50, 30)] }, PickWindow { id: 9, bounds: cut(0, 100, 300, 200), parts: Vec::new() }]
}

#[test]
fn boxes_are_drawn_moved_resized_and_typed_within_the_screen() {
    assert_eq!(geometry::between(Dot::new(50.0, 80.0), Dot::new(-10.0, 20.0), WHOLE), cut(0, 20, 50, 60));
    assert_eq!(geometry::locked(Dot::new(100.0, 100.0), Dot::new(130.0, 110.0), 1.0, WHOLE), cut(100, 100, 30, 30));
    assert_eq!(geometry::locked(Dot::new(280.0, 100.0), Dot::new(400.0, 200.0), 1.0, WHOLE), cut(280, 100, 20, 20));
    let held = cut(10, 10, 100, 50);
    assert_eq!(geometry::resized(held, Grip { x: 1, y: 0 }, Dot::new(150.0, 200.0), false, WHOLE), cut(10, 10, 140, 50));
    assert_eq!(geometry::resized(held, Grip { x: -1, y: -1 }, Dot::new(150.0, 80.0), false, WHOLE), cut(110, 60, 40, 20));
    assert_eq!(geometry::resized(held, Grip { x: 1, y: 1 }, Dot::new(210.0, 70.0), true, WHOLE), cut(10, 10, 200, 100));
    assert_eq!(geometry::moved(held, -50.0, 1000.0, WHOLE), cut(0, 250, 100, 50));
    assert_eq!(geometry::sized(cut(250, 250, 40, 40), 100, 2, WHOLE), cut(200, 250, 100, 4));
    assert_eq!(geometry::read_size("640 × 480"), Some((640, 480)));
    assert_eq!(geometry::read_size("12x7"), Some((12, 7)));
    for wrong in ["", "12", "0 x 5", "1 2 3", "99999999999 x 2"] {
        assert_eq!(geometry::read_size(wrong), None, "{wrong}");
    }
    assert_eq!(geometry::hit(held, Dot::new(10.0, 35.0), 6.0), Some(Hit::Edge(Grip { x: -1, y: 0 })));
    assert_eq!(geometry::hit(held, Dot::new(60.0, 30.0), 6.0), Some(Hit::Inside));
    assert_eq!(geometry::hit(held, Dot::new(200.0, 30.0), 6.0), None);
}

#[test]
fn windows_and_controls_stack_from_the_smallest_under_the_pointer() {
    let layers = |x, y| geometry::layers(&windows(), Dot::new(x, y), WHOLE);
    assert_eq!(layers(70.0, 70.0), [cut(60, 60, 50, 30), cut(40, 40, 200, 150), WHOLE]);
    assert_eq!(layers(200.0, 120.0), [cut(40, 40, 200, 150), WHOLE]);
    assert_eq!(layers(20.0, 250.0), [cut(0, 100, 300, 200), WHOLE]);
    assert_eq!(layers(10.0, 10.0), [WHOLE]);
    assert_eq!(geometry::window_of(&windows(), cut(40, 40, 200, 150), WHOLE), Some(7));
    assert_eq!(geometry::window_of(&windows(), cut(60, 60, 50, 30), WHOLE), None);
}

#[test]
fn measuring_finds_the_run_of_one_colour_and_floating_things_stay_on_screen() {
    let edges = geometry::edges(&frozen(), 100, 100).expect("inside");
    assert_eq!((edges.left, edges.right, edges.top, edges.bottom), (40, 240, 40, 190));
    assert_eq!(geometry::edges(&frozen(), 300, 0), None);
    assert_eq!(geometry::beside((10.0, 10.0), (100.0, 100.0), (300.0, 300.0), 20.0), (30.0, 30.0));
    assert_eq!(geometry::beside((290.0, 290.0), (100.0, 100.0), (300.0, 300.0), 20.0), (170.0, 170.0));
    assert_eq!(geometry::bar_place((50.0, 50.0, 200.0, 100.0), (120.0, 40.0), (300.0, 300.0), 8.0), (130.0, 158.0));
    assert_eq!(geometry::bar_place((50.0, 200.0, 200.0, 90.0), (120.0, 40.0), (300.0, 300.0), 8.0), (130.0, 124.0));
    assert_eq!(geometry::bar_place((0.0, 0.0, 300.0, 300.0), (120.0, 40.0), (300.0, 300.0), 8.0), (172.0, 252.0));
}

struct Stage<'a> {
    view: Entity<ScreenPick>,
    session: Entity<PickSession>,
    told: Log<PickEvent>,
    cx: &'a mut VisualTestContext,
}

fn open(cx: &mut TestAppContext, spec: PickSpec) -> Stage<'_> {
    let held: Log<(Entity<ScreenPick>, Entity<PickSession>)> = Log::default();
    let told: Log<PickEvent> = Log::default();
    let (keep, hear) = (held.clone(), told.clone());
    let cx = show(cx, move |window, cx| {
        let (keep, hear, spec) = (keep.clone(), hear.clone(), spec.clone());
        let state = window.use_keyed_state("pick", cx, |window, cx| {
            let session = cx.new(|_| PickSession::new());
            cx.subscribe(&session, move |_, _, event: &PickEvent, _| hear.add(event.clone())).detach();
            let shared = session.clone();
            let made = cx.new(|cx| {
                let screen = PickScreen { id: 1, picture: frozen(), scale: 1.0, windows: windows(), chosen: None, under_pointer: true };
                ScreenPick::new(screen, PickSpec { letters: Some(Rc::new(Blocks)), ..spec }, shared, window, cx)
            });
            keep.add((made.clone(), session));
            made
        });
        div().w(px(300.0)).h(px(300.0)).child(state.read(cx).clone())
    });
    cx.run_until_parked();
    let (view, session) = held.take().remove(0);
    Stage { view, session, told, cx }
}

impl Stage<'_> {
    fn shown(&mut self) -> Bounds<Pixels> {
        self.cx.run_until_parked();
        let view = self.view.clone();
        self.cx.update(|_, cx| view.read(cx).bounds)
    }

    fn at(&mut self, x: f32, y: f32) -> Point<Pixels> {
        let shown = self.shown();
        point(shown.origin.x + shown.size.width * (x / 300.0), shown.origin.y + shown.size.height * (y / 300.0))
    }

    fn hover(&mut self, x: f32, y: f32) {
        let at = self.at(x, y);
        self.cx.simulate_mouse_move(at, None, Modifiers::default());
        self.cx.run_until_parked();
    }

    fn drag(&mut self, from: (f32, f32), to: (f32, f32), modifiers: Modifiers) {
        let (from, to) = (self.at(from.0, from.1), self.at(to.0, to.1));
        self.cx.simulate_mouse_move(from, None, modifiers);
        self.cx.simulate_mouse_down(from, MouseButton::Left, modifiers);
        self.cx.run_until_parked();
        self.cx.simulate_mouse_move(to, MouseButton::Left, modifiers);
        self.cx.simulate_mouse_up(to, MouseButton::Left, modifiers);
        self.cx.run_until_parked();
    }

    fn click(&mut self, x: f32, y: f32) {
        self.drag((x, y), (x, y), Modifiers::default());
    }

    fn selection(&mut self) -> Option<Cut> {
        let view = self.view.clone();
        self.cx.update(|_, cx| view.read(cx).selection())
    }

    fn marks(&mut self) -> usize {
        let view = self.view.clone();
        self.cx.update(|_, cx| view.read(cx).marks().len())
    }
}

#[gpui::test]
fn a_click_takes_the_window_and_the_wheel_changes_what_it_takes(cx: &mut TestAppContext) {
    let mut stage = open(cx, PickSpec::default());
    stage.click(200.0, 120.0);
    assert_eq!(stage.selection(), Some(cut(40, 40, 200, 150)));
    stage.cx.keys("enter");
    let events = stage.told.take();
    let [PickEvent::Done(picked)] = &events[..] else { panic!("{events:?}") };
    assert_eq!((picked.screen, picked.window, picked.area), (1, Some(7), cut(40, 40, 200, 150)));
    assert_eq!((picked.picture.width(), picked.picture.height()), (200, 150));
    assert_eq!(picked.picture.color_at(0, 0), Some(0xC82828));
    stage.cx.keys("enter");
    assert!(stage.told.take().is_empty());
}

#[gpui::test]
fn the_wheel_steps_out_from_a_control_and_a_right_click_steps_back(cx: &mut TestAppContext) {
    let mut stage = open(cx, PickSpec::default());
    stage.hover(70.0, 70.0);
    let at = stage.at(70.0, 70.0);
    stage.cx.simulate_event(ScrollEvent { position: at, delta: ScrollDelta::Lines(point(0.0, 1.0)), ..ScrollEvent::default() });
    stage.click(70.0, 70.0);
    assert_eq!(stage.selection(), Some(cut(40, 40, 200, 150)));
    let at = stage.at(100.0, 100.0);
    stage.cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::default());
    stage.cx.run_until_parked();
    assert_eq!(stage.selection(), None);
    assert!(stage.told.take().is_empty());
    stage.cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::default());
    stage.cx.run_until_parked();
    assert!(matches!(stage.told.take()[..], [PickEvent::Cancelled]));
}

#[gpui::test]
fn a_drag_selects_moves_and_resizes_and_shift_keeps_it_square(cx: &mut TestAppContext) {
    let mut stage = open(cx, PickSpec::default());
    stage.drag((10.0, 200.0), (110.0, 260.0), Modifiers::default());
    assert_eq!(stage.selection(), Some(cut(10, 200, 100, 60)));
    stage.drag((60.0, 230.0), (80.0, 220.0), Modifiers::default());
    assert_eq!(stage.selection(), Some(cut(30, 190, 100, 60)));
    stage.drag((130.0, 220.0), (180.0, 220.0), Modifiers::default());
    assert_eq!(stage.selection(), Some(cut(30, 190, 150, 60)));
    stage.drag((200.0, 20.0), (240.0, 30.0), Modifiers { shift: true, ..Modifiers::default() });
    assert_eq!(stage.selection(), Some(cut(200, 20, 40, 40)));
}

#[gpui::test]
fn the_size_can_be_typed(cx: &mut TestAppContext) {
    let mut stage = open(cx, PickSpec::default());
    stage.drag((10.0, 200.0), (110.0, 260.0), Modifiers::default());
    stage.cx.press(Role::Button, "改选区大小 100 × 60");
    stage.cx.run_until_parked();
    stage.cx.simulate_input("50x40");
    let view = stage.view.clone();
    let typed = stage.cx.update(|_, cx| view.read(cx).sizing.as_ref().map(|sizing| sizing.input.read(cx).text(cx)));
    assert_eq!(typed.as_deref(), Some("50x40"));
    stage.cx.keys("enter");
    assert_eq!(stage.selection(), Some(cut(10, 200, 50, 40)));
    assert!(stage.told.take().is_empty());
}

#[gpui::test]
fn unsaved_marks_make_escape_ask_and_a_second_press_soon_after_closes(cx: &mut TestAppContext) {
    let mut stage = open(cx, PickSpec::default());
    stage.drag((20.0, 40.0), (280.0, 80.0), Modifiers::default());
    stage.cx.keys("r");
    stage.drag((60.0, 50.0), (120.0, 72.0), Modifiers::default());
    assert_eq!(stage.marks(), 1);
    stage.cx.keys("ctrl-z");
    assert_eq!(stage.marks(), 0);
    stage.cx.keys("ctrl-y");
    stage.cx.keys("escape");
    assert!(stage.told.take().is_empty());
    let session = stage.session.clone();
    assert_eq!(stage.cx.update(|_, cx| session.read(cx).asking_on()), Some(1));
    stage.cx.wait(3500);
    assert_eq!(stage.cx.update(|_, cx| session.read(cx).asking_on()), None);
    stage.cx.keys("escape");
    stage.cx.wait(200);
    stage.cx.simulate_event(KeyDownEvent { keystroke: Keystroke::parse("escape").expect("a key"), is_held: true, prefer_character_input: false });
    assert!(stage.told.take().is_empty());
    stage.cx.keys("escape");
    assert!(matches!(stage.told.take()[..], [PickEvent::Cancelled]));
}

#[gpui::test]
fn a_style_chosen_on_the_toolbar_is_told_so_it_can_be_remembered(cx: &mut TestAppContext) {
    let mut stage = open(cx, PickSpec::default());
    stage.drag((20.0, 20.0), (280.0, 80.0), Modifiers::default());
    stage.cx.keys("r");
    assert!(stage.told.take().is_empty());
    stage.cx.press(Role::Button, "颜色 #FF9500");
    let events = stage.told.take();
    assert!(matches!(events[..], [PickEvent::Styled(Style { color: 0xFF9500, level: Level::Medium, .. })]), "{events:?}");
    stage.cx.press(Role::Button, "颜色 #FF9500");
    assert!(stage.told.take().is_empty(), "nothing changed");
}

#[gpui::test]
fn without_marks_one_escape_is_enough_and_a_shell_hot_key_can_send_it(cx: &mut TestAppContext) {
    let mut stage = open(cx, PickSpec::default());
    let session = stage.session.clone();
    stage.cx.update(|_, cx| session.update(cx, |session, cx| session.escape(false, None, cx)));
    stage.cx.run_until_parked();
    assert!(matches!(stage.told.take()[..], [PickEvent::Cancelled]));
    stage.click(200.0, 120.0);
    stage.cx.keys("enter");
    assert!(stage.told.take().is_empty());
    stage.cx.update(|_, cx| session.update(cx, |session, cx| session.retry(cx)));
    stage.cx.keys("enter");
    assert!(matches!(stage.told.take()[..], [PickEvent::Done(_)]));
}

#[gpui::test]
fn escape_still_closes_while_the_caller_has_not_answered(cx: &mut TestAppContext) {
    let buttons = vec![PickButton::new("save", "download", "保存").key("ctrl-s")];
    let mut stage = open(cx, PickSpec { buttons, ..PickSpec::default() });
    stage.click(200.0, 120.0);
    stage.cx.keys("secondary-s");
    stage.cx.keys("enter");
    assert!(matches!(&stage.told.take()[..], [PickEvent::Button(..), PickEvent::Done(_)]), "a button does not lock the selection");
    stage.cx.keys("secondary-s enter");
    assert!(stage.told.take().is_empty(), "nothing more goes out once it is done");
    stage.cx.keys("escape");
    assert!(matches!(stage.told.take()[..], [PickEvent::Cancelled]));
    let session = stage.session.clone();
    stage.cx.update(|_, cx| session.update(cx, |session, cx| session.escape(false, None, cx)));
    stage.cx.run_until_parked();
    assert!(stage.told.take().is_empty(), "it is cancelled only once");
}

#[gpui::test]
fn quick_picking_finishes_when_the_button_is_let_go(cx: &mut TestAppContext) {
    let mut stage = open(cx, PickSpec { quick: true, ..PickSpec::default() });
    stage.drag((10.0, 10.0), (12.0, 11.0), Modifiers::default());
    assert!(matches!(stage.told.take()[..], [PickEvent::Done(_)]), "a click takes what is under it");
    let session = stage.session.clone();
    stage.cx.update(|_, cx| session.update(cx, |session, cx| session.retry(cx)));
    let at = stage.at(150.0, 150.0);
    stage.cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::default());
    stage.cx.run_until_parked();
    stage.drag((10.0, 200.0), (90.0, 260.0), Modifiers::default());
    let events = stage.told.take();
    let [PickEvent::Done(picked)] = &events[..] else { panic!("{events:?}") };
    assert_eq!(picked.area, cut(10, 200, 80, 60));
    assert!(stage.cx.node(Role::Toolbar, "标注工具").is_none());
}

#[gpui::test]
fn buttons_from_the_caller_answer_to_presses_and_keys(cx: &mut TestAppContext) {
    let buttons = (0..8).map(|at| PickButton::new(format!("b{at}"), "copy", format!("按钮{at}"))).collect::<Vec<_>>();
    let mut buttons = buttons;
    buttons[0] = PickButton::new("save", "download", "保存").key("ctrl-s");
    buttons[1] = PickButton::new("pin", "pin", "贴住").key("t");
    let mut stage = open(cx, PickSpec { buttons, ..PickSpec::default() });
    stage.cx.keys("i");
    assert!(stage.told.take().is_empty(), "nothing is selected yet");
    stage.click(200.0, 120.0);
    stage.cx.keys("secondary-s");
    let events = stage.told.take();
    let [PickEvent::Button(id, picked)] = &events[..] else { panic!("{events:?}") };
    assert_eq!((id.as_ref(), picked.window), ("save", Some(7)));
    let session = stage.session.clone();
    stage.cx.update(|_, cx| session.update(cx, |session, cx| session.retry(cx)));
    assert!(stage.cx.node(Role::Button, "按钮5").is_some());
    assert!(stage.cx.node(Role::Button, "按钮6").is_none());
    assert!(stage.cx.node(Role::Button, "更多").is_some());
    stage.cx.press(Role::Button, "按钮2");
    assert!(matches!(&stage.told.take()[..], [PickEvent::Button(id, _)] if id.as_ref() == "b2"));
}

#[gpui::test]
fn colours_are_copied_measures_show_while_held_and_the_card_toggles(cx: &mut TestAppContext) {
    let mut stage = open(cx, PickSpec::default());
    stage.hover(100.0, 100.0);
    stage.cx.keys("c");
    assert!(matches!(&stage.told.take()[..], [PickEvent::Color(color)] if color.as_ref() == "#C82828"));
    stage.cx.simulate_event(KeyDownEvent { keystroke: Keystroke::parse("m").expect("a key"), is_held: false, prefer_character_input: false });
    stage.cx.run_until_parked();
    let view = stage.view.clone();
    assert!(stage.cx.update(|_, cx| view.read(cx).measuring));
    stage.drag((100.0, 100.0), (130.0, 140.0), Modifiers::default());
    assert_eq!(stage.cx.update(|_, cx| view.read(cx).ruler), Some((100, 100)));
    stage.cx.simulate_event(KeyUpEvent { keystroke: Keystroke::parse("m").expect("a key") });
    stage.cx.run_until_parked();
    assert_eq!(stage.cx.update(|_, cx| view.read(cx).ruler), None, "letting the key go drops the ruler");
    assert_eq!(stage.selection(), None);
    assert!(stage.cx.node(Role::Group, "快捷键").is_none());
    stage.cx.keys("f1");
    assert!(stage.cx.node(Role::Group, "快捷键").is_some());
    assert!(matches!(stage.told.take()[..], [PickEvent::Hints(true)]));
}

#[gpui::test]
fn a_double_click_in_the_box_finishes(cx: &mut TestAppContext) {
    let mut stage = open(cx, PickSpec::default());
    stage.click(200.0, 120.0);
    let at = stage.at(120.0, 120.0);
    stage.cx.simulate_event(MouseDownEvent { button: MouseButton::Left, position: at, modifiers: Modifiers::default(), click_count: 2, first_mouse: false });
    stage.cx.run_until_parked();
    assert!(matches!(stage.told.take()[..], [PickEvent::Done(_)]));
}

#[gpui::test]
fn selecting_on_another_screen_drops_the_box_and_its_marks_here(cx: &mut TestAppContext) {
    let mut stage = open(cx, PickSpec::default());
    stage.drag((20.0, 40.0), (280.0, 80.0), Modifiers::default());
    stage.cx.keys("r");
    stage.drag((60.0, 50.0), (120.0, 72.0), Modifiers::default());
    assert_eq!(stage.marks(), 1);
    let session = stage.session.clone();
    stage.cx.update(|_, cx| session.update(cx, |session, cx| session.claim(2, cx)));
    stage.cx.run_until_parked();
    assert_eq!((stage.selection(), stage.marks()), (None, 0));
    assert!(!stage.cx.update(|_, cx| session.read(cx).unsaved()));
}

#[test]
fn the_card_of_keys_names_the_ones_that_work() {
    for lang in [crate::words::Lang::Zh, crate::words::Lang::En] {
        let rows = super::words::rows(true, lang);
        let undo = if cfg!(target_os = "macos") { "⌘Z / ⇧⌘Z" } else { "Ctrl+Z / Y" };
        assert!(rows.iter().any(|(keys, _)| keys == undo), "{rows:?}");
    }
}

#[gpui::test]
fn keys_still_work_after_the_size_was_left_for_a_tool(cx: &mut TestAppContext) {
    let mut stage = open(cx, PickSpec::default());
    stage.drag((10.0, 200.0), (110.0, 260.0), Modifiers::default());
    stage.cx.press(Role::Button, "改选区大小 100 × 60");
    stage.cx.press(Role::Button, "矩形 (R)");
    stage.cx.keys("enter");
    assert!(matches!(stage.told.take()[..], [PickEvent::Done(_)]));
}

#[gpui::test]
fn words_being_written_are_kept_when_the_size_is_typed(cx: &mut TestAppContext) {
    let mut stage = open(cx, PickSpec::default());
    stage.drag((10.0, 200.0), (110.0, 260.0), Modifiers::default());
    stage.cx.keys("i");
    stage.click(40.0, 220.0);
    stage.cx.simulate_input("字");
    let view = stage.view.clone();
    let written = |stage: &mut Stage<'_>| stage.cx.update(|_, cx| view.read(cx).writing.as_ref().map(|writing| writing.input.read(cx).text(cx)));
    assert_eq!(written(&mut stage).as_deref(), Some("字"));
    stage.cx.press(Role::Button, "改选区大小 100 × 60");
    assert_eq!((written(&mut stage), stage.marks()), (None, 1));
    stage.cx.keys("enter enter");
    let events = stage.told.take();
    let Some(PickEvent::Done(picked)) = events.last() else { panic!("{events:?}") };
    assert_eq!(picked.marks.len(), 1);
}

#[gpui::test]
fn an_edge_pulled_onto_the_other_keeps_the_box_and_its_marks(cx: &mut TestAppContext) {
    let mut stage = open(cx, PickSpec::default());
    stage.drag((10.0, 200.0), (110.0, 260.0), Modifiers::default());
    stage.cx.keys("r");
    stage.drag((30.0, 210.0), (60.0, 240.0), Modifiers::default());
    assert_eq!(stage.marks(), 1);
    stage.cx.keys("r");
    let view = stage.view.clone();
    let tool = stage.cx.update(|_, cx| view.read(cx).editor.tool());
    assert_eq!(tool, None);
    stage.drag((110.0, 230.0), (11.0, 230.0), Modifiers::default());
    assert_eq!((stage.marks(), stage.selection()), (1, Some(cut(10, 200, 100, 60))));
}

#[gpui::test]
fn enter_on_a_button_presses_it_and_does_not_finish(cx: &mut TestAppContext) {
    let mut stage = open(cx, PickSpec::default());
    stage.drag((10.0, 200.0), (110.0, 260.0), Modifiers::default());
    stage.cx.keys("tab enter");
    assert!(!stage.told.take().iter().any(|event| matches!(event, PickEvent::Done(_))));
    stage.cx.update(|window, cx| window.focus(&gpui::Focusable::focus_handle(stage.view.read(cx), cx), cx));
    stage.cx.keys("enter");
    assert!(stage.told.take().iter().any(|event| matches!(event, PickEvent::Done(_))));
}

#[gpui::test]
fn a_mark_carried_out_of_the_box_leaves_nothing_behind(cx: &mut TestAppContext) {
    let mut stage = open(cx, PickSpec::default());
    stage.drag((10.0, 200.0), (110.0, 260.0), Modifiers::default());
    stage.cx.keys("r");
    stage.drag((30.0, 210.0), (60.0, 240.0), Modifiers::default());
    stage.cx.keys("r");
    let (from, near, far) = (stage.at(30.0, 225.0), stage.at(40.0, 225.0), stage.at(260.0, 40.0));
    let view = stage.view.clone();
    stage.cx.simulate_mouse_move(from, None, Modifiers::default());
    stage.cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    let mut over = |to| {
        stage.cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
        stage.cx.run_until_parked();
        stage.cx.update(|_, cx| view.read(cx).layers.over.is_some())
    };
    assert_eq!((over(near), over(far)), (true, false));
}

#[gpui::test]
fn arrow_keys_move_the_box_by_a_pixel_and_resize_it_with_shift(cx: &mut TestAppContext) {
    let mut stage = open(cx, PickSpec::default());
    stage.drag((20.0, 40.0), (120.0, 90.0), Modifiers::default());
    let start = stage.selection().expect("a box");
    stage.cx.keys("right right down");
    assert_eq!(stage.selection(), Some(Cut { x: start.x + 2, y: start.y + 1, ..start }));
    stage.cx.keys("shift-right shift-up");
    assert_eq!(stage.selection(), Some(Cut { x: start.x + 2, y: start.y + 1, width: start.width + 1, height: start.height - 1 }));
    stage.cx.simulate_event(KeyDownEvent { keystroke: Keystroke::parse("left").expect("a key"), is_held: true, prefer_character_input: false });
    stage.cx.run_until_parked();
    assert_eq!(stage.selection().map(|cut| cut.x), Some(start.x + 1), "holding the key keeps moving it");
    stage.cx.keys("enter");
    assert!(matches!(&stage.told.take()[..], [PickEvent::Done(picked)] if picked.area.x == start.x + 1));
}

fn long_bar(cx: &mut TestAppContext) -> (Entity<LongBar>, Log<LongAct>, &mut VisualTestContext) {
    let held: Log<Entity<LongBar>> = Log::default();
    let told: Log<LongAct> = Log::default();
    let (keep, hear) = (held.clone(), told.clone());
    let cx = show(cx, move |window, cx| {
        let (keep, hear) = (keep.clone(), hear.clone());
        let state = window.use_keyed_state("long", cx, |window, cx| {
            let bar = cx.new(LongBar::new);
            cx.subscribe(&bar, move |_, _, act: &LongAct, _| hear.add(*act)).detach();
            window.focus(&bar.focus_handle(cx), cx);
            keep.add(bar.clone());
            bar
        });
        div().child(state.read(cx).clone())
    });
    cx.run_until_parked();
    (held.take().remove(0), told, cx)
}

#[gpui::test]
fn the_long_bar_answers_keys_and_buttons(cx: &mut TestAppContext) {
    let (_, told, cx) = long_bar(cx);
    cx.need(Role::Button, "开始自动滚动");
    cx.need(Role::Button, "改成横向拼接");
    cx.keys("space h enter ctrl-s escape");
    assert_eq!(told.take(), [LongAct::Toggle, LongAct::Turn, LongAct::Copy, LongAct::Save, LongAct::Cancel]);
    cx.press(Role::Button, "完成");
    cx.press(Role::Button, "保存");
    assert_eq!(told.take(), [LongAct::Copy, LongAct::Save]);
}

#[gpui::test]
fn the_long_bar_shows_what_happens_and_stops_turning_after_the_first_step(cx: &mut TestAppContext) {
    let (bar, told, cx) = long_bar(cx);
    let preview = Some((4, 2, vec![200; 32]));
    cx.update(|_, cx| bar.update(cx, |bar, cx| bar.show(LongShown { phase: LongPhase::Scrolling, length: 12345, frames: 3, paused: false, preview, ..LongShown::default() }, cx)));
    cx.run_until_parked();
    cx.redraw();
    cx.need(Role::Status, "正在往下滚动拼接……");
    cx.need(Role::Button, "暂停自动滚动");
    assert!(cx.node(Role::Button, "改成横向拼接").is_none());
    cx.keys("h");
    assert!(told.take().is_empty());
    cx.update(|_, cx| bar.update(cx, |bar, cx| bar.show(LongShown { phase: LongPhase::End, length: 12345, frames: 3, paused: true, ..LongShown::default() }, cx)));
    cx.run_until_parked();
    cx.need(Role::Button, "继续自动滚动");
    cx.update(|_, cx| bar.update(cx, |bar, cx| bar.show(LongShown { phase: LongPhase::Barred, frames: 1, paused: true, ..LongShown::default() }, cx)));
    cx.run_until_parked();
    cx.need(Role::Status, "自动滚动要先在系统设置里给浮屿开「辅助功能」。也可以自己在框里滚");
    cx.need(Role::Button, "继续自动滚动");
    assert_eq!(super::words::length(12345, false, crate::words::Lang::Zh), "高 12,345 px");
}

fn patches_on(stage: &mut Stage<'_>) -> Vec<(u32, Vec<String>)> {
    let view = stage.view.clone();
    stage.cx.update(|_, cx| {
        view.read(cx)
            .marks()
            .iter()
            .filter_map(|mark| if let Kind::Patch { lines, .. } = &mark.kind { Some((mark.color, lines.clone())) } else { None })
            .collect()
    })
}

fn lay(stage: &mut Stage<'_>, texts: &[&str]) {
    let patches: Vec<Patch> = texts.iter().map(|text| Patch { area: Span { x: 50.0, y: 50.0, width: 120.0, height: 30.0 }, text: (*text).to_owned(), size: 20.0 }).collect();
    let view = stage.view.clone();
    stage.cx.update(|_, cx| view.update(cx, |pick, cx| pick.patch(patches, cx)));
    stage.cx.run_until_parked();
}

#[gpui::test]
fn text_laid_over_the_picture_switches_off_and_on_undoes_and_leaves_with_a_moved_box(cx: &mut TestAppContext) {
    let buttons = vec![PickButton::new("translate", "languages", "翻译")];
    let mut stage = open(cx, PickSpec { buttons, ..PickSpec::default() });
    stage.click(200.0, 120.0);
    lay(&mut stage, &["你好"]);
    assert!(patches_on(&mut stage).is_empty(), "nothing was asked for yet");

    stage.cx.press(Role::Button, "翻译");
    lay(&mut stage, &["你好"]);
    assert_eq!(patches_on(&mut stage), [(0x00c8_2828, vec!["你好".to_owned()])]);
    lay(&mut stage, &["你好"]);
    assert!(patches_on(&mut stage).is_empty(), "the same again takes them away");
    lay(&mut stage, &["你好"]);
    lay(&mut stage, &["世界"]);
    assert_eq!(patches_on(&mut stage).len(), 1);
    stage.cx.keys("ctrl-z");
    assert_eq!(patches_on(&mut stage)[0].1, ["你好"]);

    stage.cx.keys("right");
    assert!(patches_on(&mut stage).is_empty(), "the box moved");
    lay(&mut stage, &["你好"]);
    assert!(patches_on(&mut stage).is_empty(), "an answer for the old box is dropped");
}

#[gpui::test]
fn the_size_is_reachable_by_tab_and_activates_on_space(cx: &mut TestAppContext) {
    let mut stage = open(cx, PickSpec::default());
    stage.drag((10.0, 200.0), (110.0, 260.0), Modifiers::default());
    let button = stage.cx.need(Role::Button, "改选区大小 100 × 60");
    assert!(button.supports_action(gpui::accesskit::Action::Focus));
    assert!(button.supports_action(gpui::accesskit::Action::Click));
    stage.cx.keys("shift-tab space");
    stage.cx.need(Role::TextInput, "改选区大小");
    stage.cx.simulate_input("40x30");
    stage.cx.keys("enter");
    assert_eq!(stage.selection(), Some(cut(10, 200, 40, 30)));
}

#[gpui::test]
fn cancellation_before_composition_finishes_does_not_deliver_a_picture(cx: &mut TestAppContext) {
    let mut stage = open(cx, PickSpec::default());
    stage.click(200.0, 120.0);
    let (view, session) = (stage.view.clone(), stage.session.clone());
    stage.cx.update(|window, cx| {
        view.update(cx, |view, cx| view.finish(None, window, cx));
        session.update(cx, |session, cx| session.cancel(cx));
    });
    stage.cx.run_until_parked();
    assert!(matches!(stage.told.take()[..], [PickEvent::Cancelled]));
}

#[gpui::test]
fn escape_while_composing_keeps_text_and_size_inputs_open(cx: &mut TestAppContext) {
    let mut stage = open(cx, PickSpec::default());
    stage.drag((10.0, 200.0), (110.0, 260.0), Modifiers::default());
    stage.cx.keys("i");
    stage.click(50.0, 230.0);
    stage.cx.simulate_input("已写");
    let view = stage.view.clone();
    stage.cx.update(|window, cx| {
        let input = view.read(cx).writing.as_ref().expect("writing").input.clone();
        input.update(cx, |input, cx| input.mark_composing("ni", window, cx));
    });
    stage.cx.keys("escape");
    assert!(stage.cx.update(|_, cx| view.read(cx).writing.is_some()));
    stage.cx.update(|window, cx| {
        let input = view.read(cx).writing.as_ref().expect("writing").input.clone();
        input.update(cx, |input, cx| input.mark_composing("", window, cx));
    });
    stage.cx.keys("escape");
    assert!(stage.cx.update(|_, cx| view.read(cx).writing.is_none()));

    stage.cx.press(Role::Button, "改选区大小 100 × 60");
    stage.cx.simulate_input("40x30");
    stage.cx.update(|window, cx| {
        let input = view.read(cx).sizing.as_ref().expect("sizing").input.clone();
        input.update(cx, |input, cx| input.mark_composing("ni", window, cx));
    });
    stage.cx.keys("escape");
    assert!(stage.cx.update(|_, cx| view.read(cx).sizing.is_some()));
    stage.cx.update(|window, cx| {
        let input = view.read(cx).sizing.as_ref().expect("sizing").input.clone();
        input.update(cx, |input, cx| input.mark_composing("", window, cx));
    });
    stage.cx.keys("escape");
    assert!(stage.cx.update(|_, cx| view.read(cx).sizing.is_none()));
}

#[gpui::test]
fn custom_button_shortcuts_match_plus_uppercase_shift_and_platform_modifiers(cx: &mut TestAppContext) {
    let buttons = vec![
        PickButton::new("save", "download", "保存").key("Ctrl+S"),
        PickButton::new("save-as", "download", "另存").key("ctrl-shift-s"),
        PickButton::new("pin", "pin", "贴住").key("S"),
    ];
    let mut stage = open(cx, PickSpec { buttons, ..PickSpec::default() });
    stage.click(200.0, 120.0);
    if cfg!(target_os = "macos") {
        stage.cx.keys("ctrl-s");
        assert!(stage.told.take().is_empty());
    }
    stage.cx.keys("secondary-s");
    assert!(matches!(&stage.told.take()[..], [PickEvent::Button(id, _)] if id.as_ref() == "save"));
    let session = stage.session.clone();
    stage.cx.update(|_, cx| session.update(cx, |session, cx| session.retry(cx)));
    stage.cx.keys("secondary-shift-s");
    assert!(matches!(&stage.told.take()[..], [PickEvent::Button(id, _)] if id.as_ref() == "save-as"));
    stage.cx.update(|_, cx| session.update(cx, |session, cx| session.retry(cx)));
    stage.cx.keys("s");
    assert!(matches!(&stage.told.take()[..], [PickEvent::Button(id, _)] if id.as_ref() == "pin"));
}
