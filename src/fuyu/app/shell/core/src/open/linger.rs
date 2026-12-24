#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Bounds {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
}

impl Bounds {
    pub fn contains(&self, (x, y): (f64, f64)) -> bool {
        (self.left..=self.right).contains(&x) && (self.top..=self.bottom).contains(&y)
    }

    pub fn is_empty(&self) -> bool {
        self.right <= self.left || self.bottom <= self.top
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Linger {
    last: Option<(Bounds, bool)>,
    held: Option<Bounds>,
}

impl Linger {
    pub fn held(&self) -> Option<Bounds> {
        self.held
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn inside(&mut self, expanded: bool, panel: Bounds, pointer: Option<(f64, f64)>) -> bool {
        let raw = pointer.is_some_and(|pointer| panel.contains(pointer));
        let Some(pointer) = pointer.filter(|_| expanded) else {
            self.reset();
            return raw;
        };
        let before = self
            .last
            .filter(|(last, inside)| *inside && *last != panel)
            .map(|(last, _)| last);
        self.held = self
            .held
            .or(before)
            .filter(|held| !raw && held.contains(pointer));
        let inside = raw || self.held.is_some();
        self.last = Some((panel, inside));
        inside
    }
}
