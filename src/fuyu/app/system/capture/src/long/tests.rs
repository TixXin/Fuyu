use std::time::Duration;

use super::*;

const WIDE: u32 = 160;
const TALL: u32 = 100;
const HEADER: u32 = 10;
const FOOTER: u32 = 6;

fn view(scroll: u32) -> Picture {
    let mut picture = Picture::blank(WIDE, TALL);
    for y in 0..TALL {
        let line = if y < HEADER {
            1_000_000 + y
        } else if y >= TALL - FOOTER {
            2_000_000 + y
        } else {
            y - HEADER + scroll
        };
        for x in 0..WIDE {
            let at = ((y * WIDE + x) * 4) as usize;
            let seed = line.wrapping_mul(31).wrapping_add(x / 8);
            picture.rgba[at..at + 4].copy_from_slice(&[(seed % 251) as u8, (seed / 7 % 241) as u8, (line % 199) as u8, 255]);
        }
    }
    picture
}

fn turned(picture: &Picture) -> Picture {
    let mut out = Picture::blank(picture.height, picture.width);
    let pixels = transposed(picture.width, picture.height, &picture.rgba);
    out.rgba.copy_from_slice(&pixels);
    out
}

struct Clock(Duration);

impl Clock {
    fn feed(&mut self, roll: &mut Roll, picture: Picture) -> Tick {
        self.0 += TICK;
        roll.frame(self.0, picture)
    }

    fn settle(&mut self, roll: &mut Roll, picture: impl Fn() -> Picture) -> Tick {
        self.feed(roll, picture());
        self.feed(roll, picture())
    }
}

#[test]
fn a_full_picture_cannot_be_restarted_or_extended_by_hand() {
    assert_eq!(limit(4096), 8192);
    assert!(Roll::new(Picture::blank(16, MAX_LENGTH + 1)).is_none());
    assert!(Roll::new(Picture::blank(16, MAX_LENGTH)).unwrap().full());
    let mut roll = Roll::new(view(0)).unwrap();
    let mut clock = Clock(Duration::ZERO);
    let mut scroll = 0;
    while TALL + scroll < MAX_LENGTH {
        scroll += 60;
        clock.settle(&mut roll, || view(scroll));
    }
    let full = roll.progress(false);
    assert_eq!((full.phase, full.length, full.paused), (Phase::Full, MAX_LENGTH, true));
    assert_eq!(roll.toggle(), full);
    assert_eq!(clock.settle(&mut roll, || view(scroll + 30)), Tick::default());
    assert_eq!(roll.progress(false), full);
    assert_eq!(roll.finish().height, MAX_LENGTH);
}

#[test]
fn the_last_step_keeps_only_the_rows_that_fit_and_the_footer() {
    let mut scroller = Scroller::new(WIDE, TALL, view(0).rgba.to_vec());
    let limit = Some(TALL + 7);
    assert_eq!(scroller.try_push(view(30).rgba.to_vec(), limit).unwrap(), Step::Added(7));
    assert_eq!(scroller.try_push(view(60).rgba.to_vec(), limit).unwrap(), Step::Unchanged);
    let (height, pixels) = scroller.finish();
    assert_eq!(height, TALL + 7);
    let row = WIDE as usize * 4;
    let last = (TALL - FOOTER) as usize * row;
    assert_eq!(&pixels[..last], &view(0).rgba[..last]);
    assert_eq!(&pixels[last..], &view(7).rgba[last - 7 * row..]);
}

#[test]
fn scrolling_by_hand_is_joined_while_it_waits() {
    let mut roll = Roll::new(view(0)).expect("a picture");
    let mut clock = Clock(Duration::ZERO);
    assert_eq!(roll.progress(false).phase, Phase::Ready);
    assert_eq!(clock.feed(&mut roll, view(0)), Tick::default(), "waiting means it does not scroll by itself");
    let added = clock.settle(&mut roll, || view(30)).progress.expect("told");
    assert_eq!((added.phase, added.frames, added.length), (Phase::Ready, 2, TALL + 30));
    assert!(added.preview.is_some_and(|preview| preview.width == 120));
    clock.settle(&mut roll, || view(60));
    let picture = roll.finish();
    assert_eq!((picture.width, picture.height), (WIDE, TALL + 60));
    let row = |picture: &Picture, y: u32| picture.rgba[(y * picture.width * 4) as usize..((y + 1) * picture.width * 4) as usize].to_vec();
    assert_eq!(row(&picture, 0), row(&view(0), 0), "the header stays once, at the top");
    assert_eq!(row(&picture, HEADER + 60), row(&view(60), HEADER), "the page is joined row for row");
    assert_eq!(row(&picture, picture.height - 1), row(&view(60), TALL - 1), "the footer stays once, at the end");
}

#[test]
fn it_scrolls_by_itself_until_nothing_moves_any_more() {
    let mut roll = Roll::new(view(0)).expect("a picture");
    let mut clock = Clock(Duration::ZERO);
    assert_eq!(roll.toggle().phase, Phase::Scrolling);
    assert_eq!(clock.feed(&mut roll, view(0)).wheel, Some(360));
    let added = clock.settle(&mut roll, || view(20)).progress.expect("told");
    assert_eq!((added.phase, added.frames), (Phase::Scrolling, 2));
    assert_eq!(clock.feed(&mut roll, view(20)).wheel, Some(480), "a short step makes the next one longer");
    let mut ticks = 0;
    let mut wheels = 0;
    loop {
        let tick = clock.feed(&mut roll, view(20));
        wheels += u32::from(tick.wheel.is_some());
        if let Some(progress) = tick.progress {
            assert_eq!((progress.phase, progress.paused), (Phase::End, true));
            break;
        }
        ticks += 1;
        assert!(ticks < 40, "it never noticed the bottom");
    }
    assert_eq!(wheels, 1, "one more try before it gives up");
    assert_eq!(clock.feed(&mut roll, view(20)), Tick::default());
}

#[test]
fn a_jump_that_cannot_be_joined_is_scrolled_halfway_back() {
    let mut roll = Roll::new(view(0)).expect("a picture");
    let mut clock = Clock(Duration::ZERO);
    roll.toggle();
    assert_eq!(clock.feed(&mut roll, view(0)).wheel, Some(360));
    let lost = clock.settle(&mut roll, || view(500));
    assert_eq!(lost.progress.expect("told").phase, Phase::Fast);
    assert_eq!(lost.wheel, Some(-180));
    assert_eq!(clock.feed(&mut roll, view(500)).wheel, Some(120), "the next steps are smaller");
    assert_eq!(roll.finish().height, TALL, "nothing wrong is joined on");
}

#[test]
fn a_page_can_go_sideways_only_before_the_second_view() {
    let mut roll = Roll::new(turned(&view(0))).expect("a picture");
    let mut clock = Clock(Duration::ZERO);
    assert!(roll.turn().expect("turned").sideways);
    let added = clock.settle(&mut roll, || turned(&view(30))).progress.expect("told");
    assert_eq!((added.frames, added.length), (2, TALL + 30));
    let preview = added.preview.expect("a preview");
    assert!(preview.width > 0 && preview.height <= 160);
    assert!(roll.turn().is_none(), "the direction stays once two views are joined");
    let picture = roll.finish();
    assert_eq!((picture.width, picture.height), (TALL + 30, WIDE));
    assert_eq!(picture.rgba.as_ref(), turned(&{
        let mut down = Roll::new(view(0)).expect("a picture");
        let mut clock = Clock(Duration::ZERO);
        clock.settle(&mut down, || view(30));
        down.finish()
    }).rgba.as_ref());
}

#[test]
fn a_view_of_another_size_is_passed_over_and_an_empty_one_refused() {
    let mut roll = Roll::new(view(0)).expect("a picture");
    assert_eq!(roll.frame(TICK, Picture::blank(10, 10)), Tick::default());
    assert!(Roll::new(Picture::blank(0, 0)).is_none());
}

#[test]
fn when_it_may_not_scroll_it_says_so_and_joins_what_is_scrolled_by_hand() {
    let mut roll = Roll::new(view(0)).expect("a picture");
    let mut clock = Clock(Duration::ZERO);
    roll.toggle();
    assert_eq!(clock.feed(&mut roll, view(0)).wheel, Some(360));
    let told = roll.barred();
    assert_eq!((told.phase, told.paused), (Phase::Barred, true));
    for _ in 0..40 {
        assert_eq!(clock.feed(&mut roll, view(0)), Tick::default(), "it does not end by itself");
    }
    let added = clock.settle(&mut roll, || view(30)).progress.expect("told");
    assert_eq!((added.phase, added.frames), (Phase::Paused, 2));
    assert_eq!(roll.toggle().phase, Phase::Scrolling, "it can be tried again");
    assert_eq!(clock.feed(&mut roll, view(30)).wheel, Some(360));
}

#[test]
fn a_blinking_cursor_at_the_bottom_ends_cleanly_instead_of_bouncing() {
    let blink = |scroll, on: bool| {
        let mut picture = view(scroll);
        if on {
            for y in 40..44 {
                for x in 70..73 {
                    let at = ((y * WIDE + x) * 4) as usize;
                    picture.rgba[at..at + 4].copy_from_slice(&[255, 255, 255, 255]);
                }
            }
        }
        picture
    };
    let mut roll = Roll::new(blink(0, false)).expect("a picture");
    let mut clock = Clock(Duration::ZERO);
    roll.toggle();
    assert_eq!(clock.feed(&mut roll, blink(0, false)).wheel, Some(360));
    clock.settle(&mut roll, || blink(20, false));
    let mut ended = false;
    for step in 0..60 {
        let on = (step / 4) % 2 == 1;
        let tick = clock.feed(&mut roll, blink(20, on));
        assert!(tick.wheel.is_none_or(|amount| amount > 0), "bounced back: {tick:?}");
        if let Some(progress) = tick.progress {
            assert_eq!((progress.phase, progress.paused), (Phase::End, true));
            ended = true;
            break;
        }
    }
    assert!(ended, "never finished while cursor blinked");
}

#[test]
fn a_tall_cursor_on_sparse_text_with_a_side_border_scrolls_and_settles() {
    let sparse = |scroll: u32, cursor_on: bool| {
        let mut picture = Picture::blank(WIDE, 200);
        for y in 0..200u32 {
            for x in 0..WIDE {
                let at = ((y * WIDE + x) * 4) as usize;
                let color = if y < HEADER {
                    [(x % 200) as u8, 30, 60, 255]
                } else if x == 40 {
                    [80, 80, 80, 255]
                } else {
                    let doc_y = y - HEADER + scroll;
                    if doc_y % 36 < 16 {
                        let seed = doc_y.wrapping_mul(37).wrapping_add(x / 6);
                        [(seed % 223) as u8, (seed / 5 % 211) as u8, (doc_y % 197) as u8, 255]
                    } else {
                        [245, 245, 245, 255]
                    }
                };
                picture.rgba[at..at + 4].copy_from_slice(&color);
            }
        }
        if cursor_on {
            for y in 148..184u32 {
                for x in 96..100u32 {
                    let at = ((y * WIDE + x) * 4) as usize;
                    picture.rgba[at..at + 4].copy_from_slice(&[20, 20, 20, 255]);
                }
            }
        }
        picture
    };
    let mut roll = Roll::new(sparse(0, false)).expect("a picture");
    let mut clock = Clock(Duration::ZERO);
    roll.toggle();
    assert_eq!(clock.feed(&mut roll, sparse(0, false)).wheel, Some(360));
    clock.settle(&mut roll, || sparse(40, false));
    assert_eq!(roll.progress(false).length, 240);
    clock.settle(&mut roll, || sparse(80, false));
    assert_eq!(roll.progress(false).length, 280);
    let mut ended = false;
    for step in 0..60 {
        let on = (step / 4) % 2 == 1;
        let tick = clock.feed(&mut roll, sparse(80, on));
        assert!(tick.wheel.is_none_or(|amount| amount > 0), "bounced back: {tick:?}");
        if let Some(progress) = tick.progress {
            assert_eq!((progress.phase, progress.paused), (Phase::End, true));
            ended = true;
            break;
        }
    }
    assert!(ended, "never finished while tall cursor blinked");
}
