const SLACK: f64 = 1.0;
const PAGE: f64 = 0.9;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct View {
    pub top: f64,
    pub height: f64,
    pub whole: f64,
}

impl View {
    pub fn next_page(&self) -> Option<f64> {
        let last = (self.whole - self.height).max(0.0);
        (self.top < last - SLACK).then(|| (self.top + self.height * PAGE).min(last))
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Reading {
    seen_to: f64,
    done: bool,
}

impl Reading {
    pub fn is_done(&self) -> bool {
        self.done
    }

    pub fn again(&mut self) {
        self.seen_to = 0.0;
    }

    pub fn look(&mut self, view: View) -> bool {
        if view.height <= 0.0 {
            return false;
        }
        self.seen_to = self.seen_to.max(view.top + view.height);
        let done = view.whole <= self.seen_to + SLACK;
        std::mem::replace(&mut self.done, done) != done
    }
}
