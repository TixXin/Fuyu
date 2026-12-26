mod settings;
mod shape;
mod view;

#[cfg(test)]
mod tests;

pub use settings::{
    ALONG_RANGE, DRAWER_HEIGHT_RANGE, DRAWER_WIDTH_RANGE, Density, GAP_RANGE, HANDLE_HEIGHT_RANGE,
    HANDLE_OPACITY_RANGE, HANDLE_WIDTH_RANGE, HOVER_RANGE, HeaderLook, LEAVE_RANGE, Opens,
    RADIUS_RANGE, Reveals, Side, StripLook, WingEdge, WingSettings,
};
pub use shape::{Pieces, SLACK, dragged, handle_size, pieces, screen_for, seat, strip_size};
pub use view::{LOOK_AGAIN_MS, Rules, View, Wing};
