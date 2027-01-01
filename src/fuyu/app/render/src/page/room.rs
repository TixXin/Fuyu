use app_kit::unit;
use fuyu_view::Node;
use gpui::{AnyElement, App, Bounds, Context, IntoElement, Pixels, Styled, Window, canvas};

use super::{Page, TALLEST_LIST};
use crate::kept::Shown;

const LEAST_LIST: f32 = 200.0;

fn tallest(room: Pixels, rest: Pixels, one: Pixels) -> f32 {
    let free = ((room - rest) / one).floor();
    if free >= LEAST_LIST { free } else { TALLEST_LIST }
}

impl Page {
    pub fn set_room(&mut self, room: Pixels) {
        self.room = Some(room);
    }

    fn stacked_list(&self) -> Option<Shown> {
        let Some(Node::Stack(root)) = self.tree.as_deref() else { return None };
        if root.across || self.kept.lists.len() != 1 {
            return None;
        }
        let made = root.children.iter().find_map(|node| if let Node::List(list) = node { Some(list) } else { None })?;
        self.kept.lists.get(&made.id).map(|kept| kept.entity.clone())
    }

    fn fit(&mut self, wanted: f32, list: &Shown, cx: &mut Context<Self>) {
        if self.tallest == wanted {
            return;
        }
        self.tallest = wanted;
        list.set_tallest(wanted, cx);
        cx.notify();
    }

    pub(super) fn measured(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (room, list) = (self.room?, self.stacked_list()?);
        let (page, one) = (cx.weak_entity(), unit(1.0).to_pixels(window.rem_size()));
        let measure = move |area: Bounds<Pixels>, _: &mut Window, cx: &mut App| {
            let wanted = tallest(room, area.size.height - list.box_height(cx), one);
            let (page, list) = (page.clone(), list.clone());
            cx.defer(move |cx| drop(page.update(cx, |page, cx| page.fit(wanted, &list, cx))));
        };
        Some(canvas(measure, |_, (), _, _| {}).absolute().size_full().into_any_element())
    }
}

#[cfg(test)]
mod tests {
    use gpui::px;

    use super::*;

    #[test]
    fn a_list_takes_what_the_page_leaves_and_keeps_its_old_height_when_that_is_too_little() {
        assert_eq!(tallest(px(544.0), px(40.0), px(1.0)), 504.0);
        assert_eq!(tallest(px(544.0), px(40.0), px(2.0)), 252.0);
        assert_eq!(tallest(px(544.0), px(400.0), px(1.0)), TALLEST_LIST);
    }
}
