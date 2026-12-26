use super::screens::Screen;
use super::state::Stage;
use super::types::Edge;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Push {
    pub(crate) current_top: i32,
    pub(crate) screen_top: i32,
    pub(crate) work_top: i32,
    pub(crate) under_menu_bar: bool,
    pub(crate) dragging: bool,
    pub(crate) top_anchored: bool,
    pub(crate) intended: Option<(i32, i32)>,
    pub(crate) next: (i32, i32),
}

impl Push {
    pub(crate) fn is_blocked(self) -> bool {
        if self.under_menu_bar
            || self.dragging
            || !self.top_anchored
            || self.work_top <= self.screen_top
        {
            return false;
        }
        self.intended.is_some_and(|intended| {
            intended != self.next
                && intended.1 < self.work_top
                && self.current_top < self.work_top
                && self.next.1 >= self.work_top
        })
    }
}

pub fn blocks_push(
    stage: &Stage,
    screen: &Screen,
    current_top: i32,
    intended: Option<(i32, i32)>,
    next: (i32, i32),
) -> bool {
    Push {
        current_top,
        screen_top: screen.frame.top,
        work_top: screen.work.top,
        under_menu_bar: stage.under_menu_bar,
        dragging: stage.dragging,
        top_anchored: stage.side().is_none()
            && stage.attached_edge != Some(Edge::Bottom)
            && !stage.wants_taskbar(),
        intended,
        next,
    }
    .is_blocked()
}
