use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Edges {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Still {
    pub top: f64,
    pub left: f64,
    pub right: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pace {
    pub length: Duration,
    pub curve: [f32; 4],
}

#[cfg(windows)]
pub use nothing::Glider;

#[cfg(windows)]
mod nothing {
    use std::time::Duration;

    use raw_window_handle::HasWindowHandle;

    use super::{Edges, Pace, Still};

    #[derive(Clone)]
    pub enum Glider {}

    impl Glider {
        pub fn of(_: &impl HasWindowHandle) -> Option<Self> {
            None
        }

        #[must_use]
        pub fn is_free(&self) -> bool {
            match *self {}
        }

        #[must_use]
        pub fn place(&self, _: Edges) -> Option<()> {
            match *self {}
        }

        #[must_use]
        pub fn cover(&self, _: Still) -> bool {
            match *self {}
        }

        #[must_use]
        pub fn go(&self, (): (), _: Pace, _: Still) -> bool {
            match *self {}
        }

        pub fn land(&self) {
            match *self {}
        }

        pub fn fade(&self, _: Duration) {
            match *self {}
        }

        pub fn clear(&self) {
            match *self {}
        }
    }
}
