use gpui::{Bounds, Pixels, Window};

use crate::theme::Look;

#[derive(Clone)]
pub(super) struct Seat;

pub(super) struct Ground;

pub(super) const fn can() -> bool {
    false
}

impl Seat {
    pub(super) fn ground(_: &Window) -> Option<Ground> {
        can().then_some(Ground)
    }

    pub(super) fn take(_: &Window, Ground: Ground, _: Look) -> Option<Self> {
        can().then_some(Self)
    }

    pub(super) const fn fit(&self, _: Bounds<Pixels>, _: Pixels, _: Pixels) {
        let Self = self;
    }

    pub(super) const fn leave(&self) {
        let Self = self;
    }
}
