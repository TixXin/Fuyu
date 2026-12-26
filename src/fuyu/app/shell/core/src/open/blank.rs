pub const HOVER_OPEN_GRACE_MS: f64 = 500.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlankClick {
    ClosedOverlay,
    ConfirmedOpen,
    SteppedBack,
    Collapses,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Presses {
    hover_opened_at: Option<f64>,
    confirms_open: bool,
    armed: bool,
    over_overlay: bool,
}

impl Presses {
    pub fn hover_opened(&mut self, now: f64) {
        self.hover_opened_at = Some(now);
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn pressed(&mut self, primary: bool, overlay_open: bool, now: f64) {
        self.armed = primary;
        self.over_overlay = primary && overlay_open;
        if primary {
            self.confirms_open = self
                .hover_opened_at
                .take()
                .is_some_and(|opened| (0.0..=HOVER_OPEN_GRACE_MS).contains(&(now - opened)));
        }
    }

    pub fn blank_click(
        &mut self,
        by_pointer: bool,
        step_back: impl FnOnce() -> bool,
    ) -> BlankClick {
        let over_overlay = std::mem::take(&mut self.armed) && by_pointer && self.over_overlay;
        self.over_overlay = false;
        let confirms_open = std::mem::take(&mut self.confirms_open);
        if over_overlay {
            BlankClick::ClosedOverlay
        } else if confirms_open {
            BlankClick::ConfirmedOpen
        } else if step_back() {
            BlankClick::SteppedBack
        } else {
            BlankClick::Collapses
        }
    }
}

type StepBack = Box<dyn FnMut() -> bool>;

#[derive(Default)]
pub struct Layers {
    given: u64,
    layers: Vec<(u64, u32, StepBack)>,
}

impl Layers {
    pub fn add(&mut self, depth: u32, step_back: impl FnMut() -> bool + 'static) -> u64 {
        self.given += 1;
        self.layers.push((self.given, depth, Box::new(step_back)));
        self.layers
            .sort_by_key(|(given, depth, _)| std::cmp::Reverse((*depth, *given)));
        self.given
    }

    pub fn remove(&mut self, layer: u64) {
        self.layers.retain(|(given, ..)| *given != layer);
    }

    pub fn step_back(&mut self) -> bool {
        self.layers.iter_mut().any(|(_, _, step_back)| step_back())
    }
}
