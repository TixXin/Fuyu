mod card;
mod drag;
mod edges;
mod fit;
mod follow;
mod grab;
mod guard;
mod hit;
mod notch;
mod placement;
mod pointer;
pub mod resize;
mod saved;
mod screens;
mod side;
mod size;
mod slide;
mod state;
mod taskbar;
mod types;
mod watch;

#[cfg(test)]
mod tests;

pub use card::{CARD_EDGE, CARD_OFFSET, Span, card_left, card_top, card_top_inside};
pub use drag::{
    CENTER_SNAP_DISTANCE, CenterSnap, DragHint, aligned_drag, begin_drag, drag_at_scale, drag_hint,
    drag_moved, drag_snap, drop_island, drop_on_taskbar, lifted_position,
};
pub use edges::{DockTarget, HOME_DISTANCE, TopEdge, any_top_inset, dock_position};
pub use fit::{StageAlign, island_spot};
pub use follow::{FOLLOW_INTERVAL, MonitorFollower, follow_to};
pub use grab::{DRAG_HOLD, DRAG_SLOP, Grab, starts_drag};
pub use guard::blocks_push;
pub use hit::{
    DIM_WAKE_MARGIN, Popups, cursor_inside, cursor_near_island, cursor_near_stage,
    cursor_on_island, cursor_on_popup, island_area, shown_area, stage_point, unclipped_island_area,
};
pub use notch::{
    AutoForm, MAX_NOTCH_RING_EXTRA, MIN_NOTCH_WING, NOTCH_DROP_HEIGHT, Notch, TUCKED_NOTCH_INSET,
    has_stale_notch, notch_ring_extra, under_menu_bar, wants_notch,
};
pub use placement::{Placement, place, place_sized};
pub use pointer::{
    DimWake, HIDDEN_TICK, IDLE_TICK, NEAR_TICK, gaze_point, hover_inside, pointer_tick,
    should_ignore_cursor,
};
pub use screens::{
    AbsentPosition, Screen, chosen_screen, home_screen, island_screen, position_to_save,
    screen_for, screen_id, settle,
};
pub use side::{EDGE_SNAP_DISTANCE, is_outer};
pub use size::*;
pub use slide::{Slide, continues_slide, should_slide, slide_position, slide_progress};
pub use state::{Stage, out_at_top_after, placement_inputs_changed, should_place};
pub use taskbar::{Dock, DockStatus, PanelSpace, Taskbar, is_raised, size_on_bar};
pub use types::{
    Area, CornerShape, Edge, Mode, MonitorFollow, Position, Rect, ScreenMark, TuckStyle,
};
pub use watch::{ScreenLayout, ScreenRecheck, ScreenWatcher};
