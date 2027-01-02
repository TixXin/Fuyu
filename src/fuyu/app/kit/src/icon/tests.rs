use std::{cell::RefCell, time::Duration};

use gpui::{ParentElement, Task, TestAppContext};

use super::*;
use crate::{
    image::{Decoded, Frame, Trouble, serve_pictures},
    testing::{Log, Seen as _, show},
};

#[test]
fn every_file_type_has_an_icon_that_is_there() {
    for ending in ["png", ".MP4", "flac", "zip", "csv", "pptx", "rs", "toml", "md", "exe", "", "strange"] {
        assert!(has_icon(file_icon(ending)), "{ending}");
    }
    assert!(has_icon(UNKNOWN) && has_icon("loader-circle"));
    assert_eq!(file_icon(".PNG"), "file-image");
}

#[gpui::test]
fn only_a_named_icon_is_read_out(cx: &mut TestAppContext) {
    let cx = show(cx, |_, _| div().child(Icon::new("timer").name("计时")).child(Icon::new("not-an-icon")));
    let pictures: Vec<_> = cx.nodes().into_iter().filter(|node| node.role() == Role::Image).collect();
    assert_eq!(pictures.len(), 1);
    assert_eq!(pictures[0].label(), Some("计时"));
}

fn serve(cx: &mut TestAppContext, answer: impl Fn(&str) -> Option<Result<Decoded, Trouble>> + 'static) -> Log<Wanted> {
    let log = Log::default();
    let given = log.clone();
    let load = move |wanted: Wanted, cx: &mut App| {
        given.add(wanted.clone());
        match answer(&wanted.key) {
            Some(answer) => Task::ready(answer),
            None => cx.background_executor().spawn(std::future::pending()),
        }
    };
    cx.update(|cx| serve_pictures(Rc::new(load), usize::MAX, cx));
    log
}

fn moving() -> Decoded {
    let frame = Frame { width: 2, height: 2, bgra: vec![255; 16], delay: Duration::from_millis(50) };
    Decoded { width: 2, height: 2, frames: vec![frame.clone(), frame] }
}

#[gpui::test]
fn a_picture_is_fetched_small_once_and_then_stands_still(cx: &mut TestAppContext) {
    let log = serve(cx, |_| Some(Ok(moving())));
    let draws = Rc::new(RefCell::new(0));
    let count = Rc::clone(&draws);
    let cx = show(cx, move |_, _| {
        *count.borrow_mut() += 1;
        div().child(Icon::new(IconSource::Key("p".into())).name("封面")).child(Icon::new(IconSource::Key("p".into())))
    });
    cx.redraw();
    let asked = log.take();
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert_eq!(asked[0].longest, Some(64));
    cx.need(Role::Image, "封面");
    let settled = *draws.borrow();
    cx.wait(1_000);
    assert_eq!(*draws.borrow(), settled, "the frames of a moving picture are not played");
}

#[gpui::test]
fn a_picture_that_is_coming_or_lost_keeps_its_place_and_its_name(cx: &mut TestAppContext) {
    let log = serve(cx, |key| (key == "lost").then_some(Err(Trouble::Missing)));
    let icon = |name: &'static str, icon: Icon| div().id(name).child(icon.name(name));
    let key = |key: &'static str| Icon::new(IconSource::Key(key.into()));
    let cx = show(cx, move |_, _| div().flex().child(icon("lost", key("lost"))).child(icon("coming", key("coming"))).child(icon("plain", Icon::new("timer"))));
    cx.redraw();
    assert_eq!(log.take().len(), 2);
    let sizes = ["lost", "coming", "plain"].map(|name| {
        let bounds = cx.need(Role::Image, name).bounds().expect("a place");
        (bounds.x1 - bounds.x0, bounds.y1 - bounds.y0)
    });
    assert!(sizes[0].0 > 0.0 && sizes[0] == sizes[1] && sizes[1] == sizes[2], "{sizes:?}");
}

#[test]
fn a_key_is_told_apart_and_not_written_out() {
    let key = |key: &'static str| IconSource::Key(key.into());
    assert!(key("a") == key("a") && key("a") != key("b") && key("a") != IconSource::Name("a".into()));
    assert_eq!(format!("{:?}", key("C:/Users/me/a.png")), "Key");
}

#[gpui::test]
fn a_spinning_icon_stands_still_in_a_still_preview(cx: &mut TestAppContext) {
    let draws = std::rc::Rc::new(std::cell::Cell::new(0_usize));
    let count = std::rc::Rc::clone(&draws);
    let cx = show(cx, move |_, cx| {
        count.set(count.get() + 1);
        crate::theme::scope(Theme::of(cx), Icon::new("loader-circle").spin(true).name("加载")).still()
    });
    cx.redraw();
    let settled = draws.get();
    cx.wait(500);
    assert_eq!(draws.get(), settled);
}
