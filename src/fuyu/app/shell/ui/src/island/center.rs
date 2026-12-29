use app_kit::{badge::measuring, unit};
use gpui::{
    AnyElement, App, AvailableSpace, Context, IntoElement, ParentElement, SharedString, Styled, Window, div, size,
};

use super::Island;
use crate::{bar::ITEM_HEIGHT, host::CenterEntry};

const WIDEST: f32 = 200.0;

#[derive(Default)]
pub(super) struct Center {
    entry: Option<CenterEntry>,
    seen: Option<SharedString>,
    pub(super) width: Option<f64>,
}

impl Island {
    pub fn set_center(&mut self, entry: Option<CenterEntry>, cx: &mut Context<Self>) {
        if self.center.entry != entry {
            self.center.width = None;
        }
        self.center.entry = entry;
        self.report_center(cx);
        cx.notify();
    }

    pub(super) fn drop_center(&mut self, plugin: &str, cx: &mut App) {
        if self.center.entry.as_ref().is_some_and(|entry| entry.plugin == plugin) {
            self.center.entry = None;
            self.center.width = None;
            self.report_center(cx);
        }
    }

    pub(super) fn report_center(&mut self, cx: &mut App) {
        let showing = self.center.entry.as_ref().filter(|_| !self.is_hidden()).map(|entry| entry.key.clone());
        if showing != self.center.seen {
            self.host.center_seen(showing.as_ref(), cx);
            self.center.seen = showing;
        }
    }

    fn center_box(&self, window: &mut Window, cx: &mut App) -> Option<gpui::Div> {
        let inside = self.host.center(self.center.entry.as_ref()?, window, cx)?;
        Some(div().flex().flex_none().items_center().max_w(unit(WIDEST)).h(unit(ITEM_HEIGHT)).overflow_hidden().child(inside))
    }

    pub(super) fn measure_center(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let width = measuring(window, cx, |window, cx| {
            let room = size(AvailableSpace::MaxContent, AvailableSpace::MaxContent);
            let drawn = self.center_box(window, cx)?.into_any_element().layout_as_root(room, window, cx);
            Some(f64::from(f32::from(drawn.width)))
        });
        self.center.width = width.filter(|width| *width > 0.0);
    }

    pub(super) fn draw_center(&self, window: &mut Window, cx: &mut App) -> Option<AnyElement> {
        self.center_box(window, cx).map(IntoElement::into_any_element)
    }
}
