mod edge;
mod edge_drag;
mod hold;
mod managed;
mod menu_anchor;
mod place;
mod reveal;
mod side_view;

#[cfg(test)]
mod tests;

pub use edge::{EdgeBar, edge_frame};
pub use edge_drag::{EdgeDrag, edge_grip};
pub use hold::{
    COMES_BACK_MS, Front, Hold, LOOK_AGAIN_MS, NotBack, Now, Press, WayBack, looks_again,
    opens_with, pressed, stays,
};
pub use managed::{PER_PLUGIN, TOTAL, Refusal, WindowStyle, admit, desktop_point, logical};
pub use menu_anchor::below_menu_item;
pub use place::{Anchor, POINTER_GAP, Spot, beside_flyout, by_pointer, centered, place, scaled};
pub use reveal::{EdgeOwner, EdgeRegion, EdgeWait};
pub use reveal::share::{EdgeClaim, EdgeReveals, EdgeShare};
pub use side_view::{
    Grip, MIN_VIEW, SIDE_GAP, STANDARD_WIDTH, Side, ViewSize, ViewStep, beside, resized, step,
    view_frame,
};
