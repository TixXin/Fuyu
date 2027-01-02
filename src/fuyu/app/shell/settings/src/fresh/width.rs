use app_kit::Theme;
use gpui::{Context, IntoElement, Styled, canvas};

use super::{FreshSettings, try_update::TryUpdate};

const MEDIUM_FROM: f32 = 360.0;
const WIDE_FROM: f32 = 620.0;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Room {
    #[default]
    Narrow,
    Medium,
    Wide,
}

impl Room {
    fn of(width: f32) -> Self {
        if width < MEDIUM_FROM {
            Self::Narrow
        } else if width < WIDE_FROM {
            Self::Medium
        } else {
            Self::Wide
        }
    }
}

#[derive(Default)]
pub(super) struct ListWidth {
    now: f32,
    room: Room,
}

impl ListWidth {
    pub(super) const fn now(&self) -> f32 {
        self.now
    }

    pub(super) const fn room(&self) -> Room {
        self.room
    }

    pub(super) fn measure(&self, cx: &Context<FreshSettings>) -> impl IntoElement + use<> {
        self.measure_with(false, cx)
    }

    pub(super) fn measure_with(&self, sync_market: bool, cx: &Context<FreshSettings>) -> impl IntoElement + use<> {
        let (this, room, known) = (cx.entity().downgrade(), self.room, self.now);
        canvas(move |bounds, window, cx| {
            let scale = Theme::of(cx).font_scale.max(1.0);
            let width = (bounds.size.width / window.rem_size() * 16.0 / scale).round();
            let next = Room::of(width);
            if sync_market || room != next || (width - known).abs() >= 4.0 {
                cx.defer(move |cx| {
                    this.try_update(cx, |this, cx| {
                        this.list_width = Self { now: width, room: next };
                        this.market.sync_width(width);
                        cx.notify();
                    });
                });
            }
        }, |_, (), _, _| {}).absolute().size_full()
    }
}
