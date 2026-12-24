use std::time::Instant;

use app_shell_core::place::{
    FOLLOW_INTERVAL, Mode, MonitorFollow, MonitorFollower, Rect, Screen as Known, Stage,
};
use app_shell_native::{Pixels as Area, Screen, Spot, cursor, front_spot, nearest, screens};
use gpui::{Context, Task};

use crate::island::Island;

#[derive(Default)]
pub(crate) struct Follow {
    follower: MonitorFollower,
    at: Option<(i32, i32)>,
    task: Option<Task<()>>,
}

fn rect(area: &Area) -> Rect {
    Rect::new(area.left, area.top, area.width(), area.height())
}

fn known(screen: &Screen) -> Known {
    let scale = f64::from(screen.scale);
    Known::new(0, rect(&screen.area), rect(&screen.work), scale)
}

fn wanted(follow: MonitorFollow) -> Option<Spot> {
    match follow {
        MonitorFollow::Primary => None,
        MonitorFollow::Cursor => cursor().map(Spot::At),
        MonitorFollow::Foreground => front_spot(),
    }
}

impl Follow {
    pub fn home<'a>(&self, screens: &'a [Screen], follow: MonitorFollow) -> Option<&'a Screen> {
        let followed = self
            .at
            .filter(|_| follow != MonitorFollow::Primary)
            .and_then(|at| screens.iter().find(|one| rect(&one.area).contains(at)));
        followed
            .or_else(|| screens.iter().find(|screen| screen.primary))
            .or_else(|| screens.first())
    }

    pub fn stop(&mut self) {
        self.task = None;
    }

    pub fn moves(
        &mut self,
        screens: &[Screen],
        follow: MonitorFollow,
        spot: Option<Spot>,
        open: bool,
        now: Instant,
    ) -> bool {
        let here = self.home(screens, follow).map(|home| rect(&home.area));
        let known: Vec<_> = screens.iter().map(known).collect();
        let island = known.iter().position(|one| Some(one.frame) == here);
        let point = spot
            .and_then(|spot| nearest(screens, spot))
            .map(|screen| rect(&screen.area))
            .map(|area| (area.left + area.width / 2, area.top + area.height / 2));
        let stage = Stage {
            mode: if open {
                Mode::Expanded
            } else {
                Mode::Collapsed
            },
            monitor_follow: follow,
            ..Stage::default()
        };
        let next = self.follower.poll(&stage, &known, point, island, now);
        self.at = next.or(self.at);
        next.is_some()
    }
}

impl Island {
    pub(crate) fn follow_screens(&mut self, cx: &mut Context<Self>) {
        let follows = self.follows() != MonitorFollow::Primary
            && self.seat().is_some()
            && screens().len() > 1;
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
        let (follow, open) = (self.follows(), self.is_open());
        let now = cx.background_executor().now();
        let (screens, spot) = (screens(), wanted(follow));
        if self.follow.moves(&screens, follow, spot, open, now) {
            self.sit(cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use app_shell_native::Point;

    use super::*;

    fn screen(left: i32, primary: bool) -> Screen {
        Screen {
            id: format!("screen {left}"),
            area: Area::new(left, 0, 1920, 1080),
            work: Area::new(left, 0, 1920, 1040),
            scale: 1.0,
            primary,
            notch: None,
        }
    }

    #[test]
    fn it_moves_to_the_screen_in_use_once_that_settles_and_not_while_open() {
        let screens = [screen(0, true), screen(1920, false)];
        let mut follow = Follow::default();
        let beside = Some(Spot::At(Point { x: 2000, y: 500 }));
        let start = Instant::now();
        let mut look = |spot, open, after: u64| {
            let now = start + Duration::from_millis(after);
            let moved = follow.moves(&screens, MonitorFollow::Cursor, spot, open, now);
            let home = follow.home(&screens, MonitorFollow::Cursor);
            (moved, home.map(|home| home.area.left))
        };
        assert_eq!(look(beside, true, 0), (false, Some(0)));
        assert_eq!(look(beside, true, 300), (false, Some(0)));
        assert_eq!(look(beside, false, 600), (true, Some(1920)));
        let over = Some(Spot::Over(Area::new(-200, 0, 900, 700)));
        assert_eq!(look(over, false, 900), (false, Some(1920)));
        assert_eq!(look(over, false, 1_200), (true, Some(0)));
    }

    #[test]
    fn it_goes_home_to_the_main_screen_when_the_followed_one_is_unplugged_or_following_is_off() {
        let screens = [screen(1920, false), screen(0, true)];
        let follow = Follow {
            at: Some((2000, 5)),
            ..Follow::default()
        };
        let left = |screens: &[Screen], by| follow.home(screens, by).map(|home| home.area.left);
        assert_eq!(left(&screens, MonitorFollow::Foreground), Some(1920));
        assert_eq!(left(&screens, MonitorFollow::Primary), Some(0));
        assert_eq!(left(&screens[1..], MonitorFollow::Foreground), Some(0));
        assert_eq!(left(&[], MonitorFollow::Foreground), None);
    }
}
