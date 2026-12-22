pub(super) type Frame = (i32, i32, u32, u32);

const REACHABLE: i32 = 40;

pub(super) trait Framed {
    fn move_to(&self, position: (i32, i32)) -> Result<(), String>;
    fn resize(&self, size: (u32, u32)) -> Result<(), String>;
    fn size(&self) -> Result<(u32, u32), String>;
}

pub(super) fn settle(window: &impl Framed, (x, y, width, height): Frame) -> Result<(), String> {
    window.resize((width, height))?;
    window.move_to((x, y))?;
    if window.size()? != (width, height) {
        window.resize((width, height))?;
        window.move_to((x, y))?;
    }
    Ok(())
}

fn overlap(start: i32, length: i32, from: i32, extent: i32) -> i32 {
    (start + length).min(from + extent) - start.max(from)
}

pub(super) fn reachable(frame: Frame, margin: u32, monitors: &[Frame]) -> Frame {
    let inset = margin as i32;
    let (x, y) = (frame.0 + inset, frame.1 + inset);
    let (width, height) = (frame.2.saturating_sub(margin * 2) as i32, frame.3.saturating_sub(margin * 2) as i32);
    let seen = monitors.iter().any(|&(left, top, wide, tall)| {
        overlap(x, width, left, wide as i32) >= width.min(REACHABLE) && overlap(y, height, top, tall as i32) >= height.min(REACHABLE)
    });
    let away = |&&(left, top, wide, tall): &&Frame| {
        let across = i64::from(-overlap(x, width, left, wide as i32)).max(0);
        let down = i64::from(-overlap(y, height, top, tall as i32)).max(0);
        across * across + down * down
    };
    let Some(&(left, top, wide, tall)) = monitors.iter().min_by_key(away).filter(|_| !seen) else {
        return frame;
    };
    let inside = |at: i32, length: i32, from: i32, extent: u32| at.min(from + extent as i32 - length).max(from);
    (inside(x, width, left, wide) - inset, inside(y, height, top, tall) - inset, frame.2, frame.3)
}

pub(super) fn oldest<'a>(labels: impl Iterator<Item = &'a String>, prefix: &str) -> Option<String> {
    labels.min_by_key(|label| label.strip_prefix(prefix).and_then(|id| id.parse::<u64>().ok())).cloned()
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    struct Fake {
        frame: Cell<Frame>,
    }

    fn scale(x: i32) -> u32 {
        if x < 1920 { 2 } else { 3 }
    }

    impl Framed for Fake {
        fn move_to(&self, (x, y): (i32, i32)) -> Result<(), String> {
            let (before, _, width, height) = self.frame.get();
            self.frame.set((x, y, width * scale(x) / scale(before), height * scale(x) / scale(before)));
            Ok(())
        }

        fn resize(&self, (width, height): (u32, u32)) -> Result<(), String> {
            let (x, y, _, _) = self.frame.get();
            self.frame.set((x, y, width, height));
            Ok(())
        }

        fn size(&self) -> Result<(u32, u32), String> {
            Ok((self.frame.get().2, self.frame.get().3))
        }
    }

    #[test]
    fn a_window_sent_to_a_screen_with_another_scale_keeps_the_size_it_was_given() {
        for wanted in [(1920, 0, 3840, 2160), (0, 0, 1920, 1080)] {
            let window = Fake { frame: Cell::new((100, 100, 800, 600)) };
            settle(&window, wanted).unwrap();
            assert_eq!(window.frame.get(), wanted);
        }
    }

    #[test]
    fn a_pin_from_a_screen_that_is_gone_comes_back_on_the_nearest_one() {
        let monitors = [(0, 0, 1920, 1080), (1920, 0, 2560, 1440)];
        assert_eq!(reachable((-1200, 40, 330, 220), 10, &monitors), (-10, 40, 330, 220));
        assert_eq!(reachable((5000, 3000, 330, 220), 10, &monitors), (4160, 1230, 330, 220));
        assert_eq!(reachable((5000, 100, 4020, 2020), 10, &monitors), (1910, -10, 4020, 2020));
    }

    #[test]
    fn a_pin_that_can_still_be_grabbed_stays_where_it_was() {
        let monitors = [(-1920, 0, 1920, 1080), (0, 0, 1920, 1080)];
        for frame in [(-1200, 40, 330, 220), (-160, 40, 330, 220), (1850, 1000, 330, 220)] {
            assert_eq!(reachable(frame, 10, &monitors), frame);
        }
        assert_eq!(reachable((5000, 40, 330, 220), 10, &[]), (5000, 40, 330, 220));
    }

    #[test]
    fn the_pin_opened_first_gives_way_even_after_the_tenth() {
        let labels: Vec<String> = [10, 11, 2, 3].iter().map(|id| format!("pin-{id}")).collect();
        assert_eq!(oldest(labels.iter(), "pin-").as_deref(), Some("pin-2"));
        assert_eq!(oldest([].iter(), "pin-"), None);
    }
}
