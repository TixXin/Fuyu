use std::{cell::Cell, path::Path, rc::Rc, sync::Arc, thread, time::Duration};

use app_kit::{Spec, Theme, image_annotate::Picture as Painted, install};
use app_shell_native::{Pixels, Point as Native, Screen};
use app_shell_ui::{Eyes, PinSource};
use app_system_base::{
    Code, Result,
    flow::{Flow, Heard, PerPlugin, begin},
    place::Places,
    test_dir::TestDir,
    trace::silent,
};
use futures::{StreamExt, channel::oneshot};
use fuyu_api::Caller;
use fuyu_system_capture::{
    pin_window::{Annotate, Listed, PinEvent, PinWindows, Show, Shown, Update},
    screen::Point,
};
use gpui::{AppContext, TestAppContext};
use serde_json::json;

use super::{
    Answer, Order, Picture, Service,
    desk::{Desk, Held, hear},
    file, wire,
};

mod lifetime;

fn block_on<F: Future>(work: F) -> F::Output {
    tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("a runtime")
        .block_on(work)
}

fn drawn(path: &Path, width: u32, height: u32) {
    let picture = Painted::new(
        width,
        height,
        vec![120; width as usize * height as usize * 4],
    )
    .expect("a picture");
    file::write(path, &picture).expect("written");
}

fn wanted(id: &str, path: &str) -> Show {
    Show {
        id: id.to_owned(),
        path: path.to_owned(),
        name: "shot".to_owned(),
        at: None,
        zoom: 1.0,
        opacity: 1.0,
        folded: false,
        focus: false,
        menu: Vec::new(),
    }
}

struct Bench<'a> {
    desk: Held,
    heard: Heard,
    folder: TestDir,
    cursor: Rc<Cell<Native>>,
    cx: &'a mut TestAppContext,
    _listening: Flow,
}

fn bench<'a>(cx: &'a mut TestAppContext) -> Bench<'a> {
    cx.update(|cx| install(Theme::new(&Spec::default()), cx));
    let cursor = Rc::new(Cell::new(Native { x: 300, y: 300 }));
    let at = Rc::clone(&cursor);
    let area = Pixels::new(0, 0, 1920, 1080);
    let screens = vec![Screen {
        id: "one".to_owned(),
        area,
        work: area,
        scale: 2.0,
        primary: true,
        notch: None,
    }];
    let eyes = Eyes {
        cursor: Rc::new(move || Some(at.get())),
        screens: Rc::new(move || screens.clone()),
        points: false,
    };
    let sinks = PerPlugin::<PinEvent>::default();
    let heard = Heard::default();
    let mut listening = sinks.listen("a", heard.out());
    assert!(begin(&mut listening).is_pending());
    Bench {
        desk: Desk::held(sinks, eyes),
        heard,
        folder: TestDir::new("pins"),
        cursor,
        cx,
        _listening: listening,
    }
}

impl Bench<'_> {
    fn ask<T: 'static>(&mut self, order: impl FnOnce(Answer<T>) -> Order) -> Result<T> {
        let (answer, mut answered) = oneshot::channel();
        let order = order(answer);
        let desk = Rc::clone(&self.desk);
        self.cx.update(|cx| {
            cx.spawn(async move |cx| hear(&desk, order, cx).await)
                .detach()
        });
        self.cx.run_until_parked();
        answered.try_recv().expect("kept").expect("answered")
    }

    fn picture(&self, name: &str, width: u32, height: u32) -> Picture {
        let path = self.folder.join(name);
        drawn(&path, width, height);
        Picture {
            natural: file::measure(&path).expect("measured"),
            path,
        }
    }

    fn show(&mut self, plugin: &str, id: &str) -> Result<Shown> {
        let picture = self.picture("shot.png", 40, 30);
        let request = Show {
            at: Some(Point { x: 100, y: 100 }),
            ..wanted(id, "shot.png")
        };
        let plugin = plugin.to_owned();
        self.ask(|answer| Order::Show {
            plugin,
            request,
            picture,
            answer,
        })
    }

    fn list(&mut self, plugin: &str) -> Listed {
        let plugin = plugin.to_owned();
        self.ask(|answer| Order::List { plugin, answer })
            .expect("listed")
    }

    fn windows(&mut self) -> usize {
        self.cx.windows().len()
    }
}

#[gpui::test]
fn a_window_is_opened_changed_listed_and_closed(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    let shown = bench.show("a", "one").expect("shown");
    assert_eq!(
        (shown.at, shown.zoom, shown.scale),
        (Point { x: 100, y: 100 }, 1.0, 2.0)
    );
    assert_eq!(bench.windows(), 1);
    let picture = bench.picture("next.png", 80, 60);
    let request = Update {
        id: "one".to_owned(),
        zoom: Some(2.0),
        opacity: Some(0.5),
        ..Update::default()
    };
    let changed = bench
        .ask(|answer| Order::Update {
            plugin: "a".to_owned(),
            request,
            picture: Some(picture),
            answer,
        })
        .expect("changed");
    assert_eq!(
        (changed.at, changed.zoom, changed.opacity),
        (Point { x: 40, y: 55 }, 2.0, 0.5)
    );
    let again = bench.show("a", "one").expect("shown again");
    assert_eq!((again.at, again.zoom), (Point { x: 100, y: 100 }, 1.0));
    assert_eq!(bench.windows(), 1);
    assert_eq!(bench.list("a").pins, [again]);
    assert_eq!(bench.list("b"), Listed::default());
    let gone = bench.ask(|answer| Order::Update {
        plugin: "b".to_owned(),
        request: Update {
            id: "one".to_owned(),
            ..Update::default()
        },
        picture: None,
        answer,
    });
    assert_eq!(gone.map_err(|error| error.code), Err(Code::NotFound));
    assert!(
        bench
            .ask(|answer| Order::Close {
                plugin: "a".to_owned(),
                id: "one".to_owned(),
                answer
            })
            .expect("closed")
    );
    assert!(
        !bench
            .ask(|answer| Order::Close {
                plugin: "a".to_owned(),
                id: "one".to_owned(),
                answer
            })
            .expect("closed")
    );
    assert_eq!(bench.windows(), 0);
}

#[gpui::test]
fn each_plugin_has_at_most_twenty_and_loses_them_when_it_is_turned_off(cx: &mut TestAppContext) {
    let mut bench = bench(cx);
    for n in 0..20 {
        bench.show("a", &n.to_string()).expect("shown");
    }
    assert_eq!(
        bench.show("a", "more").map_err(|error| error.code),
        Err(Code::Busy)
    );
    bench.show("b", "theirs").expect("shown");
    bench
        .ask(|answer| Order::Hide {
            plugin: "a".to_owned(),
            hidden: true,
            answer,
        })
        .expect("hidden");
    assert!(bench.list("a").hidden);
    assert!(!bench.list("b").hidden);
    let desk = Rc::clone(&bench.desk);
    bench.cx.update(|cx| {
        cx.spawn(async move |cx| {
            hear(
                &desk,
                Order::Release {
                    plugin: "a".to_owned(),
                },
                cx,
            )
            .await
        })
        .detach()
    });
    bench.cx.run_until_parked();
    assert_eq!(bench.list("a"), Listed::default());
    assert_eq!(bench.windows(), 1);
}

#[gpui::test]
fn what_is_done_by_hand_reaches_the_plugin_and_marks_are_written_to_the_asked_file(
    cx: &mut TestAppContext,
) {
    let mut bench = bench(cx);
    bench.show("a", "one").expect("shown");
    let to = bench.folder.join("marked.png");
    let written = Annotate {
        id: "one".to_owned(),
        to: "pins/marked.png".to_owned(),
    };
    bench
        .ask(|answer| Order::Annotate {
            plugin: "a".to_owned(),
            id: written.id,
            to: to.clone(),
            written: written.to,
            answer,
        })
        .expect("began");
    let window = bench.cx.windows()[0];
    bench.cx.run_until_parked();
    bench
        .cx
        .update_window(window, |_, window, _| window.refresh())
        .expect("there");
    bench.cx.run_until_parked();
    bench.cx.simulate_keystrokes(window, "r");
    let mut there = gpui::VisualTestContext::from_window(window, bench.cx);
    let (from, until) = (
        gpui::point(gpui::px(12.0), gpui::px(12.0)),
        gpui::point(gpui::px(28.0), gpui::px(24.0)),
    );
    there.simulate_mouse_down(from, gpui::MouseButton::Left, gpui::Modifiers::default());
    there.simulate_mouse_move(until, gpui::MouseButton::Left, gpui::Modifiers::default());
    there.simulate_mouse_up(until, gpui::MouseButton::Left, gpui::Modifiers::default());
    bench.cx.run_until_parked();
    bench.cx.simulate_keystrokes(window, "enter");
    bench.cx.run_until_parked();
    assert_eq!(
        bench.heard.take(),
        [json!({ "annotated": { "id": "one", "path": "pins/marked.png" } })]
    );
    assert_eq!(file::measure(&to).expect("a picture"), (40, 30));
    bench.cursor.set(Native { x: 300, y: 300 });
    let desk = Rc::clone(&bench.desk);
    bench.cx.update(|cx| {
        cx.spawn(async move |cx| hear(&desk, Order::ScreensChanged, cx).await)
            .detach()
    });
    bench.cx.executor().advance_clock(Duration::from_secs(1));
    bench.cx.run_until_parked();
    assert_eq!(bench.heard.take(), Vec::<serde_json::Value>::new());
}

#[test]
fn a_picture_is_read_at_the_size_it_is_shown() {
    let folder = TestDir::new("pins-read");
    let path = folder.join("shot.png");
    drawn(&path, 40, 30);
    let source = file::FileSource(path);
    let small = source.decode(20, 15).expect("read");
    assert_eq!((small.width(), small.height()), (20, 15));
    assert!(
        file::FileSource(folder.join("none.png"))
            .decode(1, 1)
            .is_none()
    );
}

#[test]
fn a_path_is_the_plugins_own_and_a_missing_picture_is_not_found() {
    let folder = TestDir::new("pins-paths");
    let root = folder.path().to_owned();
    drawn(&root.join("a").join("pins").join("shot.png"), 4, 3);
    let (pins, mut inbox) = wire();
    let data = root.clone();
    let service = Arc::new(Service {
        pins,
        places: Places::new(Arc::new(move |plugin: &str| data.join(plugin)), silent()),
    });
    let caller = Caller::of(&"a".into());
    let missing = block_on(service.show(caller.clone(), wanted("x", "pins/none.png")));
    assert_eq!(
        missing.map_err(|failure| failure.code),
        Err("not-found".to_owned())
    );
    let asked = thread::spawn(move || block_on(service.show(caller, wanted("x", "pins/shot.png"))));
    let Some(Order::Show {
        plugin,
        picture,
        answer,
        ..
    }) = block_on(inbox.orders.next())
    else {
        panic!("no order")
    };
    assert_eq!((plugin.as_str(), picture.natural), ("a", (4, 3)));
    assert!(picture.path.ends_with("shot.png"));
    drop(answer);
    assert!(asked.join().expect("returned").is_err());
}
