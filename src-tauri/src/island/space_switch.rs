use std::sync::{Mutex, OnceLock, PoisonError};

use serde::Serialize;
use tauri::{AppHandle, Emitter};

use crate::macos::spaces::{self, DisplaySpaces};

pub(crate) const ISLAND_SPACE_SWITCHED_EVENT: &str = "island-space-switched";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Direction {
    Left,
    Right,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct SpaceSwitch {
    direction: Option<Direction>,
    desktop: Option<u32>,
    desktops: u32,
}

static APP: OnceLock<AppHandle> = OnceLock::new();
static LAST: Mutex<Vec<DisplaySpaces>> = Mutex::new(Vec::new());

fn position(list: &DisplaySpaces, id: i64) -> Option<usize> {
    list.spaces.iter().position(|space| space.id == id)
}

pub(crate) fn switch_between(before: Option<&DisplaySpaces>, after: &DisplaySpaces) -> Option<SpaceSwitch> {
    let before = before?;
    if before.current == after.current {
        return None;
    }
    let direction = position(after, before.current).zip(position(after, after.current)).and_then(|(from, to)| match to.cmp(&from) {
        std::cmp::Ordering::Greater => Some(Direction::Right),
        std::cmp::Ordering::Less => Some(Direction::Left),
        std::cmp::Ordering::Equal => None,
    });
    let users: Vec<i64> = after.spaces.iter().filter(|space| space.user).map(|space| space.id).collect();
    let desktop = users.iter().position(|&id| id == after.current).and_then(|index| u32::try_from(index + 1).ok());
    Some(SpaceSwitch { direction, desktop, desktops: u32::try_from(users.len()).unwrap_or(u32::MAX) })
}

pub(crate) fn pick<'a>(list: &'a [DisplaySpaces], display: Option<&str>) -> Option<&'a DisplaySpaces> {
    display
        .and_then(|name| list.iter().find(|entry| entry.display == name))
        .or_else(|| (list.len() == 1).then(|| &list[0]))
}

fn island_display(app: &AppHandle) -> Option<String> {
    let window = super::main_window(app).ok()?;
    let scale = window.scale_factor().ok()?;
    let at = window.outer_position().ok()?;
    let size = window.outer_size().ok()?;
    spaces::display_for_rect(
        f64::from(at.x) / scale,
        f64::from(at.y) / scale,
        f64::from(size.width) / scale,
        f64::from(size.height) / scale,
    )
}

fn handle_change() {
    let Some(app) = APP.get() else {
        return;
    };
    let next = spaces::read_display_spaces();
    if next.is_empty() {
        return;
    }
    let display = island_display(app);
    let switched = {
        let mut last = LAST.lock().unwrap_or_else(PoisonError::into_inner);
        let switched = pick(&next, display.as_deref()).and_then(|after| switch_between(pick(&last, Some(&after.display)), after));
        *last = next;
        switched
    };
    if let (Some(switched), Ok(window)) = (switched, super::main_window(app)) {
        let _ = window.emit(ISLAND_SPACE_SWITCHED_EVENT, switched);
    }
}

fn on_space_change() {
    std::thread::spawn(handle_change);
}

pub(crate) fn init(app: &AppHandle) {
    if APP.set(app.clone()).is_err() {
        return;
    }
    *LAST.lock().unwrap_or_else(PoisonError::into_inner) = spaces::read_display_spaces();
    if let Err(error) = spaces::watch_space_changes(on_space_change) {
        eprintln!("[space-switch] could not watch desktop switches: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::macos::spaces::Space;

    fn display(name: &str, current: i64, spaces: &[(i64, bool)]) -> DisplaySpaces {
        DisplaySpaces {
            display: name.to_string(),
            current,
            spaces: spaces.iter().map(|&(id, user)| Space { id, user }).collect(),
        }
    }

    const LAYOUT: [(i64, bool); 4] = [(1, true), (2, true), (9, false), (3, true)];

    #[test]
    fn moving_along_the_row_gives_direction_and_desktop_number() {
        let right = switch_between(Some(&display("A", 1, &LAYOUT)), &display("A", 2, &LAYOUT)).expect("switch");
        assert_eq!(right, SpaceSwitch { direction: Some(Direction::Right), desktop: Some(2), desktops: 3 });
        let left = switch_between(Some(&display("A", 3, &LAYOUT)), &display("A", 2, &LAYOUT)).expect("switch");
        assert_eq!(left.direction, Some(Direction::Left));
        let jump = switch_between(Some(&display("A", 2, &LAYOUT)), &display("A", 3, &LAYOUT)).expect("switch");
        assert_eq!(jump, SpaceSwitch { direction: Some(Direction::Right), desktop: Some(3), desktops: 3 });
    }

    #[test]
    fn fullscreen_spaces_have_no_desktop_number() {
        let into = switch_between(Some(&display("A", 2, &LAYOUT)), &display("A", 9, &LAYOUT)).expect("switch");
        assert_eq!(into, SpaceSwitch { direction: Some(Direction::Right), desktop: None, desktops: 3 });
    }

    #[test]
    fn a_closed_space_or_no_change_is_handled() {
        let after = [(1, true), (2, true)];
        let closed = switch_between(Some(&display("A", 9, &LAYOUT)), &display("A", 2, &after)).expect("switch");
        assert_eq!(closed, SpaceSwitch { direction: None, desktop: Some(2), desktops: 2 });
        assert_eq!(switch_between(Some(&display("A", 2, &LAYOUT)), &display("A", 2, &LAYOUT)), None);
        assert_eq!(switch_between(None, &display("A", 2, &LAYOUT)), None);
    }

    #[test]
    fn picks_the_island_display_or_the_only_one() {
        let list = vec![display("A", 1, &LAYOUT), display("B", 5, &[(5, true)])];
        assert_eq!(pick(&list, Some("B")).map(|entry| entry.current), Some(5));
        assert!(pick(&list, Some("C")).is_none());
        let single = vec![display("Main", 1, &LAYOUT)];
        assert_eq!(pick(&single, Some("uuid")).map(|entry| entry.current), Some(1));
        assert_eq!(pick(&single, None).map(|entry| entry.current), Some(1));
    }
}
