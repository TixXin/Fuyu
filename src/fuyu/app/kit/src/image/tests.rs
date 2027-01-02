use std::cell::Cell;

use gpui::{AppContext as _, TestAppContext, VisualTestContext};

use super::{store::held_bytes, *};
use crate::testing::{Log, Seen as _, show};

fn plain(side: u32) -> Decoded {
    Decoded { width: 400, height: 200, frames: vec![Frame { width: side, height: side / 2, bgra: vec![255; (side * side / 2 * 4) as usize], delay: Duration::ZERO }] }
}

fn serve(cx: &mut TestAppContext, most: usize) -> Log<Wanted> {
    let log = Log::default();
    let given = log.clone();
    cx.update(|cx| {
        serve_pictures(
            Rc::new(move |wanted: Wanted, cx| {
                given.add(wanted.clone());
                cx.background_spawn(async move { if wanted.key == "gone" { Err(Trouble::Missing) } else { Ok(plain(wanted.longest.unwrap_or(400))) } })
            }),
            most,
            cx,
        );
    });
    log
}

fn rows<'a>(cx: &'a mut TestAppContext, first: &Rc<Cell<usize>>, count: usize) -> &'a mut VisualTestContext {
    let first = Rc::clone(first);
    show(cx, move |_, _| div().flex().flex_col().children((first.get()..first.get() + count).map(|at| Image::new(("row", at), Source::Key(format!("p{at}").into()), format!("图 {at}")).width(100.0))))
}

#[gpui::test]
fn a_picture_is_asked_for_once_and_small(cx: &mut TestAppContext) {
    let log = serve(cx, usize::MAX);
    let cx = show(cx, |_, _| div().child(Image::new("a", Source::Key("p".into()), "封面").width(100.0)).child(Image::new("b", Source::Key("p".into()), "又一张").width(90.0)));
    cx.redraw();
    let asked = log.take();
    assert_eq!(asked.len(), 1, "{asked:?}");
    let scale = cx.update(|window, _| window.scale_factor());
    assert!(asked[0].longest.is_some_and(|longest| longest as f32 >= 100.0 * scale && longest <= 512));
    cx.need(Role::Image, "封面");
}

#[gpui::test]
fn trouble_is_said(cx: &mut TestAppContext) {
    serve(cx, usize::MAX);
    let cx = show(cx, |_, _| Image::new("a", Source::Key("gone".into()), "封面").width(100.0));
    assert_eq!(cx.need(Role::Image, "封面").description(), Some("图片不在了"));
}

#[gpui::test]
fn pictures_nobody_shows_are_let_go(cx: &mut TestAppContext) {
    serve(cx, usize::MAX);
    let first = Rc::new(Cell::new(0));
    let cx = rows(cx, &first, 3);
    cx.redraw();
    let three = cx.update(|_, cx| held_bytes(cx));
    assert!(three > 0);
    first.set(3);
    cx.redraw();
    assert_eq!(cx.update(|_, cx| held_bytes(cx)), three * 2);
    cx.wait(21_000);
    assert_eq!(cx.update(|_, cx| held_bytes(cx)), three);
}

#[gpui::test]
fn the_cap_also_applies_while_the_pictures_are_in_view(cx: &mut TestAppContext) {
    serve(cx, 1);
    let first = Rc::new(Cell::new(0));
    let cx = rows(cx, &first, 2);
    cx.redraw();
    let two = cx.update(|_, cx| held_bytes(cx));
    assert_eq!(two, 0);
    first.set(2);
    cx.redraw();
    cx.redraw();
    assert_eq!(cx.update(|_, cx| held_bytes(cx)), two);
}

#[test]
fn a_moving_picture_goes_round_by_its_own_clock() {
    let frame = |delay: u64| gpui::ImageFrame::from_bgra(1, 1, vec![0; 4], Duration::from_millis(delay)).expect("one pixel");
    let image = RenderImage::from_frames([frame(50), frame(200), frame(0)]);
    let at = |passed: u64| frame_at(&image, Duration::from_millis(passed));
    assert_eq!(at(0), (0, Duration::from_millis(50)));
    assert_eq!(at(60), (1, Duration::from_millis(190)));
    assert_eq!(at(260), (2, Duration::from_millis(90)));
    assert_eq!(at(350), (0, Duration::from_millis(50)));
}

#[test]
fn sizes_go_up_in_steps_and_end_with_the_whole_picture() {
    let longest = |longest: f32| Wanted::within("p".into(), longest).longest;
    assert_eq!(longest(10.0), Some(64));
    assert_eq!(longest(65.0), Some(128));
    assert_eq!(longest(2048.0), Some(2048));
    assert_eq!(longest(2049.0), None);
}

#[gpui::test]
fn a_low_picture_leaves_no_gap_below(cx: &mut TestAppContext) {
    serve(cx, usize::MAX);
    let cx = show(cx, |_, _| div().w(gpui::px(380.0)).flex().flex_col().child(Image::new("a", Source::Key("p".into()), "图").fit(Fit::Contain).tallest(100.0)).child(Image::new("b", Source::Key("q".into()), "下一张").width(50.0)));
    cx.redraw();
    let (first, next) = (cx.need(Role::Image, "图").bounds().unwrap(), cx.need(Role::Image, "下一张").bounds().unwrap());
    assert!(((first.x1 - first.x0) / (first.y1 - first.y0) - 2.0).abs() < 0.05, "{first:?}");
    assert!((next.y0 - first.y1).abs() < 1.5, "{first:?} {next:?}");
}

#[test]
fn the_qr_has_a_quiet_border_and_scans_as_the_original_utf8() {
    let text = "浮屿 https://example.org/ask?x=1";
    let image = qr::render(text).unwrap();
    let side = image.width as usize;
    let pixels = &image.frames[0].bgra;
    assert_eq!(image.width, image.height);
    assert!(pixels[..side * 4 * 16].iter().all(|v| *v == 255));
    let mut reader = rqrr::PreparedImage::prepare_from_greyscale(side, side, |x, y| pixels[(y * side + x) * 4]);
    let codes = reader.detect_grids();
    assert_eq!(codes.len(), 1);
    assert_eq!(codes[0].decode().unwrap().1, text);
}

#[gpui::test]
fn a_url_uses_the_dedicated_loader_only_once_and_keeps_the_keyboard_action(cx: &mut TestAppContext) {
    let files = serve(cx, usize::MAX);
    let urls = Log::default();
    let clicks = Log::default();
    let (asked, sent) = (urls.clone(), clicks.clone());
    let cx = show(cx, move |_, _| {
        let (asked, sent) = (asked.clone(), sent.clone());
        Image::loaded("cover", "https://example.org/cover.png", "封面", Rc::new(move |wanted, _| {
            asked.add(wanted.key);
            Task::ready(Ok(plain(64)))
        })).width(60.0).on_press(move |_, _| sent.add(true))
    });
    cx.need(Role::Button, "封面");
    cx.keys("tab enter");
    assert_eq!(clicks.take(), [true]);
    assert_eq!(urls.take().len(), 1);
    assert!(files.take().is_empty());
}

#[gpui::test]
fn a_picture_that_failed_with_no_room_retries_once_space_frees_up(cx: &mut TestAppContext) {
    let one = plain(128).frames[0].bgra.len();
    cx.update(|cx| serve_pictures(Rc::new(|_, cx| cx.background_spawn(async { Ok(plain(128)) })), one, cx));
    let (show_first, show_second) = (Rc::new(Cell::new(true)), Rc::new(Cell::new(false)));
    let (first, second) = (Rc::clone(&show_first), Rc::clone(&show_second));
    let cx = show(cx, move |_, _| {
        div()
            .flex()
            .when(first.get(), |made| made.child(Image::new("a", Source::Key("p1".into()), "图一").width(100.0)))
            .when(second.get(), |made| made.child(Image::new("b", Source::Key("p2".into()), "图二").width(100.0)))
    });
    cx.redraw();
    show_second.set(true);
    cx.redraw();
    cx.redraw();
    assert_eq!(cx.need(Role::Image, "图二").description(), Some(Trouble::NoRoom.word().text(crate::Lang::Zh)));
    show_first.set(false);
    cx.redraw();
    cx.redraw();
    assert_eq!(cx.need(Role::Image, "图二").description(), None);
}
