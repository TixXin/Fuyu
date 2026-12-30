use fuyu_api::Point;
use gpui::SharedString;

use super::Attached;
use crate::plugins::{bridge::At, home::HOME};

impl Attached {
    pub(super) fn accepts_input(&self, page: &SharedString) -> bool {
        if page == HOME {
            return true;
        }
        let Some((bridge, _)) = self.current() else { return false };
        let selections = bridge.wings.selections.borrow();
        let Some((reported, window)) = selections.get(&self.edge)
            .filter(|choice| choice.instance == self.instance)
            .and_then(|choice| choice.reported.as_ref())
        else { return false };
        if reported != page {
            return false;
        }
        let Some(at) = At::of(Point::IslandPage, page) else { return false };
        bridge.wings.window_of(&at) == Some(*window)
            && bridge.owners.borrow().get(&at) == Some(window)
            && bridge.active(&at)
    }
}
