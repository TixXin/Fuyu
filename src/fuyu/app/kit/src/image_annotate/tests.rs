use std::{collections::BTreeSet, rc::Rc, time::Duration};

use gpui::{AppContext, Entity, Modifiers, MouseButton, Role, TestAppContext, VisualTestContext, point, px};

use super::{cells::cell_size, *};
use crate::{testing::{Log, Seen, show}, words::Lang};

struct Blocks;

impl Letters for Blocks {
    fn mask(&self, text: &str, size: f32) -> Option<Mask> {
        let wide = (size * 0.6).round() as u32;
        let width = wide * text.chars().count() as u32 + 4;
        let height = (size * 1.2).round() as u32 + 2;
        let cover = (0..width * height).map(|at| if (2..width - 2).contains(&(at % width)) && (2..height - 2).contains(&(at / width)) { 255 } else { 0 }).collect();
        Some(Mask { width, height, cover })
    }
}

const DIGITS: [[u8; 7]; 4] = [
    [0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
    [0b01110, 0b10001, 0b00001, 0b00010, 0b00100, 0b01000, 0b11111],
    [0b11111, 0b00010, 0b00100, 0b00010, 0b00001, 0b10001, 0b01110],
    [0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110],
];

fn paper(width: u32, height: u32) -> Vec<u8> {
    vec![255; (width * height * 4) as usize]
}

fn writing(dot: u32) -> Picture {
    let (width, height) = (dot * 26, dot * 9);
    let mut rgba = paper(width, height);
    for y in 0..height {
        for x in 0..width {
            let (column, row) = (x / dot, y / dot);
            if column >= 1 && (1..=7).contains(&row) && (column - 1) % 6 < 5 && (column - 1) / 6 < 4 {
                let digit = &DIGITS[((column - 1) / 6) as usize];
                if digit[(row - 1) as usize] >> (4 - (column - 1) % 6) & 1 == 1 {
                    rgba[((y * width + x) * 4) as usize..][..3].copy_from_slice(&[0, 0, 0]);
                }
            }
        }
    }
    Picture::new(width, height, rgba).expect("a picture")
}

fn stripes(width: u32, height: u32) -> Picture {
    let rgba = (0..height).flat_map(|y| (0..width).flat_map(move |x| [(x * 7 % 256) as u8, (y * 11 % 256) as u8, ((x + y) % 2 * 255) as u8, 255])).collect();
    Picture::new(width, height, rgba).expect("a picture")
}

fn drawn(picture: &Picture, marks: &[Mark]) -> Picture {
    compose(picture, marks, picture.whole(), picture.whole(), &Blocks).expect("composed")
}

fn mark(tool: Tool, level: Level, from: (f32, f32), to: (f32, f32)) -> Mark {
    let style = Style { level, fill: Fill::Soft, ..Style::default() };
    let mut mark = Mark::start(tool, Dot::new(from.0, from.1), style, 1.0, &[]).expect("a mark");
    mark.extend(Dot::new(to.0, to.1), false);
    mark
}

fn pixel(picture: &Picture, x: u32, y: u32) -> [u8; 4] {
    let rgba = picture.rgba();
    let at = ((y * picture.width() + x) * 4) as usize;
    [rgba[at], rgba[at + 1], rgba[at + 2], rgba[at + 3]]
}

fn boundaries(picture: &Picture, across: bool) -> Vec<u32> {
    let mut found = BTreeSet::new();
    for y in 0..picture.height() {
        for x in 0..picture.width() {
            let before = if across { x.checked_sub(1).map(|x| pixel(picture, x, y)) } else { y.checked_sub(1).map(|y| pixel(picture, x, y)) };
            if before.is_some_and(|before| before != pixel(picture, x, y)) {
                found.insert(if across { x } else { y });
            }
        }
    }
    found.into_iter().collect()
}

#[test]
fn large_writing_is_broken_into_blocks_half_its_height_at_every_size() {
    let picture = writing(12);
    let area = picture.whole();
    for level in Level::ALL {
        let mosaic = mark(Tool::Mosaic, level, (0.0, 0.0), (area.width as f32, area.height as f32));
        assert_eq!(cell_size(&picture, area, mosaic.size), 42, "{level:?}");
        let hidden = drawn(&picture, &[mosaic]);
        for (across, length) in [(true, area.width), (false, area.height)] {
            let mut edges = vec![0];
            edges.extend(boundaries(&hidden, across));
            edges.push(length);
            assert!(edges.windows(2).all(|pair| pair[1] - pair[0] >= 21), "{level:?} {edges:?}");
        }
        assert_eq!(boundaries(&hidden, false), [42, 84], "{level:?}");
    }
}

#[test]
fn a_blur_over_large_writing_leaves_only_slow_shades() {
    let picture = writing(12);
    let blur = mark(Tool::Blur, Level::Thin, (0.0, 0.0), (312.0, 108.0));
    let hidden = drawn(&picture, &[blur]);
    for y in 1..hidden.height() {
        for x in 1..hidden.width() {
            let (here, left, up) = (pixel(&hidden, x, y), pixel(&hidden, x - 1, y), pixel(&hidden, x, y - 1));
            assert!(here[0].abs_diff(left[0]) <= 8 && here[0].abs_diff(up[0]) <= 8, "{x},{y}");
        }
    }
}

#[test]
fn small_writing_and_plain_pictures_keep_the_chosen_size() {
    let small = writing(2);
    assert_eq!(cell_size(&small, small.whole(), 2.0), 7);
    assert_eq!(cell_size(&small, small.whole(), 8.0), 24);
    let plain = Picture::new(64, 64, paper(64, 64)).unwrap();
    assert_eq!(cell_size(&plain, plain.whole(), 2.0), 6);
}

#[test]
fn a_redaction_paints_solid_black_and_keeps_nothing_of_what_it_covers() {
    let picture = writing(12);
    let redaction = Mark::redaction(Span { x: 12.0, y: 12.0, width: 200.0, height: 60.0 });
    let hidden = drawn(&picture, &[redaction]);
    for y in 12..72 {
        for x in 12..212 {
            assert_eq!(pixel(&hidden, x, y)[..3], [0, 0, 0], "{x},{y}");
        }
    }
    assert_eq!(pixel(&hidden, 11, 11), pixel(&picture, 11, 11));
    assert_eq!(pixel(&hidden, 212, 72), pixel(&picture, 212, 72));
}

#[test]
fn nothing_drawn_over_a_redaction_brings_back_what_it_covers() {
    let picture = writing(12);
    let (width, height) = (picture.width(), picture.height());
    let mut blank = picture.rgba().to_vec();
    for y in 12..72 {
        for x in 12..212 {
            blank[((y * width + x) * 4) as usize..][..3].copy_from_slice(&[255, 255, 255]);
        }
    }
    let blank = Picture::new(width, height, blank).unwrap();
    assert_ne!(picture.rgba(), blank.rgba());
    let redaction = Mark::redaction(Span { x: 12.0, y: 12.0, width: 200.0, height: 60.0 });
    for tool in [Tool::Magnify, Tool::Blur, Tool::Mosaic] {
        let marks = [redaction.clone(), mark(tool, Level::Medium, (20.0, 20.0), (180.0, 90.0))];
        assert_eq!(drawn(&picture, &marks).rgba(), drawn(&blank, &marks).rgba(), "{tool:?}");
    }
}

#[test]
fn a_cell_is_the_average_of_every_point_in_it() {
    let mut rgba = paper(12, 6);
    for x in 0..12u32 {
        if x % 2 == 0 {
            for y in 0..6u32 {
                rgba[((y * 12 + x) * 4) as usize..][..3].copy_from_slice(&[0, 0, 0]);
            }
        }
    }
    let picture = Picture::new(12, 6, rgba).unwrap();
    let hidden = drawn(&picture, &[mark(Tool::Mosaic, Level::Thin, (0.0, 0.0), (12.0, 6.0))]);
    assert!((0..6).all(|y| (0..12).all(|x| pixel(&hidden, x, y) == [128, 128, 128, 255])));
}

fn every_kind() -> Vec<Mark> {
    let mut marks = vec![
        mark(Tool::Rect, Level::Medium, (4.0, 4.0), (60.0, 40.0)),
        mark(Tool::Ellipse, Level::Thin, (30.0, 20.0), (90.0, 70.0)),
        mark(Tool::Line, Level::Thick, (3.0, 80.0), (110.0, 9.0)),
        mark(Tool::Arrow, Level::Medium, (10.0, 10.0), (100.0, 60.0)),
        mark(Tool::Pen, Level::Medium, (5.0, 60.0), (40.0, 75.0)),
        mark(Tool::Highlighter, Level::Medium, (20.0, 50.0), (100.0, 52.0)),
        mark(Tool::Mosaic, Level::Medium, (70.0, 10.0), (115.0, 45.0)),
        mark(Tool::Blur, Level::Medium, (8.0, 40.0), (50.0, 85.0)),
        mark(Tool::Spotlight, Level::Medium, (20.0, 15.0), (100.0, 75.0)),
        mark(Tool::Magnify, Level::Medium, (50.0, 40.0), (108.0, 82.0)),
        Mark::text(Dot::new(12.0, 12.0), "ab\ncd", Style { boxed: true, ..Style::default() }, 1.0),
    ];
    let number = Mark::start(Tool::Number, Dot::new(95.0, 25.0), Style::default(), 1.0, &marks).unwrap();
    marks.push(number);
    marks
}

#[test]
fn a_part_drawn_alone_is_the_same_as_that_part_of_the_whole() {
    let picture = stripes(120, 90);
    let marks = every_kind();
    let limit = Cut { x: 2, y: 3, width: 112, height: 80 };
    let whole = compose(&picture, &marks, limit, picture.whole(), &Blocks).unwrap();
    for area in [Cut { x: 0, y: 0, width: 50, height: 40 }, Cut { x: 33, y: 21, width: 64, height: 48 }, Cut { x: 71, y: 49, width: 49, height: 41 }] {
        let part = compose(&picture, &marks, limit, area, &Blocks).unwrap();
        for y in 0..area.height {
            for x in 0..area.width {
                let (here, there) = (pixel(&part, x, y), pixel(&whole, x + area.x as u32, y + area.y as u32));
                assert!(here.iter().zip(there).all(|(a, b)| a.abs_diff(b) <= 2), "{area:?} {x},{y}: {here:?} {there:?}");
            }
        }
    }
    assert_eq!(pixel(&whole, 0, 0), pixel(&picture, 0, 0));
    assert_eq!(pixel(&whole, 118, 88), pixel(&picture, 118, 88));
    assert_ne!(pixel(&whole, 110, 5), pixel(&picture, 110, 5));
}

#[test]
fn pictures_that_cannot_be_are_refused_and_see_through_ones_come_back_as_they_were() {
    assert!(Picture::new(0, 4, Vec::new()).is_none());
    assert!(Picture::new(2, 2, vec![0; 3]).is_none());
    let picture = Picture::new(2, 1, vec![200, 100, 40, 255, 250, 10, 0, 128]).unwrap();
    assert_eq!(drawn(&picture, &[]).rgba()[..4], [200, 100, 40, 255]);
    assert!(drawn(&picture, &[]).rgba()[4].abs_diff(250) <= 2);
    assert_eq!(picture.color_at(0, 0), Some(0xc86428));
    assert_eq!(picture.color_at(2, 0), None);
}

#[test]
fn marks_can_be_hit_reshaped_and_restyled() {
    let rect = mark(Tool::Rect, Level::Medium, (10.0, 10.0), (60.0, 40.0));
    let mut hollow = rect.clone();
    hollow.restyled(Change::default(), 1.0);
    if let Kind::Rect { fill, .. } = &mut hollow.kind {
        *fill = Fill::None;
    }
    assert!(rect.hit(Dot::new(30.0, 25.0), 4.0));
    assert!(!hollow.hit(Dot::new(30.0, 25.0), 4.0));
    assert!(hollow.hit(Dot::new(10.0, 25.0), 4.0));
    assert_eq!(rect.dragged(Handle::SouthEast, Dot::new(80.0, 90.0)).bounds(), Span { x: 6.0, y: 6.0, width: 78.0, height: 88.0 });
    assert_eq!(rect.moved(5.0, -2.0).bounds().x, rect.bounds().x + 5.0);
    assert_eq!(rect.restyled(Change { level: Some(Level::Thick), ..Change::default() }, 2.0).size, 16.0);
    assert_eq!(rect.level(1.0), Some(Level::Medium));
    let highlighter = mark(Tool::Highlighter, Level::Thin, (0.0, 0.0), (20.0, 0.0));
    assert_eq!(highlighter.size, 8.0);
    assert_eq!(mark_at(&[rect.clone(), highlighter], Dot::new(10.0, 1.0), 4.0), Some(1));
    let mut line = mark(Tool::Line, Level::Thin, (0.0, 0.0), (10.0, 0.0));
    line.extend(Dot::new(50.0, 4.0), true);
    assert_eq!(line.handles()[1].1, Dot::new(50.0, 0.0));
    let blur = mark(Tool::Blur, Level::Thin, (0.0, 0.0), (9.0, 9.0));
    assert_eq!(blur.restyled(Change { color: Some(1), ..Change::default() }, 1.0).color, blur.color);
}

fn drag(editor: &mut Editor, from: (f32, f32), to: (f32, f32)) -> bool {
    editor.down(Dot::new(from.0, from.1));
    editor.moved(Dot::new(to.0, to.1), false);
    editor.up()
}

#[test]
fn drawing_choosing_undoing_and_numbers() {
    let mut editor = Editor::new(&[Tool::Number, Tool::Rect, Tool::Text], Style::default(), Vec::new(), 1.0);
    assert_eq!(editor.tools(), [Tool::Rect, Tool::Text, Tool::Number]);
    editor.choose(Tool::Arrow);
    assert_eq!(editor.tool(), None);
    editor.choose(Tool::Rect);
    assert!(!drag(&mut editor, (1.0, 1.0), (2.0, 2.0)));
    assert!(drag(&mut editor, (1.0, 1.0), (40.0, 30.0)));
    editor.choose(Tool::Number);
    assert_eq!(editor.down(Dot::new(50.0, 50.0)), Down::Changed);
    assert_eq!(editor.down(Dot::new(70.0, 50.0)), Down::Changed);
    assert!(matches!(editor.marks()[2].kind, Kind::Number { value: 2, .. }));
    assert!(editor.undo() && editor.undo());
    assert_eq!(editor.marks().len(), 1);
    assert!(editor.redo());
    editor.choose(Tool::Number);
    assert_eq!(editor.tool(), None);
}

#[test]
fn a_picked_mark_moves_resizes_changes_colour_and_goes() {
    let mut editor = Editor::new(&[], Style::default(), Vec::new(), 1.0);
    editor.choose(Tool::Rect);
    drag(&mut editor, (10.0, 10.0), (50.0, 40.0));
    editor.choose(Tool::Rect);
    assert!(drag(&mut editor, (10.0, 20.0), (20.0, 20.0)));
    assert_eq!(editor.picked().unwrap().handles()[0].1, Dot::new(20.0, 10.0));
    assert!(drag(&mut editor, (60.0, 40.0), (90.0, 70.0)));
    assert_eq!(editor.picked().unwrap().handles()[2].1, Dot::new(90.0, 70.0));
    assert!(!drag(&mut editor, (20.0, 10.0), (20.0, 10.0)));
    assert!(editor.restyle(Change { color: Some(0x0A84FF), ..Change::default() }));
    assert_eq!(editor.marks()[0].color, 0x0A84FF);
    assert!(editor.delete());
    assert!(editor.marks().is_empty() && editor.picked().is_none());
    assert_eq!(editor.down(Dot::new(5.0, 5.0)), Down::Nothing);
}

#[test]
fn writing_adds_changes_and_empties_text_and_a_redaction_goes_on_a_click() {
    let mut editor = Editor::new(&[], Style::default(), Vec::new(), 1.0);
    editor.choose(Tool::Text);
    let Down::Typing(typing) = editor.down(Dot::new(5.0, 5.0)) else { panic!("no writing") };
    assert!(!editor.typed(&typing, "  "));
    assert!(editor.typed(&typing, "你好 \n"));
    let again = editor.edit_at(Dot::new(8.0, 8.0)).unwrap();
    assert_eq!(again.text, "你好");
    assert!(!editor.typed(&again, "你好"));
    assert!(editor.typed(&again, "再见"));
    assert!(editor.typed(&editor.edit_at(Dot::new(8.0, 8.0)).unwrap(), ""));
    assert!(editor.marks().is_empty());
    editor.add(vec![Mark::redaction(Span { x: 100.0, y: 100.0, width: 60.0, height: 20.0 })]);
    editor.choose(Tool::Text);
    assert_eq!(editor.down(Dot::new(120.0, 110.0)), Down::Changed);
    assert!(editor.marks().is_empty());
}

#[test]
fn escape_steps_back_and_asks_before_unsaved_marks_are_lost() {
    let at = Duration::from_millis;
    let mut editor = Editor::new(&[], Style::default(), Vec::new(), 1.0);
    assert_eq!(editor.escape(at(0), false), Escape::Leave);
    editor.choose(Tool::Rect);
    drag(&mut editor, (1.0, 1.0), (40.0, 30.0));
    assert_eq!(editor.escape(at(10), false), Escape::Dropped);
    assert_eq!(editor.escape(at(1000), false), Escape::Ask);
    assert_eq!(editor.escape(at(1050), false), Escape::Ignored);
    assert_eq!(editor.escape(at(1500), true), Escape::Ignored);
    assert_eq!(editor.escape(at(2000), false), Escape::Leave);
    assert_eq!(editor.escape(at(9000), false), Escape::Ask);
    editor.forget_asking(at(13_000));
    assert!(!editor.asking());
    editor.undo();
    assert_eq!(editor.escape(at(14_000), false), Escape::Leave);
}

type Held = Log<Entity<ImageAnnotate>>;

fn annotate(cx: &mut TestAppContext) -> (Entity<ImageAnnotate>, Log<Annotated>, &mut VisualTestContext) {
    let (held, told): (Held, Log<Annotated>) = (Log::default(), Log::default());
    let (keep, hear) = (held.clone(), told.clone());
    let cx = show(cx, move |window, cx| {
        let (keep, hear) = (keep.clone(), hear.clone());
        let state = window.use_keyed_state("annotate", cx, |window, cx| {
            let made = cx.new(|cx| {
                let picture = Picture::new(200, 100, paper(200, 100)).expect("a picture");
                let setup = Setup { extra: vec![Extra::new("copy", "copy", "复制")], scale: 1.0, letters: Some(Rc::new(Blocks)), ..Setup::default() };
                ImageAnnotate::new(picture, setup, window, cx)
            });
            cx.subscribe(&made, move |_, _, event: &Annotated, _| hear.add(event.clone())).detach();
            keep.add(made.clone());
            made
        });
        state.read(cx).clone()
    });
    cx.run_until_parked();
    let made = held.take().remove(0);
    (made, told, cx)
}

#[gpui::test]
async fn a_mark_is_drawn_with_the_mouse_and_taken_back_with_keys(cx: &mut TestAppContext) {
    let (view, told, cx) = annotate(cx);
    cx.press(Role::Button, "矩形 (R)");
    let shown = cx.need(Role::Image, "正在标注的图片").bounds().unwrap();
    let scale = cx.update(|window, _| f64::from(window.scale_factor()));
    let middle = point(px(((shown.x0 + shown.x1) / 2.0 / scale) as f32), px(((shown.y0 + shown.y1) / 2.0 / scale) as f32));
    cx.simulate_mouse_down(middle, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    let further = point(middle.x + px(30.0), middle.y + px(20.0));
    cx.simulate_mouse_move(further, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(further, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    assert_eq!(cx.update(|_, cx| view.read(cx).marks().len()), 1);
    assert_eq!(told.take(), [Annotated::Changed]);
    assert!(cx.update(|_, cx| view.read(cx).export(cx)).await.is_some());
    cx.keys("ctrl-z");
    assert_eq!(cx.update(|_, cx| view.read(cx).marks().len()), 0);
    cx.keys("ctrl-y escape escape");
    assert_eq!(cx.update(|_, cx| view.read(cx).marks().len()), 1);
    assert_eq!(told.take(), [Annotated::Changed, Annotated::Changed]);
    cx.wait(200);
    cx.keys("escape");
    assert_eq!(told.take(), [Annotated::Left]);
    cx.press(Role::Button, "复制");
    cx.keys("enter");
    assert_eq!(told.take(), [Annotated::Button("copy".into()), Annotated::Done]);
}

#[gpui::test]
fn text_takes_more_than_one_line_and_can_be_changed_later(cx: &mut TestAppContext) {
    let (view, told, cx) = annotate(cx);
    cx.press(Role::Button, "文字 (I)");
    let shown = cx.need(Role::Image, "正在标注的图片").bounds().unwrap();
    let scale = cx.update(|window, _| f64::from(window.scale_factor()));
    let middle = point(px(((shown.x0 + shown.x1) / 2.0 / scale) as f32), px(((shown.y0 + shown.y1) / 2.0 / scale) as f32));
    cx.simulate_mouse_down(middle, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(middle, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    cx.simulate_input("ab");
    cx.keys("shift-enter");
    cx.simulate_input("cd");
    cx.keys("enter");
    let written = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| match view.read(cx).marks() {
            [Mark { kind: Kind::Text { text, .. }, .. }] => text.clone(),
            marks => panic!("{marks:?}"),
        })
    };
    assert_eq!(written(cx), "ab\ncd");
    assert_eq!(told.take(), [Annotated::Changed]);
}

#[test]
fn the_system_letters_make_masks_for_chinese_and_latin() {
    let letters = system_letters("Segoe UI");
    for text in ["中文标注", "Abc 123"] {
        let mask = letters.mask(text, 32.0).expect("a mask");
        assert_eq!(mask.cover.len(), (mask.width * mask.height) as usize);
        let (left, top, right, bottom) = mask.inked().expect("some ink");
        assert!(right - left > 40 && bottom - top > 14, "{text}: {left},{top},{right},{bottom}");
    }
}

#[cfg(target_os = "macos")]
fn written_in(family: &str, text: &str) -> Mask {
    system_letters(family).mask(text, 32.0).expect("a mask")
}

#[cfg(target_os = "macos")]
#[test]
fn on_a_mac_the_chosen_family_writes_the_letters() {
    let english = "Hello wide World";
    assert_ne!(written_in("Menlo", english).width, written_in("", english).width);
}

#[cfg(target_os = "macos")]
#[test]
fn on_a_mac_a_family_that_is_not_there_writes_like_the_usual_one() {
    for text in ["Hello wide World", "中文标注", "Abc 中文"] {
        assert_eq!(written_in("No Such Family 4711", text), written_in("", text), "{text}");
        assert_eq!(written_in(".SystemUIFont", text), written_in("", text), "{text}");
    }
}

#[cfg(target_os = "macos")]
#[test]
fn on_a_mac_chinese_still_has_ink_under_a_latin_family() {
    let (left, top, right, bottom) = written_in("Menlo", "中文标注").inked().expect("some ink");
    assert!(right - left > 100 && bottom - top > 20, "{left},{top},{right},{bottom}");
    let ink = |family: &str| written_in(family, "中文标注").cover.iter().map(|cover| u64::from(*cover)).sum::<u64>();
    assert!(ink("Menlo").abs_diff(ink("")) * 20 < ink(""), "{} {}", ink("Menlo"), ink(""));
    let mixed = written_in("Menlo", "Ab中文");
    let half = mixed.width / 2;
    for side in [0..half, half..mixed.width] {
        assert!(mixed.cover.iter().enumerate().any(|(at, cover)| *cover > 16 && side.contains(&(at as u32 % mixed.width))), "{side:?}");
    }
}

#[gpui::test]
fn the_keys_written_on_undo_and_redo_are_the_ones_that_work(cx: &mut TestAppContext) {
    let (view, _, cx) = annotate(cx);
    let marks = |cx: &mut VisualTestContext| cx.update(|_, cx| view.read(cx).marks().len());
    cx.press(Role::Button, "矩形 (R)");
    let shown = cx.need(Role::Image, "正在标注的图片").bounds().unwrap();
    let scale = cx.update(|window, _| f64::from(window.scale_factor()));
    let at = |by: f32| point(px(((shown.x0 + shown.x1) / 2.0 / scale) as f32 + by), px(((shown.y0 + shown.y1) / 2.0 / scale) as f32 + by));
    cx.simulate_mouse_down(at(0.0), MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(at(20.0), MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(at(20.0), MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    assert_eq!(marks(cx), 1);
    let (undo, redo) = if cfg!(target_os = "macos") { ("⌘Z", "⇧⌘Z") } else { ("Ctrl+Z", "Ctrl+Y") };
    for (name, keys, left) in [(super::words::undo(Lang::Zh), undo, 0), (super::words::redo(Lang::Zh), redo, 1)] {
        assert!(name.ends_with(&format!(" ({keys})")), "{name}");
        let keystroke = crate::shortcut::read(keys).expect("keys");
        cx.simulate_event(gpui::KeyDownEvent { keystroke, is_held: false, prefer_character_input: false });
        cx.run_until_parked();
        assert_eq!(marks(cx), left, "{keys}");
    }
    assert_eq!(super::keys::both(), if cfg!(target_os = "macos") { "⌘Z / ⇧⌘Z" } else { "Ctrl+Z / Y" });
}

#[test]
fn every_way_to_step_back_and_forth_still_works_and_plain_letters_do_not() {
    let step = |keys: &'static str| super::keys::step(&gpui::Keystroke::parse(keys).expect("keys"));
    for keys in ["ctrl-z", "cmd-z"] {
        assert_eq!(step(keys), Some(Act::Undo), "{keys}");
    }
    for keys in ["ctrl-shift-z", "ctrl-y", "ctrl-shift-y", "cmd-shift-z", "cmd-y", "cmd-shift-y"] {
        assert_eq!(step(keys), Some(Act::Redo), "{keys}");
    }
    assert_eq!([step("ctrl-x"), step("cmd-x")], [None, None]);
    assert_eq!([step("z"), step("shift-z"), step("y")], [None, None, None]);
}

#[test]
fn a_key_a_plugin_gives_its_button_is_written_the_way_it_is_pressed() {
    let written = super::keys::of_button;
    assert_eq!(written("t"), "T");
    assert_eq!(written("ctrl-s"), if cfg!(target_os = "macos") { "⌘S" } else { "Ctrl+S" });
    assert_eq!(written("escape"), "Esc");
}

struct Lent(Vec<u8>);

impl std::ops::Deref for Lent {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        &self.0
    }
}

impl std::ops::DerefMut for Lent {
    fn deref_mut(&mut self) -> &mut [u8] {
        &mut self.0
    }
}

thread_local! {
    static LENT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn lend(width: u32, height: u32) -> Lent {
    LENT.set(LENT.get() + 1);
    Lent(vec![0; (width * height * 4) as usize])
}

#[test]
fn everything_made_from_a_picture_is_kept_in_the_memory_the_picture_came_in() {
    let plain = stripes(40, 30);
    let lent = Picture::kept_in(40, 30, Lent(plain.rgba()), lend).unwrap();
    assert_eq!(lent, plain);
    let part = Cut { x: 3, y: 4, width: 20, height: 10 };
    let made = |marks: &[Mark]| {
        LENT.set(0);
        let from_lent = compose(&lent, marks, lent.whole(), part, &Blocks).unwrap();
        let used = LENT.get();
        assert_eq!(from_lent, compose(&plain, marks, plain.whole(), part, &Blocks).unwrap());
        assert_eq!((from_lent.width(), from_lent.height()), (20, 10));
        used
    };
    let line = mark(Tool::Line, Level::Thin, (5.0, 5.0), (20.0, 12.0));
    let blur = mark(Tool::Blur, Level::Thin, (0.0, 0.0), (30.0, 20.0));
    let redaction = Mark::redaction(Span { x: 2.0, y: 2.0, width: 9.0, height: 9.0 });
    assert_eq!(made(&[]), 1);
    assert_eq!(made(&[line]), 2);
    assert_eq!(made(&[redaction, blur]), 3);
}

#[test]
fn a_picture_handed_on_is_not_copied() {
    let picture = stripes(16, 16);
    assert_eq!(picture.clone().pixels.as_ptr(), picture.pixels.as_ptr());
}

#[test]
fn a_picture_with_see_through_dots_comes_out_the_same_in_any_memory() {
    let rgba = vec![200, 100, 40, 255, 90, 60, 30, 128, 7, 8, 9, 0, 255, 255, 255, 1];
    let picture = Picture::new(2, 2, rgba).unwrap();
    assert_eq!(*picture.rgba_in(lend), picture.rgba()[..]);
}

#[gpui::test]
fn enter_on_a_button_presses_it_and_does_not_finish(cx: &mut TestAppContext) {
    let (_, told, cx) = annotate(cx);
    cx.keys("tab enter");
    assert!(!told.take().contains(&Annotated::Done));
}

#[test]
fn laid_text_takes_the_colour_around_it_shrinks_to_fit_and_cannot_be_picked() {
    let dark = [30, 40, 90, 255];
    let picture = Picture::new(200, 100, dark.repeat(200 * 100)).expect("a picture");
    let area = Span { x: 20.0, y: 20.0, width: 100.0, height: 40.0 };
    let one = Mark::patch(area, "ab", 20.0, &picture, &Blocks);
    assert_eq!((one.color, one.size), (0x001e_285a, 20.0));
    assert!(matches!(&one.kind, Kind::Patch { lines, .. } if lines.len() == 1 && lines[0] == "ab"));

    let long = Mark::patch(area, "这是一段比原文长得多的译文 and more words", 20.0, &picture, &Blocks);
    let Kind::Patch { lines, .. } = &long.kind else { panic!("not laid text") };
    assert!(long.size < 20.0 && lines.len() > 1, "{} {lines:?}", long.size);
    assert_eq!(lines.concat().replace(' ', ""), "这是一段比原文长得多的译文andmorewords");

    let made = compose(&picture, std::slice::from_ref(&one), picture.whole(), picture.whole(), &Blocks).expect("painted").rgba();
    let pixel = |x: usize, y: usize| made[(y * 200 + x) * 4..][..4].to_vec();
    assert_eq!(pixel(21, 21), dark);
    assert!((20..60).any(|y| (20..120).any(|x| pixel(x, y) == [255, 255, 255, 255])), "light ink on a dark ground");
    assert_eq!(mark_at(&[one], Dot::new(60.0, 40.0), 6.0), None);
}

#[gpui::test]
fn dragging_waits_for_the_newest_frame_without_painting_inline(cx: &mut TestAppContext) {
    let (view, _, cx) = annotate(cx);
    let last = cx.update(|window, cx| view.update(cx, |view, cx| {
        view.editor.choose(Tool::Blur);
        view.editor.down(Dot::new(12.0, 10.0));
        for x in [45.0, 65.0, 125.0] {
            view.editor.moved(Dot::new(x, 60.0), false);
            view.layers.refresh(&view.editor, Some(view.picture.whole()), window, cx, |this| &mut this.layers);
            assert!(view.layers.over.is_none());
        }
        cx.notify();
        view.editor.live().unwrap().clone()
    }));
    cx.run_until_parked();
    cx.redraw();
    cx.update(|_, cx| {
        let view = view.read(cx);
        let (_, _, live, cut, image) = view.layers.over.as_ref().expect("the latest frame");
        assert_eq!(live, &last);
        let mut rgba = compose(&view.picture, &[last], view.picture.whole(), *cut, &Blocks).unwrap().rgba();
        rgba.as_chunks_mut::<4>().0.iter_mut().for_each(|pixel| pixel.swap(0, 2));
        assert_eq!(image.as_bytes(0).unwrap(), rgba.as_slice());
    });
}

#[test]
fn large_frames_are_processed_in_bounded_contiguous_strips() {
    let area = Cut { x: 123, y: 41, width: 7680, height: 4320 };
    let mut y = area.y;
    for strip in paint::strips(area) {
        assert_eq!((strip.x, strip.y, strip.width), (area.x, y, area.width));
        assert!(strip.height > 0 && strip.width * strip.height <= paint::STRIP_PIXELS);
        y += strip.height as i32;
    }
    assert_eq!(y, area.y + area.height as i32);
}

#[gpui::test]
fn escape_while_composing_keeps_the_text_annotation_open(cx: &mut TestAppContext) {
    let (view, _, cx) = annotate(cx);
    cx.press(Role::Button, "文字 (I)");
    let shown = cx.need(Role::Image, "正在标注的图片").bounds().unwrap();
    let scale = cx.update(|window, _| f64::from(window.scale_factor()));
    let middle = point(px(((shown.x0 + shown.x1) / 2.0 / scale) as f32), px(((shown.y0 + shown.y1) / 2.0 / scale) as f32));
    cx.simulate_mouse_down(middle, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(middle, MouseButton::Left, Modifiers::default());
    cx.run_until_parked();
    cx.simulate_input("已写");
    cx.update(|window, cx| {
        let input = view.read(cx).writing.as_ref().expect("writing").input.clone();
        input.update(cx, |input, cx| input.mark_composing("ni", window, cx));
    });
    cx.keys("escape");
    assert!(cx.update(|_, cx| view.read(cx).writing.is_some()));
    cx.update(|window, cx| {
        let input = view.read(cx).writing.as_ref().expect("writing").input.clone();
        input.update(cx, |input, cx| input.mark_composing("", window, cx));
    });
    cx.keys("escape");
    assert!(cx.update(|_, cx| view.read(cx).writing.is_none()));
}

#[gpui::test]
fn toolbar_level_and_color_chips_are_keyboard_focusable(cx: &mut TestAppContext) {
    let (view, _, cx) = annotate(cx);
    cx.press(Role::Button, "矩形 (R)");
    let thick = cx.need(Role::Button, "粗");
    let blue = cx.need(Role::Button, "颜色 #0A84FF");
    assert!(thick.supports_action(gpui::accesskit::Action::Focus));
    assert!(blue.supports_action(gpui::accesskit::Action::Focus));
    let focused_label = |cx: &mut VisualTestContext| -> Option<String> {
        cx.redraw();
        cx.update(|window, _| {
            let tree = window.last_a11y_tree_update()?;
            tree.nodes.iter().find(|(id, _)| *id == tree.focus).and_then(|(_, node)| node.label().map(str::to_owned))
        })
    };
    let mut reached = false;
    for _ in 0..40 {
        cx.keys("tab");
        if focused_label(cx).as_deref() == Some("粗") {
            reached = true;
            cx.keys("space");
            break;
        }
    }
    assert!(reached, "Tab never reached the thick brush chip");
    assert_eq!(cx.update(|_, cx| view.read(cx).style().level), Level::Thick);
}
