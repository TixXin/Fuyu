use std::cell::RefCell;
use std::panic::{AssertUnwindSafe, catch_unwind};

use fuyu_plugin::api::{Inbound, Start, UserAct, ViewFrame, WidgetContext};
use fuyu_plugin::fake::Fake;
use fuyu_plugin::view::{Action, List, button, column, list, menu, menu_item, row_item, text};
use fuyu_plugin::{Closed, Cx, Env, Frame, Node, Plugin, Point, Row, RowsRequest, Surface};
use serde::{Deserialize, Serialize};
use serde_json::json;

const DEFAULT: Frame = Frame::new(640, 360, true);
const WIDE_DARK: Frame = Frame::new(960, 64, true);
const NARROW_LIGHT: Frame = Frame::new(48, 720, false);
const STRIP_LIGHT: Frame = Frame::new(320, 44, false);

#[derive(Debug, Clone, PartialEq, Eq)]
enum Trace {
    View(Surface, ViewFrame),
    Rows(Surface, ViewFrame),
    Visible(Surface, bool, ViewFrame),
    Act(String, Option<Surface>, ViewFrame),
}

#[derive(Clone, Serialize, Deserialize)]
enum Act {
    Open,
    Tidy,
    Menu,
    Files,
    PickRow(u32),
    WriteCard,
    Ping,
}

#[derive(Default, Serialize, Deserialize)]
struct Probe {
    saved_ticks: u32,
    #[serde(skip)]
    traces: RefCell<Vec<Trace>>,
}

impl Probe {
    fn take(&self) -> Vec<Trace> {
        self.traces.take()
    }
}

impl Plugin for Probe {
    type Act = Act;

    fn view(&self, surface: &Surface, env: &Env) -> Node {
        let frame = env.frame();
        assert_eq!(frame.area.width, env.frame().width);
        if frame.width == 999 {
            panic!("模拟视图崩溃");
        }
        if frame.width == 777 {
            return button("").on(Act::Open).into();
        }
        self.traces.borrow_mut().push(Trace::View(surface.clone(), frame.clone()));
        let theme = if frame.dark { "dark" } else { "light" };
        let summary = match &frame.widget {
            Some(w) => format!(
                "{}x{}:{theme}:{}:{}:rev={}:unit={}",
                frame.width,
                frame.height,
                w.place,
                w.instance,
                w.revision,
                w.config.get("unit").and_then(|v| v.as_str()).unwrap_or("-"),
            ),
            None => format!("{}x{}:{theme}", frame.width, frame.height),
        };
        let mut items = vec![
            Node::from(text(summary)),
            button("打开").on(Act::Open).into(),
            button("记一次").on(Act::WriteCard).into(),
            menu("更多", [menu_item("switch", "切换").on(Act::Menu)]).into(),
            List::of("files", [row_item("editor", "编辑器")]).takes(Act::Files).into(),
            list("paged", 70).into(),
        ];
        if frame.width >= 800 {
            items.push(button("整理").confirm("确定整理？").on(Act::Tidy).into());
        }
        column(items).into()
    }

    fn rows(&self, request: RowsRequest<'_>) -> Vec<Row> {
        self.traces.borrow_mut().push(Trace::Rows(request.surface.clone(), request.env.frame()));
        request
            .range()
            .map(|i| row_item(format!("item-{i}"), format!("第{i}项")).on(Act::PickRow(i)))
            .collect()
    }

    fn visible(&mut self, surface: &Surface, visible: bool, cx: &mut Cx<Act>) {
        self.traces.borrow_mut().push(Trace::Visible(surface.clone(), visible, cx.frame()));
    }

    fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
        let frame = cx.frame();
        let surface = cx.surface().cloned();
        let tag = match act {
            Act::Open => "open".to_owned(),
            Act::Tidy => "tidy".to_owned(),
            Act::Menu => "menu".to_owned(),
            Act::Files => format!(
                "files:{}:{}:{:?}",
                cx.list().unwrap_or("-"),
                cx.row().unwrap_or("-"),
                cx.value::<Vec<String>>().unwrap_or_default(),
            ),
            Act::PickRow(i) => format!("row:{i}"),
            Act::WriteCard => {
                self.saved_ticks += 1;
                if let Some(widget) = &frame.widget {
                    let next = widget.config.get("count").and_then(|v| v.as_u64()).unwrap_or(0) + 1;
                    cx.only_update_widget(&widget.instance, widget.revision, [("count".into(), json!(next))].into());
                    format!("card:{}:{}", widget.instance, widget.revision)
                } else {
                    "card:none".to_owned()
                }
            }
            Act::Ping => "ping".to_owned(),
        };
        self.traces.borrow_mut().push(Trace::Act(tag, surface, frame));
    }
}

fn plain(area: Frame) -> ViewFrame {
    ViewFrame { area, widget: None }
}

fn widget_frame(instance: &str, place: &str, size: &str, area: Frame, unit: &str, revision: u64) -> ViewFrame {
    ViewFrame {
        area,
        widget: Some(Box::new(WidgetContext {
            instance: instance.to_owned(),
            place: place.to_owned(),
            size: size.to_owned(),
            config: [("unit".to_owned(), json!(unit)), ("count".to_owned(), json!(2))].into(),
            revision,
        })),
    }
}

#[test]
fn same_named_windows_keep_distinct_sizes_and_themes_across_reads_clicks_menus_lists_and_drops() {
    let mut host = Fake::<Probe>::new().start();
    let left = Surface::new(Point::Window, "dock#left");
    let bottom = Surface::new(Point::Window, "dock#bottom");
    let side = Surface::new(Point::Window, "dock").with_instance(Some("side".into()));
    let side_frame = plain(STRIP_LIGHT);

    let left_tree = host.render_with_frame(&left, plain(NARROW_LIGHT));
    let bottom_tree = host.render_with_frame(&bottom, plain(WIDE_DARK));
    host.render_with_frame(&side, side_frame.clone());
    assert!(matches!(left_tree, Node::Stack(_)));
    assert!(matches!(bottom_tree, Node::Stack(_)));
    host.plugin().take();

    let left_texts = host.texts(&left);
    assert!(left_texts.iter().any(|t| t == "48x720:light"), "{left_texts:?}");
    host.click(&left, "打开");
    host.pick(&left, "更多", "切换");

    host.drop_files(&bottom, "files", &["/virtual/alpha.txt"]);
    host.drop_files_on(&bottom, "files", "editor", &[r"V:\box\beta.txt"]);
    let paged = host.row_texts(&bottom, "paged", 60, 63);
    assert_eq!(paged, ["第60项", "第61项", "第62项"]);
    host.tap(&bottom, "item-62");

    host.click(&bottom, "整理");
    assert_eq!(host.asking(&bottom), ["确定整理？"]);
    assert!(host.texts(&bottom).iter().any(|t| t == "确定整理？"));
    host.click(&bottom, "确定整理？");
    assert!(host.asking(&bottom).is_empty());

    assert!(host.texts(&side).iter().any(|t| t == "320x44:light"));

    assert_eq!(
        host.plugin().take(),
        vec![
            Trace::View(left.clone(), plain(NARROW_LIGHT)),
            Trace::View(left.clone(), plain(NARROW_LIGHT)),
            Trace::Act("open".into(), Some(left.clone()), plain(NARROW_LIGHT)),
            Trace::View(left.clone(), plain(NARROW_LIGHT)),
            Trace::Act("menu".into(), Some(left.clone()), plain(NARROW_LIGHT)),
            Trace::View(bottom.clone(), plain(WIDE_DARK)),
            Trace::Act("files:files:-:[\"/virtual/alpha.txt\"]".into(), Some(bottom.clone()), plain(WIDE_DARK)),
            Trace::View(bottom.clone(), plain(WIDE_DARK)),
            Trace::Act(r#"files:files:editor:["V:\\box\\beta.txt"]"#.into(), Some(bottom.clone()), plain(WIDE_DARK)),
            Trace::View(bottom.clone(), plain(WIDE_DARK)),
            Trace::Rows(bottom.clone(), plain(WIDE_DARK)),
            Trace::View(bottom.clone(), plain(WIDE_DARK)),
            Trace::View(bottom.clone(), plain(WIDE_DARK)),
            Trace::Rows(bottom.clone(), plain(WIDE_DARK)),
            Trace::View(bottom.clone(), plain(WIDE_DARK)),
            Trace::Rows(bottom.clone(), plain(WIDE_DARK)),
            Trace::Act("row:62".into(), Some(bottom.clone()), plain(WIDE_DARK)),
            Trace::View(bottom.clone(), plain(WIDE_DARK)),
            Trace::View(bottom.clone(), plain(WIDE_DARK)),
            Trace::View(bottom.clone(), plain(WIDE_DARK)),
            Trace::View(bottom.clone(), plain(WIDE_DARK)),
            Trace::Act("tidy".into(), Some(bottom.clone()), plain(WIDE_DARK)),
            Trace::View(bottom.clone(), plain(WIDE_DARK)),
            Trace::View(side, side_frame),
        ],
    );

    host.click(&bottom, "整理");
    assert_eq!(host.asking(&bottom), ["确定整理？"]);
    host.render_with_frame(&bottom, plain(NARROW_LIGHT));
    assert!(host.asking(&bottom).is_empty());
}

#[test]
fn desktop_and_home_widgets_with_the_same_number_keep_places_configs_and_full_revisions() {
    let mut host = Fake::<Probe>::new().start();
    let desktop = Surface::new(Point::Widget, "meter").with_instance(Some("desktop/1".into()));
    let home = Surface::new(Point::Widget, "meter").with_instance(Some("1".into()));
    let desk_rev = 9_007_199_254_740_993_u64;
    let home_rev = u64::MAX;
    let desk_frame = widget_frame("desktop/1", "desktop", "m", Frame::new(224, 98, true), "C", desk_rev);
    let home_frame = widget_frame("1", "home", "s", Frame::new(96, 98, false), "F", home_rev);

    host.show(&desktop);
    host.show(&home);
    host.render_with_frame(&desktop, desk_frame.clone());
    host.render_with_frame(&home, home_frame.clone());
    host.plugin().take();

    let desk_texts = host.texts(&desktop);
    assert!(
        desk_texts.iter().any(|t| t == &format!("224x98:dark:desktop:desktop/1:rev={desk_rev}:unit=C")),
        "{desk_texts:?}"
    );
    host.click(&desktop, "记一次");

    let home_texts = host.texts(&home);
    assert!(
        home_texts.iter().any(|t| t == &format!("96x98:light:home:1:rev={home_rev}:unit=F")),
        "{home_texts:?}"
    );
    host.click(&home, "记一次");

    assert_eq!(
        host.plugin().take(),
        vec![
            Trace::View(desktop.clone(), desk_frame.clone()),
            Trace::View(desktop.clone(), desk_frame.clone()),
            Trace::Act(format!("card:desktop/1:{desk_rev}"), Some(desktop.clone()), desk_frame),
            Trace::View(home.clone(), home_frame.clone()),
            Trace::View(home.clone(), home_frame.clone()),
            Trace::Act(format!("card:1:{home_rev}"), Some(home.clone()), home_frame.clone()),
        ],
    );

    let bumped = widget_frame("desktop/1", "desktop", "w", Frame::new(456, 98, false), "K", desk_rev + 2);
    host.send(Inbound::RenderWidget { id: 500, surface: desktop.clone(), frame: bumped.clone() });
    host.plugin().take();
    host.click(&desktop, "记一次");
    host.render(&home);
    assert_eq!(
        host.plugin().take(),
        vec![
            Trace::View(desktop.clone(), bumped.clone()),
            Trace::Act(format!("card:desktop/1:{}", desk_rev + 2), Some(desktop.clone()), bumped),
            Trace::View(home.clone(), home_frame.clone()),
        ],
    );

    let plain_card = plain(Frame::new(180, 98, false));
    host.render_with_frame(&desktop, plain_card.clone());
    host.plugin().take();
    host.click(&desktop, "记一次");
    host.render(&home);
    assert_eq!(
        host.plugin().take(),
        vec![
            Trace::View(desktop.clone(), plain_card.clone()),
            Trace::Act("card:none".into(), Some(desktop), plain_card),
            Trace::View(home, home_frame),
        ],
    );
}

#[test]
fn wrong_instances_unknown_points_and_broken_trees_fail_and_drop_stale_frames() {
    let mut host = Fake::<Probe>::new().start();
    let desktop = Surface::new(Point::Widget, "meter").with_instance(Some("desktop/1".into()));
    let home = Surface::new(Point::Widget, "meter").with_instance(Some("1".into()));
    let bare_widget = Surface::new(Point::Widget, "meter");
    let win = Surface::new(Point::Window, "meter").with_instance(Some("desktop/1".into()));
    let unknown = Surface::new(Point::Unknown, "meter");

    let desk_frame = widget_frame("desktop/1", "desktop", "m", Frame::new(224, 98, true), "C", 7);
    let home_frame = widget_frame("1", "home", "s", Frame::new(96, 98, false), "F", 11);
    host.render_with_frame(&home, home_frame.clone());

    for bad in [
        home_frame.clone(),
        plain(Frame::new(777, 120, false)),
        plain(Frame::new(999, 120, false)),
    ] {
        host.render_with_frame(&desktop, desk_frame.clone());
        host.plugin().take();
        let failed = catch_unwind(AssertUnwindSafe(|| {
            host.render_with_frame(&desktop, bad);
        }));
        assert!(failed.is_err());
        host.plugin().take();
        host.render(&desktop);
        host.render(&home);
        assert_eq!(
            host.plugin().take(),
            vec![
                Trace::View(desktop.clone(), plain(DEFAULT)),
                Trace::View(home.clone(), home_frame.clone()),
            ],
        );
    }

    host.render_with_frame(&bare_widget, plain(STRIP_LIGHT));
    assert!(catch_unwind(AssertUnwindSafe(|| host.render_with_frame(&bare_widget, desk_frame.clone()))).is_err());
    host.render_with_frame(&win, plain(NARROW_LIGHT));
    assert!(catch_unwind(AssertUnwindSafe(|| host.render_with_frame(&win, desk_frame))).is_err());
    assert!(catch_unwind(AssertUnwindSafe(|| host.render_with_frame(&unknown, plain(STRIP_LIGHT)))).is_err());

    host.plugin().take();
    host.render(&bare_widget);
    host.render(&win);
    host.render(&home);
    assert_eq!(
        host.plugin().take(),
        vec![
            Trace::View(bare_widget, plain(DEFAULT)),
            Trace::View(win, plain(DEFAULT)),
            Trace::View(home, home_frame),
        ],
    );
}

#[test]
fn hiding_reopening_refused_reopen_closing_restarting_and_hidden_cap_match_runtime_rules() {
    let mut host = Fake::<Probe>::new().start();
    let a = Surface::new(Point::Window, "bar#a");
    let b = Surface::new(Point::Window, "bar#b");
    let hidden_win = Surface::new(Point::Window, "bar#c");
    let page = Surface::page("bar#a");

    host.show(&a);
    host.show(&b);
    host.render_with_frame(&a, plain(NARROW_LIGHT));
    host.render_with_frame(&b, plain(WIDE_DARK));
    host.plugin().take();

    host.hide(&a);
    host.show(&a);
    host.act(&a, UserAct::new(Action::of(&Act::Ping)));
    host.click(&a, "打开");
    host.click(&b, "打开");
    assert_eq!(
        host.plugin().take(),
        vec![
            Trace::Visible(a.clone(), false, plain(NARROW_LIGHT)),
            Trace::Visible(a.clone(), true, ViewFrame::default()),
            Trace::Act("ping".into(), Some(a.clone()), ViewFrame::default()),
            Trace::View(a.clone(), plain(DEFAULT)),
            Trace::Act("open".into(), Some(a.clone()), plain(DEFAULT)),
            Trace::View(b.clone(), plain(WIDE_DARK)),
            Trace::Act("open".into(), Some(b.clone()), plain(WIDE_DARK)),
        ],
    );

    host.render_with_frame(&a, plain(STRIP_LIGHT));
    host.show(&page);
    host.render_with_frame(&page, plain(STRIP_LIGHT));
    host.render_with_frame(&hidden_win, plain(STRIP_LIGHT));
    host.send(Inbound::Closed { surface: a.clone(), why: Closed::HandedBack });
    host.send(Inbound::Closed { surface: page.clone(), why: Closed::HandedBack });
    host.send(Inbound::Closed { surface: hidden_win.clone(), why: Closed::HandedBack });
    host.plugin().take();

    host.texts(&a);
    host.click(&a, "打开");
    host.render(&page);
    host.render(&hidden_win);
    assert_eq!(
        host.plugin().take(),
        vec![
            Trace::View(a.clone(), plain(STRIP_LIGHT)),
            Trace::View(a.clone(), plain(STRIP_LIGHT)),
            Trace::Act("open".into(), Some(a.clone()), plain(STRIP_LIGHT)),
            Trace::View(page, plain(DEFAULT)),
            Trace::View(hidden_win, plain(DEFAULT)),
        ],
    );

    host.send(Inbound::Closed { surface: a.clone(), why: Closed::Dismissed });
    host.plugin().take();
    host.render(&a);
    assert_eq!(host.plugin().take(), vec![Trace::View(a.clone(), plain(DEFAULT))]);

    let preview = |i: u32| Surface::new(Point::Window, format!("preview#{i}"));
    for i in 0..128 {
        host.render_with_frame(&preview(i), plain(STRIP_LIGHT));
    }
    host.click(&preview(0), "打开");
    host.send(Inbound::Rows { id: 900, surface: preview(1), list: "paged".into(), from: 0, to: 1 });
    host.render_with_frame(&preview(128), plain(NARROW_LIGHT));
    host.plugin().take();

    host.send(Inbound::Rows { id: 902, surface: preview(1), list: "paged".into(), from: 0, to: 1 });
    host.render(&preview(2));
    host.render(&preview(0));
    host.render(&preview(128));
    host.render(&preview(1));
    host.render(&b);
    assert_eq!(
        host.plugin().take(),
        vec![
            Trace::Rows(preview(1), ViewFrame::default()),
            Trace::View(preview(2), plain(STRIP_LIGHT)),
            Trace::View(preview(0), plain(STRIP_LIGHT)),
            Trace::View(preview(128), plain(NARROW_LIGHT)),
            Trace::View(preview(1), plain(DEFAULT)),
            Trace::View(b.clone(), plain(WIDE_DARK)),
        ],
    );

    host.send(Inbound::Start(Box::new(Start::new(901).with_protocol(99))));
    host.plugin().take();
    host.render(&b);
    assert_eq!(host.plugin().take(), vec![Trace::View(b.clone(), plain(WIDE_DARK))]);

    let saved = host.stop();
    host.plugin().take();
    host.render(&b);
    assert_eq!(host.plugin().take(), vec![Trace::View(b.clone(), plain(DEFAULT))]);
    let mut restarted = Fake::<Probe>::new().state(saved).start();
    restarted.render(&b);
    assert_eq!(restarted.plugin().take(), vec![Trace::View(b, plain(DEFAULT))]);
}

#[test]
fn legacy_calls_without_explicit_frames_keep_the_default_640_by_360_dark_frame() {
    let mut host = Fake::<Probe>::new().start();
    let main = Surface::page("main");
    let custom = Surface::new(Point::Window, "custom");

    host.render(&main);
    host.texts(&main);
    host.click(&main, "打开");
    host.rows(&main, "paged", 0, 2);
    host.drop_files(&main, "files", &["/virtual/legacy.txt"]);
    host.render_with_frame(&custom, plain(STRIP_LIGHT));
    host.render(&main);

    assert_eq!(
        host.plugin().take(),
        vec![
            Trace::View(main.clone(), plain(DEFAULT)),
            Trace::View(main.clone(), plain(DEFAULT)),
            Trace::View(main.clone(), plain(DEFAULT)),
            Trace::Act("open".into(), Some(main.clone()), plain(DEFAULT)),
            Trace::View(main.clone(), plain(DEFAULT)),
            Trace::Rows(main.clone(), plain(DEFAULT)),
            Trace::View(main.clone(), plain(DEFAULT)),
            Trace::Act("files:files:-:[\"/virtual/legacy.txt\"]".into(), Some(main.clone()), plain(DEFAULT)),
            Trace::View(custom, plain(STRIP_LIGHT)),
            Trace::View(main, plain(DEFAULT)),
        ],
    );
}
