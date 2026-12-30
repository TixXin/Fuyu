use std::time::{Duration, Instant};

use super::dock::{DockState, DockStatus};
use crate::win32::{process, window};

const FLYOUT_PROCESSES: [&str; 3] = ["StartMenuExperienceHost.exe", "SearchHost.exe", "SearchApp.exe"];
const CLOSING: Duration = Duration::from_secs(1);

fn is_flyout_process(path: &str) -> bool {
    let name = path.rsplit(['\\', '/']).next().unwrap_or(path);
    FLYOUT_PROCESSES.iter().any(|flyout| name.eq_ignore_ascii_case(flyout))
}

fn in_front() -> bool {
    process::image_path(process::window_process_id(window::foreground_window())).is_some_and(|path| is_flyout_process(&path))
}

#[derive(Default)]
pub(super) struct FlyoutWatch {
    last_seen: Option<Instant>,
}

impl FlyoutWatch {
    pub(super) fn is_open(&mut self) -> bool {
        self.note(in_front(), Instant::now())
    }

    fn note(&mut self, in_front: bool, now: Instant) -> bool {
        if in_front {
            self.last_seen = Some(now);
        }
        self.last_seen.is_some_and(|seen| now.duration_since(seen) < CLOSING)
    }
}

fn held(last: Option<DockState>, next: DockState) -> Option<DockState> {
    let last = last.filter(|last| last.rect.is_some() && last.bar == next.bar && last.edge == next.edge)?;
    let status = match next.status {
        DockStatus::Shown | DockStatus::NoRoom | DockStatus::Unreadable => DockStatus::Shown,
        DockStatus::Fullscreen => DockStatus::Fullscreen,
        DockStatus::BarHidden | DockStatus::NoTaskbar => return None,
    };
    Some(DockState { status, rect: last.rect, room: last.room, ..next })
}

pub(super) fn hold_places(places: &mut [(Option<DockState>, DockState)]) {
    if places.iter().any(|(last, next)| next.rect.is_none() && held(*last, *next).is_some()) {
        for (last, next) in places {
            *next = held(*last, *next).unwrap_or(*next);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::layout::{BarEdge, Rect};
    use super::*;

    const BAR: Rect = Rect::new(0, 1032, 1920, 1080);

    fn state(status: DockStatus, span: Option<(i32, i32)>) -> DockState {
        let rect = span.map(|(start, end)| Rect::new(start, 1032, end, 1080));
        DockState { status, rect, edge: Some(BarEdge::Bottom), light: false, bar: Some(BAR), room: 500 }
    }

    fn after(last: Option<DockState>, next: DockState) -> DockState {
        let mut places = [(last, next)];
        hold_places(&mut places);
        places[0].1
    }

    #[test]
    fn start_and_search_are_flyouts_and_the_taskbar_itself_is_not() {
        assert!(is_flyout_process(r"C:\Windows\SystemApps\Microsoft.Windows.StartMenuExperienceHost_cw5n1h2txyewy\StartMenuExperienceHost.exe"));
        assert!(is_flyout_process(r"C:\Windows\SystemApps\MicrosoftWindows.Client.CBS_cw5n1h2txyewy\searchhost.exe"));
        assert!(!is_flyout_process(r"C:\Windows\explorer.exe"));
        assert!(!is_flyout_process(r"C:\Tools\NotSearchHost.exe"));
    }

    #[test]
    fn a_flyout_counts_as_open_until_it_has_had_time_to_close() {
        let start = Instant::now();
        let mut watch = FlyoutWatch::default();
        assert!(!watch.note(false, start));
        assert!(watch.note(true, start));
        assert!(watch.note(false, start + Duration::from_millis(500)));
        assert!(!watch.note(false, start + CLOSING));
    }

    #[test]
    fn the_island_keeps_its_place_when_the_room_seems_gone() {
        let shown = state(DockStatus::Shown, Some((1200, 1490)));
        assert_eq!(after(Some(shown), state(DockStatus::NoRoom, None)), shown);
        assert_eq!(after(Some(shown), state(DockStatus::Unreadable, None)), shown);
        let covered = after(Some(shown), state(DockStatus::Fullscreen, None));
        assert_eq!((covered.status, covered.rect), (DockStatus::Fullscreen, shown.rect));
    }

    #[test]
    fn a_hidden_or_moved_taskbar_and_an_island_that_was_not_on_it_are_left_alone() {
        let shown = state(DockStatus::Shown, Some((1200, 1490)));
        let hidden = state(DockStatus::BarHidden, None);
        let full = state(DockStatus::NoRoom, None);
        let moved = DockState { bar: Some(Rect::new(0, 1000, 1920, 1080)), ..full };
        assert_eq!(after(Some(shown), hidden), hidden);
        assert_eq!(after(Some(shown), moved), moved);
        assert_eq!(after(Some(full), full), full);
        assert_eq!(after(None, full), full);
    }

    #[test]
    fn neighbours_move_as_usual_unless_one_of_them_lost_its_place() {
        let (island, lyrics) = (state(DockStatus::Shown, Some((1200, 1490))), state(DockStatus::Shown, Some((800, 1190))));
        let pushed = state(DockStatus::Shown, Some((800, 1090)));
        let mut both_fit = [(Some(island), pushed), (Some(lyrics), lyrics)];
        hold_places(&mut both_fit);
        assert_eq!(both_fit.map(|(_, next)| next), [pushed, lyrics]);
        let mut one_lost = [(Some(island), pushed), (Some(lyrics), state(DockStatus::NoRoom, None))];
        hold_places(&mut one_lost);
        assert_eq!(one_lost.map(|(_, next)| next), [island, lyrics]);
    }
}
