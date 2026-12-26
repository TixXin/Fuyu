use app_kit::sprite::{Frame, Sprite};
use gpui::{AnyElement, IntoElement, SharedString};

use crate::at::At;

pub(super) fn sprite(made: &fuyu_view::Sprite, id: SharedString, at: &At) -> AnyElement {
    if made.check().is_err() {
        return super::blank();
    }
    let frames = made.frames.iter().map(|f| Frame { column: f.column, row: f.row, millis: f.millis }).collect();
    Sprite::new(id, made.name.clone(), at.picture(&made.atlas).unwrap_or_default(), made.cell, made.action.clone(), frames)
        .height(made.height).into_any_element()
}
