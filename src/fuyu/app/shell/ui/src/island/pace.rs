#[cfg(target_os = "macos")]
use std::time::Duration;

#[cfg(target_os = "macos")]
use gpui::{Context, Task};

#[cfg(target_os = "macos")]
use super::Island;

const UNEVEN_MS: f64 = 25.0;
#[cfg(target_os = "macos")]
const AT_REST: Duration = Duration::from_secs(2);

#[derive(Default)]
pub(super) struct Pace {
    opens: bool,
    began: f64,
    last: Option<f64>,
    frames: u32,
    longest: f64,
    before: u32,
    #[cfg(target_os = "macos")]
    rest: Option<Task<()>>,
}

#[cfg(target_os = "macos")]
impl Island {
    pub(super) fn give_back_canvases_at_rest(&mut self, cx: &mut Context<Self>) {
        self.pace.rest = self.seat().map(|seat| {
            let panel = seat.panel.clone();
            cx.spawn(async move |_, cx| {
                cx.background_executor().timer(AT_REST).await;
                panel.soon(app_shell_native::Panel::give_back_canvases);
            })
        });
    }
}

impl Pace {
    pub fn turned(&mut self, opens: bool, at: f64) {
        *self = Self { opens, began: at, last: Some(at), ..Self::default() };
    }

    pub fn drawn(&mut self, moving: bool, at: f64) -> Option<String> {
        let gap = at - self.last?;
        self.frames += 1;
        if gap > self.longest {
            (self.longest, self.before) = (gap, self.frames);
        }
        self.last = moving.then_some(at);
        (!moving && self.longest > UNEVEN_MS).then(|| {
            format!(
                "{} was uneven: {} frames in {:.0} ms, {:.0} ms before frame {}",
                if self.opens { "opening" } else { "closing" },
                self.frames,
                at - self.began,
                self.longest,
                self.before
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::Pace;

    #[test]
    fn only_a_turn_with_a_long_wait_is_worth_a_note() {
        let mut pace = Pace::default();
        assert_eq!(pace.drawn(true, 5.0), None);
        pace.turned(true, 100.0);
        assert_eq!(pace.drawn(true, 108.0), None);
        assert_eq!(pace.drawn(false, 116.0), None);
        pace.turned(false, 200.0);
        pace.drawn(true, 208.0);
        pace.drawn(true, 248.0);
        let note = pace.drawn(false, 256.0).unwrap();
        assert_eq!(note, "closing was uneven: 3 frames in 56 ms, 40 ms before frame 2");
        assert_eq!(pace.drawn(false, 900.0), None);
    }
}
