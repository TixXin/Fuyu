use std::{cell::Cell, rc::Rc};

use gpui::{Div, List, ListSizingBehavior, ListState, ParentElement, Pixels, Styled, canvas, div, px};

use crate::theme::unit;

pub(crate) type Tall = Rc<Cell<Option<Pixels>>>;

fn whole(state: &ListState) -> Option<Pixels> {
    let (seen, more) = (state.viewport_bounds(), state.max_offset_for_scrollbar().y);
    if more > px(0.0) {
        return Some(seen.size.height + more);
    }
    let last = state.item_count().checked_sub(1)?;
    Some(state.bounds_for_item(last)?.bottom() - seen.top())
}

pub(crate) fn fitted(state: &ListState, rows: List, tallest: f32, tall: &Tall) -> Div {
    let most = unit(tallest);
    let rows = match tall.get() {
        None => rows.with_sizing_behavior(ListSizingBehavior::Infer).w_full().max_h(most),
        Some(tall) => rows.w_full().h(tall).max_h(most),
    };
    let (state, tall) = (state.clone(), Rc::clone(tall));
    let watch = canvas(
        move |_, window, _| {
            if let Some(new) = whole(&state)
                && tall.get().is_none_or(|old| f32::from(old - new).abs() > 0.5)
            {
                tall.set(Some(new));
                window.request_animation_frame();
            }
        },
        |_, (), _, _| {},
    );
    div().w_full().flex().flex_col().max_h(most).child(rows).child(watch.absolute().size_0())
}
