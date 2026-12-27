use std::time::Instant;

use app_shell_core::place::{
    FOLLOW_INTERVAL, MonitorFollow, MonitorFollower, Stage, follow_to, island_screen,
};
use app_shell_native::{Spot, front_spot, nearest};
use gpui::{Context, Task};

use crate::{
    drag::{Layout, rect},
    island::Island,
};

#[derive(Default)]
pub(crate) struct Follow {
    follower: MonitorFollower,
    pub at: Option<(i32, i32)>,
    task: Option<Task<()>>,
}

impl Follow {
    pub fn stop(&mut self) {
        self.task = None;
    }

    pub fn moves(
        &mut self,
        stage: &Stage,
        layout: &Layout,
        island: Option<usize>,
        spot: Option<Spot>,
        now: Instant,
    ) -> Option<Stage> {
        let point = spot
            .and_then(|spot| nearest(&layout.real, spot))
            .map(|screen| rect(&screen.area))
            .map(|area| (area.left + area.width / 2, area.top + area.height / 2));
        let next = self
            .follower
            .poll(stage, &layout.known, point, island, now)?;
        self.at = Some(next);
        Some(follow_to(stage, &layout.known, next))
    }
}

impl Island {
    fn wanted(&self) -> Option<Spot> {
        match self.follows() {
            MonitorFollow::Primary => None,
            MonitorFollow::Cursor => self.put.cursor().map(Spot::At),
            MonitorFollow::Foreground => front_spot(),
        }
    }

    pub(crate) fn follow_screens(&mut self, cx: &mut Context<Self>) {
        let layout = self.put.layout();
        let follows = !self.is_hidden() && self.follows() != MonitorFollow::Primary
            && layout.is_some_and(|layout| layout.real.len() > 1);
        if !follows {
            self.follow.task = None;
        } else if self.follow.task.is_none() {
            self.follow.task = Some(cx.spawn(async move |island, cx| {
                loop {
                    cx.background_executor().timer(FOLLOW_INTERVAL).await;
                    if island.update(cx, Self::look_for_screen).is_err() {
                        break;
                    }
                }
            }));
        }
    }

    fn look_for_screen(&mut self, cx: &mut Context<Self>) {
        let Some(layout) = self.put.layout() else {
            return;
        };
        let now = cx.background_executor().now();
        let (stage, spot) = (self.stage_now(), self.wanted());
        let island = island_screen(self.put.window(), self.put.stage(), &layout.known);
        if let Some(moved) = self.follow.moves(&stage, &layout, island, spot, now) {
            if moved.position.is_none() {
                self.keep_position(None, cx);
            }
            self.sit(cx);
        }
    }
}
