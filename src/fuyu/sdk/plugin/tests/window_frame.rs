use std::cell::RefCell;

use fuyu_plugin::api::{Inbound, Outbound, Signal, SignalKind, Start, UserAct, ViewFrame, WidgetContext, raw, read_batch};
use fuyu_plugin::view::{Action, text};
use fuyu_plugin::{Closed, Cx, Env, Failure, Frame, Node, Plugin, Point, Row, RowsRequest, Runtime, Surface};
use serde::{Deserialize, Serialize};

const WIDE: Frame = Frame::new(960, 64, false);
const NARROW: Frame = Frame::new(48, 720, true);
const STRIP: Frame = Frame::new(160, 32, true);

#[derive(Debug, PartialEq)]
enum Event {
    View(Surface),
    Rows(Surface),
    Click(Surface),
    Visible(Surface, bool),
    Closed(String, Closed),
    Command,
    Background,
}

use Event::{Background, Click, Command, Rows, View, Visible};

#[derive(Serialize, Deserialize)]
enum Act {
    Click,
    Redraw,
    Defer,
    Later,
}

#[derive(Default, Serialize, Deserialize)]
struct Probe {
    #[serde(skip)]
    seen: RefCell<Vec<(Event, ViewFrame)>>,
}

impl Probe {
    fn record(&self, event: Event, env: &Env) {
        let instance = match &event {
            View(s) | Rows(s) | Click(s) | Visible(s, _) => s.instance.as_deref(),
            _ => None,
        };
        assert_eq!(env.widget_instance(), instance, "{event:?}");
        self.seen.borrow_mut().push((event, env.frame()));
    }
}

impl Plugin for Probe {
    type Act = Act;

    fn start(&mut self, cx: &mut Cx<Act>) {
        cx.watch(Signal::<(), ()>::new("probe/v1", "tick", SignalKind::Event), (), |()| Act::Later);
    }

    fn view(&self, surface: &Surface, env: &Env) -> Node {
        self.record(View(surface.clone()), env);
        text("probe").into()
    }

    fn rows(&self, request: RowsRequest<'_>) -> Vec<Row> {
        self.record(Rows(request.surface.clone()), request.env);
        Vec::new()
    }

    fn visible(&mut self, surface: &Surface, visible: bool, cx: &mut Cx<Act>) {
        assert_eq!(cx.is_visible(surface), visible);
        assert!(cx.surface().is_none());
        self.record(Visible(surface.clone(), visible), cx);
    }

    fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
        if matches!(act, Act::Later) {
            assert!(cx.surface().is_none());
            return self.record(Background, cx);
        }
        let surface = cx.surface().unwrap().clone();
        self.record(Click(surface.clone()), cx);
        match act {
            Act::Redraw => cx.redraw(&surface),
            Act::Defer => {
                cx.post(Act::Later);
                cx.run(async {}, |()| Act::Later);
            }
            _ => {}
        }
    }

    fn command(&mut self, _: &str, cx: &mut Cx<Act>) {
        assert!(cx.surface().is_none());
        self.record(Command, cx);
    }

    fn banner_closed(&mut self, id: &str, why: Closed, cx: &mut Cx<Act>) {
        self.record(Event::Closed(id.to_owned(), why), cx);
    }
}

fn window(id: &str) -> Surface {
    Surface::new(Point::Window, id)
}

fn plain(area: Frame) -> ViewFrame {
    ViewFrame { area, widget: None }
}

fn widget(instance: &str, area: Frame, revision: u64) -> ViewFrame {
    let context = WidgetContext {
        instance: instance.into(),
        place: "desktop".into(),
        size: "m".into(),
        config: [("label".into(), instance.into())].into(),
        revision,
    };
    ViewFrame { area, widget: Some(Box::new(context)) }
}

fn draw(id: u64, surface: &Surface, frame: Frame) -> Inbound {
    Inbound::Render { id, surface: surface.clone(), frame }
}

fn draw_widget(id: u64, surface: &Surface, frame: &ViewFrame) -> Inbound {
    Inbound::RenderWidget { id, surface: surface.clone(), frame: frame.clone() }
}

fn rows(id: u64, surface: &Surface) -> Inbound {
    Inbound::Rows { id, surface: surface.clone(), list: "items".into(), from: 10, to: 20 }
}

fn act(surface: &Surface, action: Act) -> Inbound {
    Inbound::Act { seq: 7, surface: surface.clone(), act: UserAct::new(Action::of(&action)) }
}

fn click(surface: &Surface) -> Inbound {
    act(surface, Act::Click)
}

fn show(surface: &Surface, visible: bool) -> Inbound {
    Inbound::Visible { surface: surface.clone(), visible }
}

fn turn(app: &mut Runtime<Probe>, messages: impl IntoIterator<Item = Inbound>) -> Vec<Outbound> {
    app.turn(messages.into_iter().map(Ok).collect())
}

#[test]
fn clicks_and_rows_read_their_own_window_even_before_a_visibility_notice() {
    let mut app = Runtime::<Probe>::default();
    let (a, b, c) = (window("bar#bottom"), window("bar#left"), window("taskbar"));
    for message in [
        Inbound::Start(Box::new(Start::new(1))),
        draw(2, &a, WIDE), draw(3, &b, NARROW), click(&a), rows(4, &a),
        click(&c), rows(5, &c), show(&a, true), draw(6, &c, STRIP), rows(8, &b), click(&a),
    ] {
        let wire = serde_json::to_vec(&[message]).unwrap();
        let out = app.turn(read_batch(&wire));
        assert!(!out.iter().any(|m| matches!(m, Outbound::Failed { .. })), "{out:?}");
    }
    assert_eq!(app.plugin().seen.take(), [
        (View(a.clone()), plain(WIDE)),
        (View(b.clone()), plain(NARROW)),
        (Click(a.clone()), plain(WIDE)),
        (Rows(a.clone()), plain(WIDE)),
        (Click(c.clone()), ViewFrame::default()),
        (Rows(c.clone()), ViewFrame::default()),
        (Visible(a.clone(), true), plain(WIDE)),
        (View(c), plain(STRIP)),
        (Rows(b), plain(NARROW)),
        (Click(a), plain(WIDE)),
    ]);
}

#[test]
fn hiding_reads_the_last_frame_once_and_reopening_waits_for_a_new_one() {
    let mut app = Runtime::default();
    let (a, b) = (window("dock"), window("sidebar"));
    turn(&mut app, [show(&a, true), show(&b, true), draw(1, &a, WIDE), draw(2, &b, NARROW)]);
    app.plugin().seen.borrow_mut().clear();
    turn(&mut app, [show(&a, false), click(&a), rows(3, &a), show(&a, true), click(&a)]);
    turn(&mut app, [rows(4, &a), click(&b), draw(5, &a, STRIP), draw(6, &a, WIDE), rows(8, &a)]);
    assert_eq!(app.plugin().seen.take(), [
        (Visible(a.clone(), false), plain(WIDE)),
        (Click(a.clone()), ViewFrame::default()),
        (Rows(a.clone()), ViewFrame::default()),
        (Visible(a.clone(), true), ViewFrame::default()),
        (Click(a.clone()), ViewFrame::default()),
        (Rows(a.clone()), ViewFrame::default()),
        (Click(b), plain(NARROW)),
        (View(a.clone()), plain(STRIP)),
        (View(a.clone()), plain(WIDE)),
        (Rows(a), plain(WIDE)),
    ]);
}

#[test]
fn a_window_a_page_and_two_widgets_with_the_same_id_keep_separate_frames() {
    let mut app = Runtime::default();
    let (win, page) = (window("meter"), Surface::page("meter"));
    let meter = Surface::new(Point::Widget, "meter");
    let a = meter.clone().with_instance(Some("desktop/1".into()));
    let b = meter.clone().with_instance(Some("desktop/2".into()));
    let left = widget("desktop/1", Frame::new(224, 98, true), 3);
    let right = widget("desktop/2", Frame::new(340, 98, false), 9);
    turn(&mut app, [show(&a, true), show(&b, true), show(&win, true)]);
    app.plugin().seen.borrow_mut().clear();
    turn(&mut app, [
        draw_widget(1, &a, &left), draw(2, &win, WIDE), draw_widget(3, &b, &right),
        rows(4, &win), draw(5, &page, NARROW), click(&a), click(&win), rows(6, &page),
        rows(8, &b), click(&meter), show(&a, false), show(&a, true), rows(9, &a), click(&b),
    ]);
    assert_eq!(app.plugin().seen.take(), [
        (View(a.clone()), left.clone()),
        (View(win.clone()), plain(WIDE)),
        (View(b.clone()), right.clone()),
        (Rows(win.clone()), plain(WIDE)),
        (View(page.clone()), plain(NARROW)),
        (Click(a.clone()), left.clone()),
        (Click(win), plain(WIDE)),
        (Rows(page), plain(NARROW)),
        (Rows(b.clone()), right.clone()),
        (Click(meter), ViewFrame::default()),
        (Visible(a.clone(), false), left),
        (Visible(a.clone(), true), ViewFrame::default()),
        (Rows(a), ViewFrame::default()),
        (Click(b), right),
    ]);
}

#[test]
fn commands_signals_and_deferred_actions_do_not_inherit_the_last_window() {
    let mut app = Runtime::default();
    let (a, b) = (window("dock"), window("sidebar"));
    let out = turn(&mut app, [
        Inbound::Start(Box::new(Start::new(1))),
        show(&a, true), show(&b, true), draw(2, &a, WIDE), draw(3, &b, NARROW),
    ]);
    let watch = out.iter().find_map(|message| match message {
        Outbound::Watch { id, .. } => Some(*id),
        _ => None,
    }).unwrap();
    app.plugin().seen.borrow_mut().clear();
    let out = turn(&mut app, [act(&a, Act::Redraw)]);
    assert!(matches!(out.as_slice(), [Outbound::Changed { surface, list: None }] if surface == &a));
    let out = turn(&mut app, [
        Inbound::Command { id: 4, command: "open".into(), input: None },
        Inbound::Signal { watch, seq: 5, body: raw(&()).unwrap() },
        act(&a, Act::Defer), draw(6, &b, STRIP),
    ]);
    let changes: Vec<_> = out.into_iter().filter_map(|message| match message {
        Outbound::Changed { surface, list: None } => Some(surface),
        _ => None,
    }).collect();
    assert_eq!(changes.len(), 2);
    assert!(changes.contains(&a) && changes.contains(&b));
    assert_eq!(app.plugin().seen.take(), [
        (Click(a.clone()), plain(WIDE)),
        (Command, ViewFrame::default()),
        (Background, ViewFrame::default()),
        (Click(a), plain(WIDE)),
        (View(b), plain(STRIP)),
        (Background, ViewFrame::default()),
        (Background, ViewFrame::default()),
    ]);
}

#[test]
fn closed_keeps_its_callback_and_does_not_remove_an_open_window_on_refusal() {
    let mut app = Runtime::default();
    let a = window("note");
    let banner = Surface::new(Point::Banner, "note");
    turn(&mut app, [show(&a, true), draw(1, &a, WIDE), draw(2, &banner, STRIP)]);
    app.plugin().seen.borrow_mut().clear();
    turn(&mut app, [
        Inbound::Closed { surface: banner.clone(), why: Closed::Expired },
        click(&banner), click(&a),
        Inbound::Closed { surface: a.clone(), why: Closed::HandedBack },
        show(&a, false), click(&a),
    ]);
    assert_eq!(app.plugin().seen.take(), [
        (Event::Closed("note".into(), Closed::Expired), ViewFrame::default()),
        (Click(banner), ViewFrame::default()),
        (Click(a.clone()), plain(WIDE)),
        (Event::Closed("note".into(), Closed::HandedBack), ViewFrame::default()),
        (Visible(a.clone(), false), plain(WIDE)),
        (Click(a), ViewFrame::default()),
    ]);
}

#[test]
fn stopping_and_starting_each_release_frames_and_visibility() {
    let mut app = Runtime::default();
    let win = window("note");
    let card = Surface::new(Point::Widget, "meter").with_instance(Some("desktop/1".into()));
    for boundary in [Inbound::Stop { id: 3 }, Inbound::Start(Box::new(Start::new(4)))] {
        turn(&mut app, [
            show(&win, true), show(&card, true), draw(1, &win, WIDE),
            draw_widget(2, &card, &widget("desktop/1", STRIP, 1)), boundary,
        ]);
        app.plugin().seen.borrow_mut().clear();
        let out = turn(&mut app, [click(&win), rows(5, &card)]);
        assert!(!out.iter().any(|m| matches!(m, Outbound::Changed { .. })));
        assert_eq!(app.plugin().seen.take(), [
            (Click(win.clone()), ViewFrame::default()),
            (Rows(card.clone()), ViewFrame::default()),
        ]);
    }
}

#[test]
fn a_legacy_render_replaces_widget_data_and_a_mismatched_frame_is_rejected() {
    let mut app = Runtime::default();
    let card = Surface::new(Point::Widget, "meter").with_instance(Some("desktop/1".into()));
    let other = window("meter").with_instance(Some("desktop/1".into()));
    let frame = widget("desktop/1", WIDE, 1);
    turn(&mut app, [draw_widget(1, &card, &frame)]);
    app.plugin().seen.borrow_mut().clear();
    let out = turn(&mut app, [
        draw(2, &card, NARROW), click(&card), draw_widget(3, &other, &frame),
        rows(4, &card), draw_widget(5, &card, &widget("desktop/2", WIDE, 8)), click(&card),
    ]);
    for id in [3, 5] {
        assert!(out.iter().any(|m| matches!(m, Outbound::Failed { id: reply, failure }
            if *reply == id && failure.is(Failure::BAD_PARAMS))));
    }
    assert_eq!(app.plugin().seen.take(), [
        (View(card.clone()), plain(NARROW)),
        (Click(card.clone()), plain(NARROW)),
        (Rows(card.clone()), plain(NARROW)),
        (Click(card), ViewFrame::default()),
    ]);
}

#[test]
fn only_rendered_hidden_surfaces_count_toward_the_last_128_frames() {
    let mut app = Runtime::default();
    let meter = Surface::new(Point::Widget, "meter");
    let a = meter.clone().with_instance(Some("desktop/1".into()));
    let b = meter.clone().with_instance(Some("desktop/2".into()));
    let preview = |id| window(&format!("preview#{id}"));
    turn(&mut app, [show(&a, true), draw(1, &meter, STRIP), draw(2, &b, NARROW)]);
    turn(&mut app, (3..=128).map(|id| draw(id, &preview(id), STRIP)));
    app.plugin().seen.borrow_mut().clear();
    turn(&mut app, [click(&meter), draw(129, &preview(129), STRIP), click(&meter), click(&a)]);
    assert_eq!(app.plugin().seen.take(), [
        (Click(meter.clone()), plain(STRIP)),
        (View(preview(129)), plain(STRIP)),
        (Click(meter), ViewFrame::default()),
        (Click(a.clone()), ViewFrame::default()),
    ]);

    let frame = widget("desktop/1", WIDE, 1);
    turn(&mut app, [
        draw_widget(130, &a, &frame), click(&b), draw(131, &b, STRIP), draw(132, &b, WIDE),
        rows(133, &preview(3)), draw(134, &preview(130), NARROW),
        click(&preview(3)), click(&preview(4)), click(&b), click(&a),
    ]);
    assert_eq!(app.plugin().seen.take(), [
        (View(a.clone()), frame.clone()),
        (Click(b.clone()), plain(NARROW)),
        (View(b.clone()), plain(STRIP)),
        (View(b.clone()), plain(WIDE)),
        (Rows(preview(3)), plain(STRIP)),
        (View(preview(130)), plain(NARROW)),
        (Click(preview(3)), ViewFrame::default()),
        (Click(preview(4)), plain(STRIP)),
        (Click(b), plain(WIDE)),
        (Click(a), frame),
    ]);
}

#[test]
fn unannounced_renders_expire_without_evicting_visible_windows() {
    let mut app = Runtime::default();
    let open = window("open");
    turn(&mut app, [show(&open, true), draw(1, &open, WIDE)]);
    turn(&mut app, (2..=1000).map(|id| draw(id, &window(&format!("preview#{id}")), NARROW)));
    app.plugin().seen.borrow_mut().clear();
    turn(&mut app, [click(&open), click(&window("preview#2")), click(&window("preview#1000"))]);
    assert_eq!(app.plugin().seen.take(), [
        (Click(open), plain(WIDE)),
        (Click(window("preview#2")), ViewFrame::default()),
        (Click(window("preview#1000")), plain(NARROW)),
    ]);
}
